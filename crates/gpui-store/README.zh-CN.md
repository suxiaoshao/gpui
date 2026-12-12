# gpui-store

[English](README.md) | [简体中文](README.zh-CN.md)

`gpui-store` 通过 `ObserveExt` 为 GPUI 的 `Context` 提供四种实体观察方法。
注册后先投递当前值。使用选择器可以只在观察者关心的值发生变化时再次投递。

用 `cx.new` 创建共享状态，通过 `Entity::update` 修改，需要发布变更时调用
`cx.notify()`。观察者负责持有订阅。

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

观察整个实体用 `observe_now`。回调需要窗口时，用对应的 `_in` 方法。
应用负责状态、持久化和恢复，表单负责自身的编辑会话。

[User guide](docs/guide.md) · [使用指南（中文）](docs/guide.zh-CN.md)
