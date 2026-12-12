//! An owner entity drives the operation with real GPUI tasks, the way
//! applications do: the task reports back by RunId through the entity.
use std::{
    cell::{Cell, RefCell},
    future::Future,
    pin::Pin,
    rc::Rc,
    task::{Context as TaskContext, Poll, Waker},
};

use gpui::{AppContext as _, Context, Entity, Task, TestAppContext};
use gpui_operation::{Completion, Operation, Phase};

#[derive(Debug, PartialEq)]
struct Problem;

/// Pending until opened, so a test decides when an attempt finishes.
#[derive(Clone, Default)]
struct Gate(Rc<(Cell<bool>, RefCell<Option<Waker>>)>);

impl Gate {
    fn open(&self) {
        self.0.0.set(true);
        if let Some(waker) = self.0.1.borrow_mut().take() {
            waker.wake();
        }
    }
}

impl Future for Gate {
    type Output = ();
    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<()> {
        if self.0.0.get() {
            Poll::Ready(())
        } else {
            *self.0.1.borrow_mut() = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

struct Owner {
    operation: Operation<i32, Problem, Task<()>>,
    reports: usize,
    reruns: usize,
}

impl Owner {
    /// Starts an attempt that settles once `gate` opens, with `value`.
    fn load(&mut self, gate: Gate, value: i32, cx: &mut Context<Self>) {
        let started = self.operation.start(|run| {
            cx.spawn(async move |owner, cx| {
                gate.await;
                let _ = owner.update(cx, |owner, cx| {
                    owner.reports += 1;
                    if let Completion::Settled { rerun: true } =
                        owner.operation.complete(run, Ok(value))
                    {
                        owner.reruns += 1;
                    }
                    cx.notify();
                });
            })
        });
        if started.is_none() {
            self.operation.queue_rerun();
        }
    }
}

fn owner(cx: &mut TestAppContext) -> Entity<Owner> {
    cx.new(|_| Owner {
        operation: Operation::new(),
        reports: 0,
        reruns: 0,
    })
}

#[gpui::test]
fn a_cancelled_task_never_settles_the_operation(cx: &mut TestAppContext) {
    let owner = owner(cx);
    let gate = Gate::default();
    owner.update(cx, |owner, cx| owner.load(gate.clone(), 1, cx));
    cx.run_until_parked();
    owner.update(cx, |owner, _| assert!(owner.operation.cancel()));
    gate.open();
    cx.run_until_parked();
    owner.read_with(cx, |owner, _| {
        assert_eq!(owner.reports, 0);
        assert_eq!(owner.operation.phase(), Phase::Idle);
        assert_eq!(owner.operation.data(), None);
    });
}

#[gpui::test]
fn a_request_during_an_attempt_is_reported_when_it_settles(cx: &mut TestAppContext) {
    let owner = owner(cx);
    let gate = Gate::default();
    owner.update(cx, |owner, cx| {
        owner.load(gate.clone(), 1, cx);
        owner.load(gate.clone(), 2, cx);
    });
    gate.open();
    cx.run_until_parked();
    owner.read_with(cx, |owner, _| {
        assert_eq!(owner.reports, 1);
        assert_eq!(owner.operation.data(), Some(&1));
        assert_eq!(owner.reruns, 1);
        assert!(!owner.operation.is_running());
    });
}
