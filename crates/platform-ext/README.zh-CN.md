# platform-ext

[English](README.md) | [简体中文](README.zh-CN.md)

`platform-ext` 提供原生应用和外观接口，不依赖 GPUI。平台能力不可用时，由调用方选择回退行为。

## 查找指针所在的显示器

`app::pointer_display()` 返回 `Option<app::NativeDisplayId>`。在 macOS 主线程调用时得到屏幕的 `CGDirectDisplayID`，在 Windows 上得到完整的 `HMONITOR` 值。两者与相应平台的 GPUI `DisplayId` 一致。请按值匹配，切勿当作列表下标。

```rust
fn pointer_display_id(cx: &gpui_kit::App) -> Option<gpui_kit::DisplayId> {
    let native = platform_ext::app::pointer_display()?;
    cx.displays()
        .into_iter()
        .map(|display| display.id())
        .find(|id| u64::from(*id) == native.get())
}
```

Linux 等不支持的平台、macOS 非主线程或原生查询失败时返回 `None`。从查询到枚举之间，显示器也可能被移除。放置窗口或开始截屏前，应先处理找不到匹配项的情况。

## macOS 应用操作

以下 `app` 函数应在 macOS 主线程调用。

| 函数 | 效果 |
| --- | --- |
| `set_application_icon_from_bytes` | 从图片数据设置应用图标。 |
| `set_windows_menu_from_main_menu_index` | 将指定的子菜单注册为“窗口”菜单。 |
| `set_badge_count` | 设置程序坞角标，传入零可清除。 |
| `request_attention` | 提醒用户，不激活应用。 |

在其他平台上，这四个函数均返回 `Err(PlatformExtError::Unsupported)`。对于可选功能，可以跳过或使用平台提供的替代方式。其他错误应单独处理，包括 macOS 的 `MainThreadUnavailable`。
