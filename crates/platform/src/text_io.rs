//! Text in other applications: read and replace the selection, type text,
//! keyboard layouts, and a small popup menu at the cursor. Used by the Text
//! Tools and Snippets modules.
//!
//! Every function here blocks for a moment (it waits for the target app to
//! react), so modules call them from a short-lived worker thread, never from
//! the runner's message loop. Nothing here keeps a window, hook or thread
//! alive between calls.

use std::time::Duration;

/// Modifier state of a key in a [`KeyboardLayout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyShift {
    None,
    Shift,
    /// `AltGr` (`Ctrl+Alt`).
    AltGr,
    ShiftAltGr,
}

/// What one key produces in one shift state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutKey {
    /// Set-1 scan code (physical position).
    pub scan: u16,
    pub shift: KeyShift,
    pub text: String,
}

/// An installed keyboard layout and what its keys type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardLayout {
    /// The `HKL` on Windows.
    pub id: u64,
    pub keys: Vec<LayoutKey>,
}

/// Local wall-clock time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocalTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

/// How long to wait for the user to let go of the hotkey's modifiers.
pub const RELEASE_TIMEOUT: Duration = Duration::from_millis(1000);
/// How long to wait for the target app to put the selection on the clipboard.
pub const COPY_TIMEOUT: Duration = Duration::from_millis(500);
/// How long the target app gets to read a pasted text before the user's own
/// clipboard is put back.
pub const PASTE_SETTLE: Duration = Duration::from_millis(400);

#[cfg(windows)]
pub use crate::windows::text_io::{
    ClipboardBackup, copy_selection, focus_window, foreground_layout, foreground_window,
    installed_layouts, local_time, paste_text, popup_menu, select_to_line_start, switch_layout,
    type_text, wait_for_modifiers_released,
};

/// A window of our own with an edit box, for the `#[ignore]` live tests of
/// the text modules (they must never type into the user's own apps).
#[cfg(windows)]
#[doc(hidden)]
pub use crate::windows::test_edit::TestEditWindow;

/// The text on the clipboard now, if any.
pub fn clipboard_text() -> crate::Result<Option<String>> {
    #[cfg(windows)]
    {
        crate::windows::clipboard_text()
    }
    #[cfg(not(windows))]
    {
        Err(crate::PlatformError::Unsupported)
    }
}

#[cfg(not(windows))]
pub use self::unsupported::*;

#[cfg(not(windows))]
mod unsupported {
    use std::time::Duration;

    use super::{KeyboardLayout, LocalTime};
    use crate::menu::Menu;
    use crate::types::{MenuId, WindowId};
    use crate::{PlatformError, Result};

    /// The user's clipboard, saved before Samtix borrows it.
    #[derive(Debug)]
    pub struct ClipboardBackup;

    impl ClipboardBackup {
        pub fn save() -> Result<Self> {
            Err(PlatformError::Unsupported)
        }
        /// Put the saved contents back, unless the clipboard changed since
        /// `ours` (the sequence number [`paste_text`] returned).
        pub fn restore(self, _ours: Option<u32>) -> Result<()> {
            Err(PlatformError::Unsupported)
        }
    }

    pub fn wait_for_modifiers_released(_timeout: Duration) -> bool {
        true
    }
    pub fn foreground_window() -> Option<WindowId> {
        None
    }
    pub fn focus_window(_w: WindowId) -> bool {
        false
    }
    pub fn copy_selection(_timeout: Duration) -> Result<Option<String>> {
        Err(PlatformError::Unsupported)
    }
    pub fn paste_text(_text: &str) -> Result<u32> {
        Err(PlatformError::Unsupported)
    }
    pub fn type_text(_text: &str) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn select_to_line_start() -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn popup_menu(_menu: &Menu, _rtl: bool) -> Option<MenuId> {
        None
    }
    pub fn installed_layouts() -> Vec<KeyboardLayout> {
        Vec::new()
    }
    pub fn foreground_layout() -> Option<u64> {
        None
    }
    pub fn switch_layout(_w: WindowId, _layout: u64) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn local_time() -> LocalTime {
        LocalTime::default()
    }
}
