use platform_ext::{PlatformExtError, app};

fn appkit_commands() -> [Result<(), PlatformExtError>; 4] {
    [
        app::set_application_icon_from_bytes(&[]),
        app::set_windows_menu_from_main_menu_index(0),
        app::set_badge_count(0),
        app::request_attention(),
    ]
}

#[cfg(not(target_os = "macos"))]
#[test]
fn appkit_commands_report_unsupported() {
    for result in appkit_commands() {
        assert!(matches!(result, Err(PlatformExtError::Unsupported)));
    }
}

#[cfg(target_os = "macos")]
#[test]
fn appkit_requires_the_main_thread() {
    std::thread::spawn(|| {
        assert_eq!(app::pointer_display(), None);
        for result in appkit_commands() {
            assert!(matches!(
                result,
                Err(PlatformExtError::MainThreadUnavailable)
            ));
        }
    })
    .join()
    .unwrap();
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
#[test]
fn pointer_display_is_unavailable_without_a_native_mapping() {
    assert_eq!(app::pointer_display(), None);
}
