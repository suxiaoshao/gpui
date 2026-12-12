# gpui-store user guide

[English](guide.md) | [简体中文](guide.zh-CN.md)

## Own and publish state

Create the authoritative state with `cx.new(|_| State::default())`. Share
clones of its `Entity<State>` handle with consumers. For application-wide
state, wrap the handle in an application type that implements `Global`.

Read with `entity.read(cx)` or `entity.read_with(cx, ...)`. Keep the equality
policy at the mutation site and notify after changing observable state.

```rust
counter.update(cx, |state, cx| {
    if state.count != count {
        state.count = count;
        cx.notify();
    }
});
```

The application handles persistence and recovery. Publish committed results
through the entity. Forms own editable values, validation, and baselines.
Catalog observers can refresh control options while leaving the form's value
under its own edit and rebase rules.

## Observe from an owning context

Import `gpui_store::ObserveExt` and register on the observing owner's
`Context`. For a callback that only needs future notifications, use GPUI's
`Context::observe` directly.

| Method | Deliveries | Callback arguments |
| --- | --- | --- |
| `observe_now` | Current entity and later notifications | Owner, entity, context |
| `observe_now_in` | Current entity and later notifications | Owner, entity, window, context |
| `observe_select` | Current projection and later changes by `PartialEq` | Owner, projection, context |
| `observe_select_in` | Current projection and later changes by `PartialEq` | Owner, projection, window, context |

The initial callback is deferred until the owner is available. Changes before
that callback may coalesce into the current value. Retain the subscription in
the owner. Dropping it cancels pending and future deliveries, including when
the current callback drops its own subscription. The window variants are bound
to the given window and stop when it closes.

## Read and write in callbacks

Whole-entity callbacks receive the source handle. Read the needed fields,
then let the borrow end before updating the entity.

```rust
use gpui_store::ObserveExt as _;

let subscription = cx.observe_now(&counter, |_, counter, cx| {
    let current = counter.read(cx).count;
    if current > 100 {
        counter.update(cx, |state, cx| {
            state.count = 100;
            cx.notify();
        });
    }
});
```

A selector is a pure function from `&State` to an owned value that implements
`PartialEq + 'static`. The entity borrow ends before the selected callback
runs. The callback can update the source through a handle it already has.
Capture a weak handle when the observation should follow the source lifetime.

Keep a projection used for rendering in the view that owns the subscription.
When a callback writes back, guard the write so later delivery converges.
