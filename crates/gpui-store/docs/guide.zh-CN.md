# gpui-store 使用指南

[English](guide.md) | [简体中文](guide.zh-CN.md)

## 持有并发布状态

用 `cx.new(|_| State::default())` 创建唯一的权威状态。消费者可以共享
`Entity<State>` 句柄。应用全局状态可以由应用定义一个实现 `Global` 的类型来持有句柄。

用 `entity.read(cx)` 或 `entity.read_with(cx, ...)` 读取。修改方负责判断值是否改变，
并在可观察状态更新后发布通知。

```rust
counter.update(cx, |state, cx| {
    if state.count != count {
        state.count = count;
        cx.notify();
    }
});
```

应用负责持久化和恢复，把已提交的结果发布到实体。表单负责可编辑值、校验和基线。
目录观察者可以刷新控件选项，表单值仍按表单自身的编辑与重基线规则处理。

## 从观察者的 Context 注册

导入 `gpui_store::ObserveExt`，在观察者的 `Context` 上注册。只需要接收后续通知时，
可直接用 GPUI 的 `Context::observe`。

| 方法 | 投递内容 | 回调参数 |
| --- | --- | --- |
| `observe_now` | 当前实体和后续通知 | 观察者、实体、Context |
| `observe_now_in` | 当前实体和后续通知 | 观察者、实体、窗口、Context |
| `observe_select` | 当前投影及按 `PartialEq` 判断的后续变化 | 观察者、投影、Context |
| `observe_select_in` | 当前投影及按 `PartialEq` 判断的后续变化 | 观察者、投影、窗口、Context |

首次回调延迟到观察者可以更新时执行。此前的变化可以合并到首次投递的当前值。
观察者应持有订阅。释放订阅会取消待投递及后续回调，回调也可以释放自己的订阅。
窗口版绑定注册时提供的窗口，窗口关闭后停止投递。

## 在回调内读写

整体观察的回调拿到源实体句柄。先读取所需字段，结束借用后即可更新该实体。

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

选择器是从 `&State` 计算自有值的纯函数，输出须实现 `PartialEq + 'static`。
选值回调开始前，源实体的借用已经结束。回调可通过已有的句柄更新源实体。
观察应随源实体结束时，回调应捕获弱句柄。

用于渲染的投影可保存在持有订阅的视图中。回调需要回写时，应检查是否还需修改，
让后续投递能够收敛。
