# gpui-operation 使用指南

[English](guide.md) | [简体中文](guide.zh-CN.md)

## 1. 用途

`Operation<Data, Problem, Task, Progress = (), Repair = ()>` 记录由 owner 反复执行、可能失败的工作，例如加载目录、探测可执行文件、读写配置文件。它保存三个相互独立的字段。

| 字段 | 含义 | 由谁改变 |
| --- | --- | --- |
| data | 最近一次成功的结果 | 成功的尝试 |
| problem | 最近一次失败 | 成功时清除，失败时替换 |
| running | 当前尝试的任务、进度、修复动作和排队的重跑 | 启动、完成、取消 |

owner 负责构造、运行任务，送回结果并发出通知。Operation 根据结果更新状态。需要保留数据或记录问题时可以使用它。

## 2. Phase

`phase()` 报告哪些字段有值，不借用任何载荷。

| data | problem | running | Phase |
| --- | --- | --- | --- |
| – | – | – | `Idle` |
| – | – | 有 | `Loading` |
| 有 | – | – | `Ready` |
| 有 | – | 有 | `Refreshing` |
| – | 有 | – | `Unavailable` |
| – | 有 | 有 | `Retrying` |
| 有 | 有 | – | `Degraded` |
| 有 | 有 | 有 | `RefreshingDegraded` |

可通过 `data()`、`problem()` 或 `is_running()` 读取单个字段。成功返回的空结果属于可用数据。失败后保留的数据是否仍可用，由 owner 决定。

## 3. 启动一次尝试

```rust
let started = self.operation.start(|run| {
    cx.spawn(async move |owner, cx| {
        let result = load().await;
        let _ = owner.update(cx, |owner, cx| {
            if !owner.operation.complete(run, result).is_stale() {
                cx.notify();
            }
        });
    })
});
```

`start` 只在没有尝试运行时创建任务，并返回新的 `RunId`。尝试运行期间，再次调用会返回 `None`，不执行闭包。同一次调用适用于每个已结束的 phase，数据和问题会保留到尝试结束。

`restart` 先取消正在运行的尝试。新请求让正在运行的尝试失去意义时使用它，例如命令改变了。

在 Store 更新中需要 App 来启动任务时，可以先获取 `cx.to_async()`，再在 `start` 闭包内启动任务。如果必须先准备任务、再可变借用 operation，可用 `next_run()` 读取 `start` 将交给闭包的 id。读取 id 和安装任务须在同一次同步调用内完成。

## 4. 完成

`complete(run, result)` 结束尝试 `run`。成功时替换数据并清除问题。失败时替换问题并保留数据。

Operation 先安装最终状态，再释放任务，最后释放被替换的数据或问题。当前尝试返回 `Completion::Settled { rerun }`，丢弃过期结果时返回 `Completion::Stale`。

`RunId` 只在同一个 `Operation` 实例内标识尝试。生产者若能在整个实例被替换后继续运行，owner 必须先校验实例身份，再交付结果或进度。需要清空同一实例时可使用 `reset()`，让此前的 id 持续过期。

## 5. 进度与排队重跑

运行中的尝试持有一个 `Progress` 值，每次启动时重置为 `Default`。`report_progress(run, progress)` 接受当前尝试发来的进度，通过 `progress()` 读取。

尝试运行期间到达的请求可以用 `queue_rerun()` 排队。没有尝试运行时它返回 `false`，owner 可以直接启动。排过队的尝试完成时，`complete` 返回 `rerun: true`，由 owner 启动下一次。取消会丢弃排队的请求。

## 6. 修复

当问题需要调用方选择的恢复动作时，用 `start_repair(repair, spawn)` 启动尝试。尝试运行期间 `active_repair()` 返回该动作，界面可以据此说明正在做什么。operation 不判断哪些修复合法，由 owner 提供适合其问题的动作。

## 7. 取消、重置与同步结果

- `cancel()` 释放正在运行的 task 和排队的重跑，数据和问题保持原样。
- `reset()` 取消并清除数据和问题，之前尝试的 id 仍然过期。
- `settle(result)` 安装同步计算出的结果，不需要 task。只在没有尝试运行且没有问题时接受，并返回是否接受。

丢弃 operation 时，正在运行的 task 先于保留的数据释放。取消无法撤销 task 已经产生的副作用。

## 8. Owner

把一个 `Operation` 放在根据它渲染或做决定的 owner 中：view、模型 Entity、Global，或更大状态中的一个字段。不要在别处镜像它的 phase、数据或 task。通过弱引用把完成结果送回（`cx.spawn` 以 `WeakEntity` 提供 owner），避免 task 让 owner 一直存活。一次连贯的修改后只通知一次。

## 9. 从 `refresh` 和 `repair` 迁移

| 之前 | 之后 |
| --- | --- |
| `refresh::Operation<D, P, T>` | `Operation<D, P, T>` |
| `repair::Operation<D, P, R, T>` | `Operation<D, P, T, (), R>` |
| `refresh::Phase`、`repair::Phase` | `Phase`。原来的 `RepairingUnavailable` 和 `RepairingDegraded` 分别对应设置了 `active_repair()` 的 `Retrying` 和 `RefreshingDegraded`。 |
| 按变体匹配后发送 `Load`、`Refresh` 或 `Retry` | `start(\|run\| task)` |
| `Repair { repair, task }` | `start_repair(repair, \|run\| task)` |
| `Complete(result)` | `complete(run, result)` |
| `Settle(result)` | `settle(result)` |
| `Cancel` | `cancel()` |
| 用 `Operation::new()` 覆盖原值 | `reset()` |
| 匹配 `Operation::Idle(_)` | `phase() == Phase::Idle` |

命名状态（`Idle`、`Ready`、`Fetching` 等）、它们的输出（`FetchCompleted`、`RefreshCompleted` 等）和消息类型均已删除。`Transition` 保留，用于 owner 自定义的状态机。
