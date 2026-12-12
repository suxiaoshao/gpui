use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
    rc::Rc,
};

use gpui_operation::{Completion, Operation, Phase, RunId};

#[derive(Clone, Debug, PartialEq)]
struct Problem(&'static str);

/// Records when it is dropped, so tests can see a task released.
struct Probe {
    name: &'static str,
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.log.borrow_mut().push(self.name);
    }
}

type Op = Operation<i32, Problem, Probe>;

fn probe(log: &Rc<RefCell<Vec<&'static str>>>, name: &'static str) -> Probe {
    Probe {
        name,
        log: log.clone(),
    }
}

/// Builds each settled starting point the way an owner reaches it.
fn settled(phase: Phase) -> Op {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut op = Op::new();
    let run = |op: &mut Op, result| {
        let id = op.start(|_| probe(&log, "setup")).unwrap();
        let _ = op.complete(id, result);
    };
    match phase {
        Phase::Idle => {}
        Phase::Ready => run(&mut op, Ok(1)),
        Phase::Unavailable => run(&mut op, Err(Problem("old"))),
        Phase::Degraded => {
            run(&mut op, Ok(1));
            run(&mut op, Err(Problem("old")));
        }
        _ => unreachable!(),
    }
    assert_eq!(op.phase(), phase);
    op
}

/// The table of the former `refresh::Operation`: starting from every settled
/// state, then completing with success or failure, or cancelling.
#[test]
fn results_and_cancellation_follow_the_former_transition_table() {
    use Phase::*;
    // (settled, running, after Ok(2), after Err("new"), after cancel)
    let table = [
        (
            Idle,
            Loading,
            (Ready, Some(2), None),
            (Unavailable, None, Some("new")),
            (Idle, None, None),
        ),
        (
            Ready,
            Refreshing,
            (Ready, Some(2), None),
            (Degraded, Some(1), Some("new")),
            (Ready, Some(1), None),
        ),
        (
            Unavailable,
            Retrying,
            (Ready, Some(2), None),
            (Unavailable, None, Some("new")),
            (Unavailable, None, Some("old")),
        ),
        (
            Degraded,
            RefreshingDegraded,
            (Ready, Some(2), None),
            (Degraded, Some(1), Some("new")),
            (Degraded, Some(1), Some("old")),
        ),
    ];
    let log = Rc::new(RefCell::new(Vec::new()));
    let observe = |op: &Op| (op.phase(), op.data().copied(), op.problem().map(|p| p.0));
    for (from, running, ok, err, cancelled) in table {
        let mut op = settled(from);
        let run = op.start(|_| probe(&log, "task")).unwrap();
        assert_eq!(op.phase(), running, "start from {from:?}");
        assert_eq!(
            op.complete(run, Ok(2)),
            Completion::Settled { rerun: false }
        );
        assert_eq!(observe(&op), ok, "success from {running:?}");

        let mut op = settled(from);
        let run = op.start(|_| probe(&log, "task")).unwrap();
        let _ = op.complete(run, Err(Problem("new")));
        assert_eq!(observe(&op), err, "failure from {running:?}");

        let mut op = settled(from);
        op.start(|_| probe(&log, "task")).unwrap();
        assert!(op.cancel());
        assert_eq!(observe(&op), cancelled, "cancel from {running:?}");
        // Every attempt above released its task exactly once.
        assert_eq!(*log.borrow(), ["task", "task", "task"]);
        log.borrow_mut().clear();
    }
}

#[test]
fn starting_while_running_creates_no_task() {
    let mut op = Op::new();
    let log = Rc::new(RefCell::new(Vec::new()));
    let first = op.start(|_| probe(&log, "first")).unwrap();
    let mut called = false;
    assert_eq!(
        op.start(|_| {
            called = true;
            probe(&log, "second")
        }),
        None
    );
    assert!(!called);
    assert_eq!(op.run(), Some(first));
    assert!(log.borrow().is_empty());
}

#[test]
fn late_results_and_progress_from_an_earlier_attempt_are_ignored() {
    let mut op = Operation::<i32, Problem, (), usize>::new();
    let expected = op.next_run();
    let first = op.start(|_| ()).unwrap();
    assert_eq!(first, expected);
    assert!(op.report_progress(first, 3));
    assert_eq!(op.progress(), Some(&3));

    let second = op.restart(|_| ());
    assert_ne!(first, second);
    assert_eq!(op.progress(), Some(&0));
    assert!(!op.report_progress(first, 9));
    assert_eq!(op.progress(), Some(&0));
    assert_eq!(op.complete(first, Ok(1)), Completion::Stale);
    assert_eq!(op.phase(), Phase::Loading);

    assert_eq!(
        op.complete(second, Ok(2)),
        Completion::Settled { rerun: false }
    );
    assert_eq!(op.complete(second, Ok(3)), Completion::Stale);
    assert_eq!(op.data(), Some(&2));

    // Reset forgets the state but never reuses an id.
    let third = op.start(|_| ()).unwrap();
    op.reset();
    assert_eq!(op.phase(), Phase::Idle);
    let fourth: RunId = op.start(|_| ()).unwrap();
    assert_eq!(op.complete(third, Ok(4)), Completion::Stale);
    assert_eq!(
        op.complete(fourth, Ok(5)),
        Completion::Settled { rerun: false }
    );
}

