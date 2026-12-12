use crate::error::PlatformExtError;

#[cfg(target_os = "macos")]
pub use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2::runtime::AnyObject;
#[cfg(target_os = "macos")]
use objc2::{AnyThread, MainThreadMarker};
#[cfg(target_os = "macos")]
pub use objc2_app_kit::NSRunningApplication;
#[cfg(target_os = "macos")]
use objc2_app_kit::{NSApplication, NSEvent, NSImage, NSScreen};
#[cfg(target_os = "macos")]
use objc2_foundation::{
    NSArgumentDomain, NSArray, NSData, NSMutableDictionary, NSString, NSUserDefaults,
};
#[cfg(target_os = "windows")]
use windows::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint},
    UI::WindowsAndMessaging::GetCursorPos,
};

#[cfg(target_os = "macos")]
pub fn record_frontmost_app() -> Option<Retained<NSRunningApplication>> {
    use objc2_app_kit::NSWorkspace;

    NSWorkspace::sharedWorkspace().frontmostApplication()
}

#[cfg(not(target_os = "macos"))]
pub fn record_frontmost_app() {}

#[cfg(target_os = "macos")]
pub fn restore_frontmost_app(prev_app: &Option<Retained<NSRunningApplication>>) {
    const NSAPPLICATION_ACTIVATE_IGNORING_OTHER_APPS: usize = 1 << 1;

    if let Some(app) = prev_app.as_ref() {
        use objc2_app_kit::NSApplicationActivationOptions;

        app.activateWithOptions(NSApplicationActivationOptions(
            NSAPPLICATION_ACTIVATE_IGNORING_OTHER_APPS,
        ));
    }
}

#[cfg(not(target_os = "macos"))]
pub fn restore_frontmost_app(_: &()) {}

#[cfg(target_os = "macos")]
pub fn current_mouse_location() -> Option<(f32, f32)> {
    let _ = MainThreadMarker::new()?;
    let point = NSEvent::mouseLocation();
    Some((point.x as f32, point.y as f32))
}

#[cfg(target_os = "windows")]
pub fn current_mouse_location() -> Option<(f32, f32)> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point).ok()? };
    Some((point.x as f32, point.y as f32))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn current_mouse_location() -> Option<(f32, f32)> {
    None
}

/// A display's native identity in the current display configuration.
///
/// GPUI uses the same value for its `DisplayId` on macOS (`CGDirectDisplayID`)
/// and Windows (`HMONITOR`). Never use this value as a display list index.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct NativeDisplayId(u64);

impl NativeDisplayId {
    /// Returns the value to compare with `u64::from(display.id())` in GPUI.
    pub fn get(self) -> u64 {
        self.0
    }
}

