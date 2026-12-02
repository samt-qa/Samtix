//! OS side of the Clipboard tool: clipboard listener and formats, the native
//! history popup, the paste-stack keys and indicator, focus and paste.
//!
//! Everything here runs on the runner's UI thread (the thread that runs the
//! event loop) except the clipboard watcher: the UI window, popup and
//! indicator get their messages from that loop, and their callbacks run
//! there too. The watcher ([`start_watching`]) has its own thread, window and
//! message loop, and calls its [`ChangeFn`] there, so reading the clipboard
//! never blocks the UI thread; [`post_to_ui`] hands work back. Nothing exists
//! while the tool is idle: the watcher thread and the message-only UI window
//! are created by [`start_watching`] / [`grab_stack_keys`] and destroyed when
//! neither is in use; the popup and the indicator exist only while they are
//! on screen.
//!
//! The platform only moves bytes. Parsing (`CF_DIB`, `CF_HDROP`), privacy
//! policy, the history and its search are in `samtix-clipboard-core` and the
//! module.

use crate::{Point, Rect, WindowId};

/// What is on the clipboard, read without copying any content.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipMeta {
    /// `GetClipboardSequenceNumber` at the time of reading.
    pub sequence: u32,
    /// Executable of the clipboard owner window (or of the foreground window
    /// when the owner is unknown); empty if it cannot be read.
    pub owner_path: String,
    /// `ExcludeClipboardContentFromMonitorProcessing` or the older
    /// `Clipboard Viewer Ignore` is present.
    pub exclude_monitor: bool,
    /// `CanIncludeInClipboardHistory` is 0.
    pub no_history: bool,
    /// `CanUploadToCloudClipboard` is 0.
    pub no_cloud: bool,
    /// Put there by Samtix itself (history paste, paste stack, sync).
    pub ours: bool,
    pub has_text: bool,
    pub has_html: bool,
    pub has_rtf: bool,
    pub has_image: bool,
    pub has_files: bool,
    /// Pixel size of the image, read from its header only.
    pub image_size: Option<(u32, u32)>,
}

impl ClipMeta {
    /// Marked as private by the app that copied it (password managers).
    pub fn is_private(&self) -> bool {
        self.exclude_monitor || self.no_history || self.no_cloud
    }
}

/// Which formats to copy out of the clipboard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadRequest {
    pub text: bool,
    pub html: bool,
    pub rtf: bool,
    pub image: bool,
    pub files: bool,
    /// Formats larger than this are skipped.
    pub max_bytes: usize,
}

/// Raw clipboard contents. Also what [`write_clipboard`] puts back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipData {
    /// `CF_UNICODETEXT`.
    pub text: Option<String>,
    /// `HTML Format` (UTF-8, with its CF_HTML header).
    pub html: Option<Vec<u8>>,
    /// `Rich Text Format`.
    pub rtf: Option<Vec<u8>>,
    /// `PNG` (preferred when an app offers it: keeps transparency).
    pub png: Option<Vec<u8>>,
    /// `CF_DIB`.
    pub dib: Option<Vec<u8>>,
    /// `CF_HDROP` block.
    pub hdrop: Option<Vec<u8>>,
    /// Write without Samtix's marker format, as another app would (so the
    /// listener records it). Used by tests.
    pub unmarked: bool,
    /// Also add `ExcludeClipboardContentFromMonitorProcessing`, as password
    /// managers do. Used by tests.
    pub private: bool,
}

impl ClipData {
    pub fn is_empty(&self) -> bool {
        self.text.is_none()
            && self.html.is_none()
            && self.rtf.is_none()
            && self.png.is_none()
            && self.dib.is_none()
            && self.hdrop.is_none()
    }
}

/// Keys grabbed while the paste stack is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackKey {
    /// Ctrl+V: put the next item on the clipboard; the key is then passed on
    /// to the focused app.
    Paste,
    /// Esc: end the stack; the key is then passed on.
    Escape,
}

// ---------------------------------------------------------------------------
// Popup
// ---------------------------------------------------------------------------

