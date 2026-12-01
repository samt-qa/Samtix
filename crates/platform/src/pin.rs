//! Window pinning primitives for the Always on Top module.
//!
//! The pin state (which windows Samtix pinned, their frames and the event
//! hooks that keep the frames in place) lives on the thread that runs the
//! event loop. Call these functions from that thread only: the event hooks
//! deliver their callbacks through its message loop.
//!
//! Policy (which windows may be pinned, exclusions, Game Mode, sounds) belongs
//! to the module; this layer only does what it is told.

/// Frame drawn around a pinned window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameStyle {
    /// sRGB `0xRRGGBB`.
    pub color: u32,
    /// Logical pixels (scaled by the window's DPI).
    pub thickness: u32,
    /// Percent, 0–100.
    pub opacity: u8,
    /// Follow the window's rounded corners (Windows 11).
    pub rounded: bool,
}

/// What the module needs to know about a window to decide whether to pin it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WindowInfo {
    /// Full path of the owning executable; empty when it cannot be read
    /// (for example a protected process).
    pub process_path: String,
    /// Window class name.
    pub class_name: String,
    /// The desktop / shell window itself.
    pub shell: bool,
}

/// How a pinned window's frame is currently drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    None,
    /// The window's own DWM border is recoloured (Windows 11).
    Dwm,
    /// A separate click-through layered window around the window.
    Overlay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PinSound {
    On,
    Off,
}

// Ghost mode: `ghost(w, frame, opacity)` makes a window semi-transparent
// (`opacity` percent) and click-through, pinning it first if needed;
// `unghost` restores it exactly (and unpins it if the ghost pinned it).
// Unpinning a ghost, `unpin_all` and the end of the pin state also restore
// it. Ghosts are tracked as pinned windows, so no extra hook or thread.
#[cfg(windows)]
pub use crate::windows::always_on_top::{
    accent_color, active_hooks, adopt_pinned, foreground_window, frame_kind, game_mode_active,
    ghost, ghosted_windows, is_ghosted, is_pinned, is_topmost, overlay_rect, pin, pinned_windows,
    play_sound, set_frame, set_ghost_opacity, unghost, unghost_all, unpin, unpin_all, window_info,
};

#[cfg(not(windows))]
pub use self::unsupported::*;

#[cfg(not(windows))]
mod unsupported {
    use super::{FrameKind, FrameStyle, PinSound, WindowInfo};
    use crate::{PlatformError, Rect, Result, WindowId};

    pub fn foreground_window() -> Option<WindowId> {
        None
    }
    pub fn window_info(_w: WindowId) -> Result<WindowInfo> {
        Err(PlatformError::Unsupported)
    }
    pub fn is_topmost(_w: WindowId) -> Result<bool> {
        Err(PlatformError::Unsupported)
    }
    pub fn pin(_w: WindowId, _frame: Option<FrameStyle>) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn unpin(_w: WindowId) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn is_pinned(_w: WindowId) -> bool {
        false
    }
    pub fn pinned_windows() -> Vec<WindowId> {
        Vec::new()
    }
    pub fn unpin_all() -> usize {
        0
    }
    pub fn adopt_pinned(_frame: Option<FrameStyle>) -> usize {
        0
    }
    pub fn set_frame(_frame: Option<FrameStyle>) {}
    pub fn active_hooks() -> usize {
        0
    }
    pub fn frame_kind(_w: WindowId) -> Option<FrameKind> {
        None
    }
    pub fn overlay_rect(_w: WindowId) -> Option<Rect> {
        None
    }
    pub fn game_mode_active() -> bool {
        false
    }
    pub fn accent_color() -> Option<u32> {
        None
    }
    pub fn play_sound(_sound: PinSound) {}
    pub fn ghost(_w: WindowId, _frame: Option<FrameStyle>, _opacity: u8) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn unghost(_w: WindowId) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn is_ghosted(_w: WindowId) -> bool {
        false
    }
    pub fn ghosted_windows() -> Vec<WindowId> {
        Vec::new()
    }
    pub fn unghost_all() -> usize {
        0
    }
    pub fn set_ghost_opacity(_opacity: u8) {}
}
