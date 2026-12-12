# gpui-store

[English](README.md) | [简体中文](README.zh-CN.md)

`gpui-store` adds four entity observation methods to GPUI's `Context` through
`ObserveExt`. Each delivers the current value after registration. Selectors can
limit later deliveries to changes in the value an observer needs.

Create shared state with `cx.new`. Change it through `Entity::update` and call
`cx.notify()` when the change should be observed. Keep each subscription in its
observing owner.

```rust
use gpui_store::ObserveExt as _;

let subscription = cx.observe_select(
    &counter,
    |state: &CounterState| state.count,
    |pane, count, cx| {
        pane.count = *count;
        cx.notify();
    },
);
```

Use `observe_now` for the whole entity and either `_in` method when a callback
needs a window. The application owns state, persistence, and recovery. Forms
own their editing sessions.

[User guide](docs/guide.md) · [使用指南（中文）](docs/guide.zh-CN.md)
