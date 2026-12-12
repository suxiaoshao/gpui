# gpui-operation

[English](README.md) | [简体中文](README.zh-CN.md)

`gpui-operation` 记录由调用者控制、由一个 owner 反复执行的可失败工作。`Operation<Data, Problem, Task, Progress = (), Repair = ()>` 保存三个独立字段：最近一次成功的 `data`、最近一次的 `problem`，以及持有 task 的 `running` 尝试；phase 由它们推导。调用者构造 task、送回结果并发出通知；operation 决定结果如何改变状态。

```rust
use std::io;

use gpui_operation::{Completion, Operation, Phase};

struct Task;

let mut catalog = Operation::<Vec<i32>, io::Error, Task>::new();

let run = catalog.start(|_run| Task).unwrap();
assert_eq!(catalog.phase(), Phase::Loading);
assert_eq!(catalog.complete(run, Ok(vec![1, 2])), Completion::Settled { rerun: false });

let run = catalog.start(|_run| Task).unwrap();
let _ = catalog.complete(run, Err(io::Error::other("scan failed")));
assert_eq!(catalog.phase(), Phase::Degraded);
assert_eq!(catalog.data().map(Vec::as_slice), Some(&[1, 2][..]));

// 已取消或已重启的尝试送回的结果会被忽略。
let stale = catalog.start(|_run| Task).unwrap();
catalog.cancel();
assert_eq!(catalog.complete(stale, Ok(vec![3])), Completion::Stale);
```

- `start(|run| task)` 在没有尝试运行时启动一次尝试；`restart` 先取消。尝试结束前数据和问题保持不变。
- `complete(run, result)`：成功替换数据并清除问题；失败替换问题并保留数据。
- `report_progress`、`queue_rerun`、`start_repair` 为运行中的尝试附加进度、排队的后续请求和调用方选择的修复。
- `cancel` 保留数据和问题；`reset` 清除它们；`settle` 安装同步结果。

`Transition` 是另一个约定，用于 owner 自定义的状态机。

## 文档

- [使用指南（英文）](docs/guide.md)，包含从原 `refresh`、`repair` 迁移的对照表
- [使用指南（中文）](docs/guide.zh-CN.md)
