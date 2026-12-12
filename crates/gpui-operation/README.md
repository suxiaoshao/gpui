# gpui-operation

[English](README.md) | [简体中文](README.zh-CN.md)

`gpui-operation` records caller-controlled, fallible work that an owner runs
repeatedly. `Operation<Data, Problem, Task, Progress = (), Repair = ()>`
keeps three independent fields: the last successful `data`, the latest
`problem` and the `running` attempt, which owns its task. The phase is
derived from them. The caller constructs tasks, routes results back and
notifies; the operation decides what a result does to the state.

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

// A result from an attempt that was cancelled or restarted is ignored.
let stale = catalog.start(|_run| Task).unwrap();
catalog.cancel();
assert_eq!(catalog.complete(stale, Ok(vec![3])), Completion::Stale);
```

- `start(|run| task)` starts an attempt unless one runs; `restart` cancels
  first. Data and problem are kept until the attempt finishes.
- `complete(run, result)`: success replaces data and clears the problem;
  failure replaces the problem and keeps data.
- `report_progress`, `queue_rerun` and `start_repair` attach progress, a
  queued follow-up and a caller-selected repair to the running attempt.
- `cancel` keeps data and problem; `reset` forgets them; `settle` installs a
  synchronous result.

`Transition` is a separate convention for owner-defined state machines.

## Documentation

- [User guide](docs/guide.md), including migration from the former
  `refresh` and `repair` families
- [Chinese user guide](docs/guide.zh-CN.md)