/// Small preview drawn at the start of a row: top-down straight-alpha BGRA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupThumb {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PopupRow {
    pub id: u64,
    /// One line of content (already shortened).
    pub title: String,
    /// Kind, age, origin — already localised.
    pub detail: String,
    pub pinned: bool,
    /// The content reads right-to-left (its first strong character).
    pub rtl: bool,
    pub thumb: Option<PopupThumb>,
}

/// Every visible string of the popup, localised by the caller.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PopupText {
    pub placeholder: String,
    pub empty: String,
    pub no_match: String,
    pub hint: String,
    pub menu_paste: String,
    pub menu_paste_plain: String,
    pub menu_pin: String,
    pub menu_unpin: String,
    pub menu_delete: String,
    pub menu_clear: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupAction {
    /// The popup is already gone and focus is back on the target window.
    Paste {
        id: u64,
        plain: bool,
    },
    SetPinned {
        id: u64,
        pinned: bool,
    },
    Delete {
        id: u64,
    },
    /// Remove everything that is not pinned.
    ClearUnpinned,
}

/// Rows for a search query.
pub type QueryFn = Box<dyn FnMut(&str) -> Vec<PopupRow>>;
/// Receives popup actions.
pub type ActionFn = Box<dyn FnMut(PopupAction)>;
/// Receives paste-stack keys.
pub type StackKeyFn = Box<dyn FnMut(StackKey)>;
/// Called on the clipboard watcher thread after every clipboard change.
pub type ChangeFn = Box<dyn FnMut() + Send>;

pub struct PopupOptions {
    pub rtl: bool,
    pub dark: bool,
    pub text: PopupText,
    /// Window to give focus back to (the app that was active).
    pub target: Option<WindowId>,
    /// Screen point to open at (caret or cursor), physical pixels.
    pub anchor: Point,
    /// Rows for a search query; called on open and on every edit.
    pub query: QueryFn,
    /// Called for pin/delete while open (rows are queried again after), and
    /// once for a paste after the popup closed.
    pub on_action: ActionFn,
}

impl std::fmt::Debug for PopupOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PopupOptions")
            .field("rtl", &self.rtl)
            .field("dark", &self.dark)
            .field("anchor", &self.anchor)
            .finish_non_exhaustive()
    }
}

/// Top-left corner for a `size` popup opened at `anchor` inside `work`:
/// below the anchor, towards the reading direction's end (right in LTR,
/// left in RTL), flipped above / to the other side near an edge and finally
/// clamped into the work area.
pub fn place_popup(anchor: Point, size: (i32, i32), work: Rect, rtl: bool, gap: i32) -> Point {
    let (w, h) = size;
    let right = anchor.x;
    let left = anchor.x - w;
    let fits_right = right + w <= work.x + work.width;
    let fits_left = left >= work.x;
    let x = match (rtl, fits_right, fits_left) {
        (false, true, _) | (true, true, false) => right,
        _ => left,
    };
    let below = anchor.y + gap;
    let y = if below + h <= work.y + work.height {
        below
    } else {
        anchor.y - gap - h
    };
    Point {
        x: x.min(work.x + work.width - w).max(work.x),
        y: y.min(work.y + work.height - h).max(work.y),
    }
}

#[cfg(windows)]
pub use crate::windows::always_on_top::foreground_window;
#[cfg(windows)]
pub use crate::windows::clip_formats::{clipboard_meta, read_clipboard, write_clipboard};
#[cfg(windows)]
pub use crate::windows::clip_indicator::{hide_indicator, show_indicator};
#[cfg(windows)]
pub use crate::windows::clip_paste::{
    anchor_point, inject_ctrl_v, inject_key, paste_into, system_dark,
};
#[cfg(windows)]
pub use crate::windows::clip_popup::{close_popup, popup_is_open, show_popup};
#[cfg(windows)]
pub use crate::windows::clip_window::{
    grab_stack_keys, is_watching, post_to_ui, pump_messages, release_stack_keys,
    stack_keys_grabbed, start_watching, stop_watching, write_clipboard_later,
};

#[cfg(not(windows))]
pub use self::unsupported::*;

#[cfg(not(windows))]
mod unsupported {
    //! Not implemented on this OS yet.
    use super::{ChangeFn, ClipData, ClipMeta, PopupOptions, ReadRequest, StackKey};
    use crate::{PlatformError, Point, Result, WindowId};

