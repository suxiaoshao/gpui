# gpui-operation user guide

[English](guide.md) | [简体中文](guide.zh-CN.md)

## 1. Purpose

`Operation<Data, Problem, Task, Progress = (), Repair = ()>` records one
fallible operation that an owner runs repeatedly, such as loading a
catalog, probing an executable, or reading or writing a configuration file.
It keeps three independent fields.

| Field | Meaning | Changed by |
| --- | --- | --- |
| data | the last successful result | a successful attempt |
| problem | the latest failure | success clears it and failure replaces it |
| running | the task, progress, repair, and queued rerun of the current attempt | start, completion, cancel |

The owner constructs tasks, runs them, routes their results back and notifies.
The operation decides what a result does to the state. Ordinary async code
that does not need retained data or a recorded problem need not use it.

## 2. Phase

`phase()` reports which fields are set. It never borrows a payload.

| data | problem | running | Phase |
| --- | --- | --- | --- |
| – | – | – | `Idle` |
| – | – | yes | `Loading` |
| yes | – | – | `Ready` |
| yes | – | yes | `Refreshing` |
| – | yes | – | `Unavailable` |
| – | yes | yes | `Retrying` |
| yes | yes | – | `Degraded` |
| yes | yes | yes | `RefreshingDegraded` |

Use `data()`, `problem()`, or `is_running()` to read individual fields.
An empty successful result counts as available data. The owner decides
whether retained data stays usable after a failure.

## 3. Starting an attempt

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

`start` creates the task only when nothing is running and returns the new
`RunId`. While an attempt runs, another call returns `None` without
invoking the closure. The same start applies in every settled phase,
with data and problem retained until completion.

`restart` cancels a running attempt first. Use it when a new request makes
the running one obsolete, for example a changed command.

If the owner needs an App reference to spawn a task inside a store update,
capture `cx.to_async()` before the update and spawn inside the `start`
closure. When an owner must prepare a task before it can borrow the
operation mutably, `next_run()` gives the id that `start` will hand to
its closure. Read the id and install the task in one synchronous turn.

## 4. Completion

`complete(run, result)` settles the attempt `run`. Success replaces the data
and clears the problem. Failure replaces the problem and keeps the data.

The operation installs the final state, releases the task, then drops any
replaced data or problem. It returns `Completion::Settled { rerun }` for the
current attempt or `Completion::Stale` for a result it discards.

A `RunId` identifies an attempt within one `Operation` instance. If a producer
can survive replacement of the whole instance, the owner must check the
instance's identity before delivering results or progress. Use `reset()` to
clear the same instance and keep its earlier ids stale.

## 5. Progress and queued reruns

The running attempt holds a `Progress` value, reset to `Default` at each
start. `report_progress(run, progress)` accepts reports from the current
attempt. Read its last reported progress with `progress()`.

A request that arrives while an attempt runs can be queued with
`queue_rerun()`. It returns `false` when nothing runs, so the owner can start
directly. `complete` reports `rerun: true` for an attempt that had one queued,
and the owner starts the next attempt. Cancelling drops the queued request.

## 6. Repairs

When a problem needs a caller-selected recovery, start the attempt with
`start_repair(repair, spawn)`. `active_repair()` returns it while the attempt
runs, so the UI can say what is happening. The owner offers the repairs
that fit its problem.

## 7. Cancelling, resetting and synchronous results

- `cancel()` drops the running task and any queued rerun. Data and problem
  stay as they were.
- `reset()` cancels and forgets data and problem. Ids of earlier attempts
  remain stale.
- `settle(result)` installs a result computed synchronously, without a task.
  It is accepted only while nothing runs and there is no problem, and
  returns whether it was.

Dropping the operation drops a running task before the retained data.
Cancellation cannot undo side effects a task already caused.

## 8. Owners

Keep one `Operation` in the owner that uses it, such as a view, a model
Entity, or a Global. Read its state where it is needed. Route completion through a weak handle
(`cx.spawn` gives the owner as a `WeakEntity`) so the task does not keep its
owner alive. Notify once after a coherent change.

## 9. Migrating from `refresh` and `repair`

| Before | After |
| --- | --- |
| `refresh::Operation<D, P, T>` | `Operation<D, P, T>` |
| `repair::Operation<D, P, R, T>` | `Operation<D, P, T, (), R>` |
| `refresh::Phase`, `repair::Phase` | `Phase`. `RepairingUnavailable` and `RepairingDegraded` become `Retrying` and `RefreshingDegraded` with `active_repair()` set. |
| match on the variant, then `Load`, `Refresh` or `Retry` | `start(\|run\| task)` |
| `Repair { repair, task }` | `start_repair(repair, \|run\| task)` |
| `Complete(result)` | `complete(run, result)` |
| `Settle(result)` | `settle(result)` |
| `Cancel` | `cancel()` |
| `Operation::new()` assigned over a value | `reset()` |
| matching `Operation::Idle(_)` | `phase() == Phase::Idle` |

The named states (`Idle`, `Ready`, `Fetching`, …), their outputs
(`FetchCompleted`, `RefreshCompleted`, …) and the message types are removed.
`Transition` remains for owner-defined state machines.
