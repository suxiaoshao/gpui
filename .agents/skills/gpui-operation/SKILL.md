---
name: gpui-operation
description: Implement or modify gpui-operation and its deliberate application integrations.
---

# GPUI Operation

Use the [README](../../../crates/gpui-operation/README.md) and [guide](../../../crates/gpui-operation/docs/guide.md) for the current contract. Ordinary async code need not adopt this crate.

- `Operation` keeps data, problem and the running attempt as independent fields; phase is derived. Do not mirror phase, data or task state in the owner.
- Create the task in the `start`, `start_repair` or `restart` closure. Route completion through a weak owner with the issued `RunId`. The id is scoped to one operation instance. If a producer can outlive replacement of that instance, check instance identity in the owner before delivering its result or progress.
- Use `report_progress` and `queue_rerun` instead of a second state machine for progress or requests that arrive while an attempt runs.
- Cancellation drops the task and keeps data and problem. External effects may already have occurred. Install the final state before releasing the running task, then drop any replaced data or problem.

For UI integration, distinguish empty successful data from unavailable data and decide whether retained data remains usable after failure. Cover affected transitions and task lifetime; keep changed public English/Chinese docs aligned.
