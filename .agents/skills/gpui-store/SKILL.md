---
name: gpui-store
description: Implement or modify gpui-store and its deliberate application integrations.
---

# GPUI Store

Use the [README](../../../crates/gpui-store/README.md) and [guide](../../../crates/gpui-store/docs/guide.md) for current APIs, then inspect the affected code and consumers.

- Keep authoritative state in a GPUI entity. Applications own I/O, persistence and recovery. Form owns editable sessions.
- Use `ObserveExt` on the observing owner's context when initial delivery is needed. Retain subscriptions in that owner and use window variants for window-bound effects.
- Whole observations deliver an entity handle. Finish reading before writing back. Selectors are pure projections, and their callbacks run after the source borrow ends. Guard write-back so later notifications converge.
- Publish coherent changes with `cx.notify()`. Catalog observers can refresh options while the Form controls its own values and draft lifecycle.

Cover changed observation behavior and lifetimes. Keep the English and Chinese guides aligned.
