# platform-ext

[English](README.md) | [简体中文](README.zh-CN.md)

`platform-ext` exposes native application and appearance APIs without depending
on GPUI. The caller chooses a fallback when a capability is unavailable.

## Find the display under the pointer

`app::pointer_display()` returns an `Option<app::NativeDisplayId>`. On macOS,
call it on the main thread to get the screen's `CGDirectDisplayID`. On Windows,
it returns the monitor's full `HMONITOR` value. Both match the corresponding
GPUI `DisplayId`. Compare by value and never use the ID as a list index.

```rust
fn pointer_display_id(cx: &gpui_kit::App) -> Option<gpui_kit::DisplayId> {
    let native = platform_ext::app::pointer_display()?;
    cx.displays()
        .into_iter()
        .map(|display| display.id())
        .find(|id| u64::from(*id) == native.get())
}
```

The query returns `None` on Linux and other unsupported platforms, off the
macOS main thread, or when the native lookup fails. The display may also
disappear between lookup and enumeration. Handle a missing match before
placing a window or starting a capture.

## macOS application commands

Call these functions in `app` on the macOS main thread.

| Function | Effect |
| --- | --- |
| `set_application_icon_from_bytes` | Set the application icon from image data. |
| `set_windows_menu_from_main_menu_index` | Register a submenu as the Window menu. |
| `set_badge_count` | Set the Dock badge, or clear it with zero. |
| `request_attention` | Request attention without activating the application. |

On other platforms all four return `Err(PlatformExtError::Unsupported)`.
For optional features, skip the effect or use a platform-specific alternative.
Handle other errors separately, including `MainThreadUnavailable` on macOS.
