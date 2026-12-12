use gpui::{
    AppContext, Context, Entity, IntoElement, Render, Subscription, TestAppContext, Window,
};

use crate::ObserveExt;

#[derive(Default)]
struct State {
    value: i32,
    unrelated: bool,
}

#[derive(Default)]
struct Observer {
    seen: Vec<i32>,
    subscription: Option<Subscription>,
}

impl Render for Observer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div()
    }
}

#[derive(Debug, PartialEq)]
struct Selected(i32);

fn write_back(
    owner: &mut Observer,
    source: &Entity<State>,
    value: i32,
    cx: &mut Context<Observer>,
) {
    owner.seen.push(value);
    if value < 10 {
        source.update(cx, |state, cx| {
            state.value = 10;
            cx.notify();
        });
    }
}

fn observe(source: &Entity<State>, cx: &mut Context<Observer>) -> Subscription {
    cx.observe_now(source, |owner, source, cx| {
        write_back(owner, source, source.read(cx).value, cx);
    })
}

fn observe_select(source: &Entity<State>, cx: &mut Context<Observer>) -> Subscription {
    let target = source.downgrade();
    cx.observe_select(
        source,
        |state| Selected(state.value),
        move |owner, Selected(value), cx| {
            write_back(owner, &target.upgrade().unwrap(), *value, cx);
        },
    )
}

fn observe_in(
    source: &Entity<State>,
    window: &mut Window,
    cx: &mut Context<Observer>,
) -> Subscription {
    cx.observe_now_in(source, window, |owner, source, _, cx| {
        write_back(owner, source, source.read(cx).value, cx);
    })
}

fn observe_select_in(
    source: &Entity<State>,
    window: &mut Window,
    cx: &mut Context<Observer>,
) -> Subscription {
    let target = source.downgrade();
    cx.observe_select_in(
        source,
        window,
        |state| Selected(state.value),
        move |owner, Selected(value), _, cx| {
            write_back(owner, &target.upgrade().unwrap(), *value, cx);
        },
    )
}

fn set_value(source: &Entity<State>, value: i32, cx: &mut impl AppContext) {
    source.update(cx, |state, cx| {
        state.value = value;
        cx.notify();
    });
}

#[gpui::test]
fn whole_and_selected_observers_deliver_current_value_and_can_write_back(cx: &mut TestAppContext) {
    for selected in [false, true] {
        let source = cx.new(|_| State::default());
        let owner = cx.new(|_| Observer::default());
        owner.update(cx, |owner, cx| {
            owner.subscription = Some(if selected {
                observe_select(&source, cx)
            } else {
                observe(&source, cx)
            });
            set_value(&source, 1, cx);
            assert!(
                owner.seen.is_empty(),
                "registration must not call the observer"
            );
        });
        owner.read_with(cx, |owner, _| assert_eq!(owner.seen, [1, 10]));

        source.update(cx, |state, cx| {
            state.unrelated = !state.unrelated;
            cx.notify();
        });
        set_value(&source, 2, cx);
        owner.read_with(cx, |owner, _| {
            if selected {
                assert_eq!(owner.seen, [1, 10, 2, 10]);
            } else {
                assert_eq!(owner.seen, [1, 10, 10, 2, 10]);
            }
        });
        owner.update(cx, |owner, _| drop(owner.subscription.take()));
        set_value(&source, 12, cx);
        owner.read_with(cx, |owner, _| assert_eq!(owner.seen.last(), Some(&10)));
    }
}

#[gpui::test]
fn window_observers_deliver_current_value_and_can_write_back_until_close(cx: &mut TestAppContext) {
    for selected in [false, true] {
        let source = cx.new(|_| State::default());
        let owner = cx.new(|_| Observer::default());
        let window = cx.add_window(|_, _| Observer::default());
        window
            .update(cx, |_, window, cx| {
                owner.update(cx, |owner, cx| {
                    owner.subscription = Some(if selected {
                        observe_select_in(&source, window, cx)
                    } else {
                        observe_in(&source, window, cx)
                    });
                    set_value(&source, 1, cx);
                    assert!(owner.seen.is_empty());
                });
            })
            .unwrap();
        owner.read_with(cx, |owner, _| assert_eq!(owner.seen, [1, 10]));

        source.update(cx, |state, cx| {
            state.unrelated = !state.unrelated;
            cx.notify();
        });
        set_value(&source, 2, cx);
        owner.read_with(cx, |owner, _| {
            if selected {
                assert_eq!(owner.seen, [1, 10, 2, 10]);
            } else {
                assert_eq!(owner.seen, [1, 10, 10, 2, 10]);
            }
        });
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        set_value(&source, 12, cx);
        owner.read_with(cx, |owner, _| assert_eq!(owner.seen.last(), Some(&10)));
    }
}

#[gpui::test]
fn unsubscribing_before_or_during_initial_delivery_stops_observation(cx: &mut TestAppContext) {
    let source = cx.new(|_| State::default());
    let owner = cx.new(|_| Observer::default());
    owner.update(cx, |owner, cx| {
        let pending = cx.observe_now(&source, |_, _, _| panic!("unsubscribed before delivery"));
        drop(pending);
        owner.subscription = Some(cx.observe_now(&source, |owner, source, cx| {
            drop(owner.subscription.take());
            write_back(owner, source, source.read(cx).value, cx);
        }));
    });
    set_value(&source, 12, cx);
    owner.read_with(cx, |owner, _| assert_eq!(owner.seen, [0]));
}

#[gpui::test]
fn closing_window_cancels_both_pending_observers(cx: &mut TestAppContext) {
    let source = cx.new(|_| State::default());
    let whole = cx.new(|_| Observer::default());
    let selected = cx.new(|_| Observer::default());
    let window = cx.add_window(|_, _| Observer::default());
    window
        .update(cx, |_, window, cx| {
            whole.update(cx, |owner, cx| {
                owner.subscription = Some(observe_in(&source, window, cx));
            });
            selected.update(cx, |owner, cx| {
                owner.subscription = Some(observe_select_in(&source, window, cx));
            });
            window.remove_window();
        })
        .unwrap();
    set_value(&source, 1, cx);
    for owner in [whole, selected] {
        owner.read_with(cx, |owner, _| assert!(owner.seen.is_empty()));
    }
}