    pub fn clipboard_meta() -> Result<ClipMeta> {
        Err(PlatformError::Unsupported)
    }
    pub fn read_clipboard(_req: &ReadRequest) -> Result<ClipData> {
        Err(PlatformError::Unsupported)
    }
    pub fn write_clipboard(_data: &ClipData) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn write_clipboard_later(_data: ClipData) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn start_watching(_on_change: ChangeFn) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn post_to_ui(_task: Box<dyn FnOnce() + Send>) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn stop_watching() {}
    pub fn pump_messages(_for: std::time::Duration) {}
    pub fn is_watching() -> bool {
        false
    }
    pub fn grab_stack_keys(_on_key: Box<dyn FnMut(StackKey)>) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn release_stack_keys() {}
    pub fn stack_keys_grabbed() -> bool {
        false
    }
    pub fn show_popup(_options: PopupOptions) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn popup_is_open() -> bool {
        false
    }
    pub fn close_popup() {}
    pub fn show_indicator(_text: &str, _rtl: bool, _dark: bool) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn hide_indicator() {}
    pub fn paste_into(_target: Option<WindowId>) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn inject_ctrl_v() {}
    pub fn inject_key(_vk: u32) {}
    pub fn anchor_point() -> Point {
        Point::default()
    }
    pub fn system_dark() -> bool {
        false
    }
    pub fn foreground_window() -> Option<WindowId> {
        None
    }
}

/// Encrypt / decrypt data for the current Windows user (DPAPI). Used for the
/// persisted history and the sync keys; other users and other machines
/// cannot read the result.
pub mod secret {
    use crate::Result;

    /// Extra entropy so other DPAPI users on the account cannot decrypt
    /// Samtix blobs by accident.
    const ENTROPY: &[u8] = b"Samtix clipboard v1";

    pub fn protect(data: &[u8]) -> Result<Vec<u8>> {
        imp::protect(data, ENTROPY)
    }

    pub fn unprotect(data: &[u8]) -> Result<Vec<u8>> {
        imp::unprotect(data, ENTROPY)
    }

    #[cfg(windows)]
    use crate::windows::dpapi as imp;

    #[cfg(not(windows))]
    mod imp {
        use crate::{PlatformError, Result};
        pub fn protect(_d: &[u8], _e: &[u8]) -> Result<Vec<u8>> {
            Err(PlatformError::Unsupported)
        }
        pub fn unprotect(_d: &[u8], _e: &[u8]) -> Result<Vec<u8>> {
            Err(PlatformError::Unsupported)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };

    #[test]
    fn popup_opens_below_the_anchor_in_reading_direction() {
        let p = place_popup(Point { x: 500, y: 300 }, (380, 460), WORK, false, 8);
        assert_eq!((p.x, p.y), (500, 308));
        let p = place_popup(Point { x: 500, y: 300 }, (380, 460), WORK, true, 8);
        assert_eq!((p.x, p.y), (120, 308));
    }

    #[test]
    fn popup_flips_and_clamps_at_edges() {
        // Bottom-right corner: above and to the left.
        let p = place_popup(Point { x: 1900, y: 1000 }, (380, 460), WORK, false, 8);
        assert_eq!((p.x, p.y), (1520, 1000 - 8 - 460));
        // RTL near the left edge: to the right.
        let p = place_popup(Point { x: 100, y: 10 }, (380, 460), WORK, true, 8);
        assert_eq!(p.x, 100);
        // Larger than the space above and below: clamped inside.
        let tall = Rect {
            height: 500,
            ..WORK
        };
        let p = place_popup(Point { x: 10, y: 250 }, (380, 460), tall, false, 8);
        assert!(p.y >= 0 && p.y + 460 <= 500);
        // Negative monitor coordinates.
        let left = Rect {
            x: -1280,
            y: 0,
            width: 1280,
            height: 1024,
        };
        let p = place_popup(Point { x: -10, y: 10 }, (380, 460), left, false, 8);
        assert!(p.x >= -1280 && p.x + 380 <= 0);
    }

    #[test]
    fn private_flags() {
        let mut m = ClipMeta::default();
        assert!(!m.is_private());
        m.no_cloud = true;
        assert!(m.is_private());
        assert!(ClipData::default().is_empty());
    }
}