/// Returns the display under the pointer on macOS and Windows.
///
/// Returns `None` if the lookup fails, off the main thread on macOS, or on
/// other platforms including Linux. Match the ID against the current displays
/// before using it, since the display configuration can change.
pub fn pointer_display() -> Option<NativeDisplayId> {
    #[cfg(target_os = "macos")]
    {
        let mtm = MainThreadMarker::new()?;
        let point = NSEvent::mouseLocation();
        let screens = NSScreen::screens(mtm);
        for screen in &screens {
            let frame = screen.frame();
            let max_x = frame.origin.x + frame.size.width;
            let max_y = frame.origin.y + frame.size.height;
            if point.x >= frame.origin.x
                && point.x < max_x
                && point.y >= frame.origin.y
                && point.y < max_y
            {
                return Some(NativeDisplayId(u64::from(screen.CGDirectDisplayID())));
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        let mut point = POINT::default();
        unsafe { GetCursorPos(&mut point).ok()? };
        let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONULL) };
        (!monitor.is_invalid()).then_some(NativeDisplayId(monitor.0 as u64))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

/// Sets the application icon from image data on the macOS main thread.
#[cfg(target_os = "macos")]
pub fn set_application_icon_from_bytes(icon_bytes: &[u8]) -> Result<(), PlatformExtError> {
    let ns_app = NSApplication::sharedApplication(
        MainThreadMarker::new().ok_or(PlatformExtError::MainThreadUnavailable)?,
    );
    let data = NSData::with_bytes(icon_bytes);
    let image =
        NSImage::initWithData(NSImage::alloc(), &data).ok_or(PlatformExtError::FailedToLoadIcon)?;
    unsafe {
        ns_app.setApplicationIconImage(Some(&image));
    }
    Ok(())
}

/// Returns [`PlatformExtError::Unsupported`] outside macOS.
#[cfg(not(target_os = "macos"))]
pub fn set_application_icon_from_bytes(_: &[u8]) -> Result<(), PlatformExtError> {
    Err(PlatformExtError::Unsupported)
}

/// Select a compiled app icon on the main thread; None restores the bundle default.
/// Returns false when the named image is absent (for example an unbundled debug run).
#[cfg(target_os = "macos")]
pub fn set_application_icon_named(name: Option<&str>) -> Result<bool, PlatformExtError> {
    let app = NSApplication::sharedApplication(
        MainThreadMarker::new().ok_or(PlatformExtError::MainThreadUnavailable)?,
    );
    let image = match name {
        Some(name) => match NSImage::imageNamed(&objc2_foundation::NSString::from_str(name)) {
            Some(image) => Some(image),
            None => return Ok(false),
        },
        None => None,
    };
    // Called on the main thread; AppKit retains the supplied image.
    unsafe {
        app.setApplicationIconImage(image.as_deref());
    }
    Ok(true)
}

/// Set the native language for this process before AppKit initializes.
///
/// The override is volatile and process-local. None leaves NSArgumentDomain
/// untouched so the operating system's per-app language remains authoritative.
#[cfg(target_os = "macos")]
pub fn set_application_language_override(locale: Option<&str>) {
    let Some(locale) = locale else {
        return;
    };

    let defaults = NSUserDefaults::standardUserDefaults();
    // Foundation exports this immutable NSString constant for the argument domain.
    let current_domain = unsafe { defaults.volatileDomainForName(NSArgumentDomain) };
    let domain = NSMutableDictionary::<NSString, AnyObject>::new();
    domain.addEntriesFromDictionary(&current_domain);

    let key = NSString::from_str("AppleLanguages");
    let value = NSArray::<NSString>::arrayWithObject(&NSString::from_str(locale));
    let value: Retained<AnyObject> = value.into_super().into();
    domain.insert(&*key, &value);

    // The domain contains only the existing command-line values plus a
    // property-list AppleLanguages array, as required by NSUserDefaults.
    unsafe {
        defaults.setVolatileDomain_forName(&domain, NSArgumentDomain);
    }
}

/// Registers a main menu item's submenu as the macOS Window menu.
#[cfg(target_os = "macos")]
pub fn set_windows_menu_from_main_menu_index(index: usize) -> Result<(), PlatformExtError> {
    let ns_app = NSApplication::sharedApplication(
        MainThreadMarker::new().ok_or(PlatformExtError::MainThreadUnavailable)?,
    );
    let main_menu = ns_app
        .mainMenu()
        .ok_or(PlatformExtError::MainMenuUnavailable)?;
    let item = main_menu
        .itemAtIndex(index as isize)
        .ok_or(PlatformExtError::MenuItemUnavailable(index))?;
    let submenu = item
        .submenu()
        .ok_or(PlatformExtError::MenuItemHasNoSubmenu(index))?;

    ns_app.setWindowsMenu(Some(&submenu));
    Ok(())
}

/// Returns [`PlatformExtError::Unsupported`] outside macOS.
#[cfg(not(target_os = "macos"))]
pub fn set_windows_menu_from_main_menu_index(_: usize) -> Result<(), PlatformExtError> {
    Err(PlatformExtError::Unsupported)
}

/// A retained foreground target for restoring focus after a utility window hides.
#[derive(Clone)]
pub struct FrontmostApp {
    #[cfg(target_os = "macos")]
    app: Retained<NSRunningApplication>,
    #[cfg(target_os = "windows")]
    window: windows::Win32::Foundation::HWND,
}
pub fn capture_frontmost() -> Option<FrontmostApp> {
    #[cfg(target_os = "macos")]
    {
        let app = record_frontmost_app()?;
        if app.processIdentifier() == std::process::id() as i32 {
            return None;
        }
        Some(FrontmostApp { app })
    }
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId,
        };
        let window = GetForegroundWindow();
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process));
        if window.is_invalid() || process == std::process::id() {
            None
        } else {
            Some(FrontmostApp { window })
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}
impl FrontmostApp {
    pub fn restore(&self) {
        #[cfg(target_os = "macos")]
        restore_frontmost_app(&Some(self.app.clone()));
        #[cfg(target_os = "windows")]
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow(self.window);
        }
    }
}