#[test]
fn a_request_while_running_is_queued_until_the_attempt_settles() {
    let mut op = Operation::<i32, Problem, ()>::new();
    assert!(!op.queue_rerun(), "nothing runs: the owner starts directly");
    let run = op.start(|_| ()).unwrap();
    assert!(op.queue_rerun());
    assert!(op.queue_rerun());
    assert!(op.is_rerun_queued());
    assert_eq!(
        op.complete(run, Err(Problem("failed"))),
        Completion::Settled { rerun: true }
    );
    assert!(!op.is_rerun_queued());

    let run = op.start(|_| ()).unwrap();
    assert!(op.queue_rerun());
    op.cancel();
    let next = op.start(|_| ()).unwrap();
    assert_ne!(run, next);
    assert_eq!(
        op.complete(next, Ok(2)),
        Completion::Settled { rerun: false }
    );
}

#[test]
fn a_repair_is_visible_only_while_it_runs() {
    #[derive(Debug, PartialEq)]
    enum Repair {
        Reload,
    }
    let mut op = Operation::<i32, Problem, (), (), Repair>::new();
    let run = op.start(|_| ()).unwrap();
    let _ = op.complete(run, Err(Problem("corrupt")));
    let run = op.start_repair(Repair::Reload, |_| ()).unwrap();
    assert_eq!(op.phase(), Phase::Retrying);
    assert_eq!(op.active_repair(), Some(&Repair::Reload));
    assert_eq!(op.problem(), Some(&Problem("corrupt")));
    let _ = op.complete(run, Ok(1));
    assert_eq!(op.active_repair(), None);
    assert_eq!(op.phase(), Phase::Ready);
}

#[test]
fn settle_is_accepted_only_where_it_was_before() {
    let mut op = Operation::<i32, Problem, ()>::new();
    assert!(op.settle(Ok(1)));
    assert!(op.settle(Err(Problem("write"))));
    assert_eq!((op.phase(), op.data()), (Phase::Degraded, Some(&1)));
    assert!(!op.settle(Ok(2)), "a problem needs an attempt to clear it");

    let mut op = Operation::<i32, Problem, ()>::new();
    op.start(|_| ()).unwrap();
    assert!(!op.settle(Ok(2)));
    assert_eq!(op.phase(), Phase::Loading);
}

#[test]
fn the_task_is_released_before_the_data_it_replaces() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut op = Operation::<Probe, Problem, Probe>::new();
    let run = op.start(|_| probe(&log, "task-1")).unwrap();
    let _ = op.complete(run, Ok(probe(&log, "data-1")));
    let run = op.start(|_| probe(&log, "task-2")).unwrap();
    let _ = op.complete(run, Ok(probe(&log, "data-2")));
    assert_eq!(*log.borrow(), ["task-1", "task-2", "data-1"]);

    op.start(|_| probe(&log, "task-3")).unwrap();
    op.reset();
    assert_eq!(op.phase(), Phase::Idle);
    assert_eq!(
        *log.borrow(),
        ["task-1", "task-2", "data-1", "task-3", "data-2"]
    );

    assert!(op.settle(Ok(probe(&log, "data-3"))));
    op.start(|_| probe(&log, "task-4")).unwrap();
    drop(op);
    assert_eq!(
        *log.borrow(),
        [
            "task-1", "task-2", "data-1", "task-3", "data-2", "task-4", "data-3"
        ]
    );
}

#[test]
fn completion_installs_the_result_before_releasing_the_task() {
    struct PanickingTask;
    impl Drop for PanickingTask {
        fn drop(&mut self) {
            panic!("task destructor failed");
        }
    }

    let mut op = Operation::<i32, Problem, PanickingTask>::new();
    assert!(op.settle(Err(Problem("old problem"))));
    let run = op.start(|_| PanickingTask).unwrap();

    let outcome = catch_unwind(AssertUnwindSafe(|| op.complete(run, Ok(42))));

    assert!(outcome.is_err());
    assert_eq!(op.phase(), Phase::Ready);
    assert_eq!(op.data(), Some(&42));
    assert_eq!(op.problem(), None);
}
