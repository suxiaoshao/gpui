use thiserror::Error;

#[derive(Debug, Error)]
pub enum PlatformExtError {
    /// The current platform does not implement the requested operation.
    #[error("operation is unsupported on this platform")]
    Unsupported,
    #[error("main thread is unavailable")]
    MainThreadUnavailable,
    #[error("failed to load application icon")]
    FailedToLoadIcon,
    #[error("main menu is unavailable")]
    MainMenuUnavailable,
    #[error("menu item is unavailable at index {0}")]
    MenuItemUnavailable(usize),
    #[error("menu item at index {0} has no submenu")]
    MenuItemHasNoSubmenu(usize),
}