/// Fail before hiding the UI if system event injection is unavailable.
pub fn check_paste_access() -> Result<(), &'static str> {
    #[cfg(target_os = "macos")]
    if !objc2_core_graphics::CGPreflightPostEventAccess() {
        return Err("Accessibility permission is required to paste");
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return Err("Pasting into another application is unsupported");
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    Ok(())
}
impl FrontmostApp {
    pub fn is_frontmost(&self) -> bool {
        #[cfg(target_os = "macos")]
        {
            record_frontmost_app()
                .is_some_and(|app| app.processIdentifier() == self.app.processIdentifier())
        }
        #[cfg(target_os = "windows")]
        {
            unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() == self.window }
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            false
        }
    }
    /// The caller restores and waits for this target first. Never inject into
    /// whichever application happened to steal focus during that wait.
    pub fn paste(&self) -> Result<(), &'static str> {
        check_paste_access()?;
        if !self.is_frontmost() {
            return Err("The paste target is no longer focused");
        }
        #[cfg(target_os = "macos")]
        {
            use objc2_core_graphics::{CGEvent, CGEventFlags};
            let down =
                CGEvent::new_keyboard_event(None, 9, true).ok_or("Cannot create paste event")?;
            let up =
                CGEvent::new_keyboard_event(None, 9, false).ok_or("Cannot create paste event")?;
            CGEvent::set_flags(Some(&down), CGEventFlags::MaskCommand);
            CGEvent::set_flags(Some(&up), CGEventFlags::MaskCommand);
            CGEvent::post_to_pid(self.app.processIdentifier(), Some(&down));
            CGEvent::post_to_pid(self.app.processIdentifier(), Some(&up));
            Ok(())
        }
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::UI::Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VK_CONTROL,
                VK_V,
            };
            let key = |vk, flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: vk,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            };
            let inputs = [
                key(VK_CONTROL, Default::default()),
                key(VK_V, Default::default()),
                key(VK_V, KEYEVENTF_KEYUP),
                key(VK_CONTROL, KEYEVENTF_KEYUP),
            ];
            if unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) }
                != inputs.len() as u32
            {
                // Release modifiers even if injection was only partially accepted.
                unsafe {
                    SendInput(&inputs[2..], std::mem::size_of::<INPUT>() as i32);
                }
                return Err("The system rejected the paste event");
            }
            Ok(())
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        Err("Pasting into another application is unsupported")
    }
}

/// Sets the macOS Dock badge count. Zero removes the badge.
/// Returns [`PlatformExtError::Unsupported`] outside macOS.
pub fn set_badge_count(count: usize) -> Result<(), PlatformExtError> {
    #[cfg(target_os = "macos")]
    {
        let app = NSApplication::sharedApplication(
            MainThreadMarker::new().ok_or(PlatformExtError::MainThreadUnavailable)?,
        );
        let label = (count > 0).then(|| objc2_foundation::NSString::from_str(&count.to_string()));
        app.dockTile().setBadgeLabel(label.as_deref());
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = count;
        Err(PlatformExtError::Unsupported)
    }
}

/// Requests attention once without activating the application.
/// Returns [`PlatformExtError::Unsupported`] outside macOS.
pub fn request_attention() -> Result<(), PlatformExtError> {
    #[cfg(target_os = "macos")]
    {
        let app = NSApplication::sharedApplication(
            MainThreadMarker::new().ok_or(PlatformExtError::MainThreadUnavailable)?,
        );
        app.requestUserAttention(objc2_app_kit::NSRequestUserAttentionType::InformationalRequest);
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    Err(PlatformExtError::Unsupported)
}

/// Request the notification badge capability. AppKit's Dock label obeys this
/// permission too. Call on the main thread at the first unread result, not startup.
/// The callback may run on a system thread; dispatch UI work to the app executor.
pub fn request_badge_authorization(on_complete: impl Fn(bool) + Send + Sync + 'static) {
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::Bool;
        use objc2_foundation::{NSBundle, NSError};
        use objc2_user_notifications::{UNAuthorizationOptions, UNUserNotificationCenter};

        // UNUserNotificationCenter raises an exception for unbundled cargo runs.
        if MainThreadMarker::new().is_none() || NSBundle::mainBundle().bundleIdentifier().is_none()
        {
            on_complete(false);
            return;
        }
        let completion = block2::RcBlock::new(move |granted: Bool, error: *mut NSError| {
            // The system owns this NSError for the duration of its callback.
            if let Some(error) = unsafe { error.as_ref() } {
                tracing::warn!(error = %error.localizedDescription(), "badge authorization failed");
            }
            on_complete(granted.as_bool() && error.is_null());
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Badge,
                &completion,
            );
    }
    #[cfg(not(target_os = "macos"))]
    on_complete(false);
}
