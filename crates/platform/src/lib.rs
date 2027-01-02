//! Platform abstraction layer.
//!
//! Everything OS-specific goes through the traits in this file. Each OS has its
//! own implementation behind `#[cfg(target_os = ...)]`; modules never call
//! Win32 (or X11/Cocoa) directly. `unsafe` code is only allowed in
//! `windows/`, and every block carries a `// SAFETY:` comment.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod clipboard;
pub mod clipboard_tool;
pub mod closed_windows;
pub mod drop_shelf;
pub mod fsops;
pub mod ipc;
pub mod menu;
pub mod perf;
pub mod perf_bar;
pub mod picker;
pub mod pin;
pub mod ports;
pub mod screenshot;
pub mod shell_menu;
pub mod sound;
pub mod store;
pub mod text_io;
pub mod thermal;
mod types;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as imp;

#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(all(unix, not(target_os = "macos")))]
use linux as imp;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as imp;

#[cfg(not(windows))]
mod unsupported;

use std::path::PathBuf;

use samtix_core::hotkey::Hotkey;

pub use menu::{Menu, MenuItem};
pub use types::{Event, Flow, HotkeyId, MenuId, NotifyKind, Point, Rect, WindowId};

/// The concrete platform for the OS this binary targets.
pub use imp::NativePlatform;
pub use imp::{InstanceGuard, acquire_single_instance};

#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("not supported on this operating system yet")]
    Unsupported,
    #[error("hotkey {0} is already in use by another program")]
    HotkeyInUse(Hotkey),
    #[error("OS error: {0}")]
    Os(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, PlatformError>;

/// Name of the marker file that turns on portable mode. The portable zip
/// ships it next to the executables.
pub const PORTABLE_MARKER: &str = "portable.txt";

/// Settings directory.
///
/// In portable mode (a [`PORTABLE_MARKER`] file next to the executable) this
/// is the `data` folder beside it, so the whole app lives in one folder.
/// The Microsoft Store build uses its package folder ([`store`]). Otherwise
/// it is the per-user folder (`%APPDATA%\Samt\Samtix` on Windows).
pub fn config_dir() -> Result<PathBuf> {
    let exe = std::env::current_exe()?;
    if let Some(dir) = exe.parent().and_then(portable_data_dir) {
        return Ok(dir);
    }
    if store::is_store()
        && let Some(dir) = store::local_state()
    {
        return Ok(dir);
    }
    imp::config_dir()
}

/// The portable data folder for executables in `exe_dir`, if portable mode is on.
pub fn portable_data_dir(exe_dir: &std::path::Path) -> Option<PathBuf> {
    exe_dir
        .join(PORTABLE_MARKER)
        .is_file()
        .then(|| exe_dir.join("data"))
}

/// Remove the "start with Windows" entry, whoever created it. Used by the
/// uninstaller (`samtix --uninstall`).
pub fn remove_autostart() -> Result<()> {
    imp::remove_autostart()
}

/// Log directory (inside the config directory).
pub fn log_dir() -> Result<PathBuf> {
    Ok(config_dir()?.join("logs"))
}

// ---------------------------------------------------------------------------
// Traits
// ---------------------------------------------------------------------------

/// Global, system-wide shortcuts.
pub trait Hotkeys {
    /// Register `hotkey` under `id`. Fails with [`PlatformError::HotkeyInUse`]
    /// when another program owns it.
    fn register_hotkey(&mut self, id: HotkeyId, hotkey: &Hotkey) -> Result<()>;
    fn unregister_hotkey(&mut self, id: HotkeyId) -> Result<()>;
}

/// Notification-area (system tray) icon with a context menu.
pub trait Tray {
    fn set_tooltip(&mut self, text: &str) -> Result<()>;
    /// Replace the context menu. `rtl` lays the menu out right-to-left.
    fn set_menu(&mut self, menu: Menu, rtl: bool) -> Result<()>;
}

/// Short user-visible notifications.
pub trait Notifier {
    fn notify(&mut self, kind: NotifyKind, title: &str, body: &str) -> Result<()>;
}

/// Start with the user session.
pub trait Autostart {
    fn autostart_enabled(&self) -> Result<bool>;
    fn set_autostart(&mut self, enabled: bool) -> Result<()>;
}

/// The Samtix submenu in the Windows 11 File Explorer menu
/// ([`shell_menu::modern_menu`]).
pub trait ExplorerMenu {
    /// Bring the menu in line with `want` in the background (it talks to the
    /// deployment service and can take seconds); `report` gets the outcome
    /// on that background thread.
    fn sync_explorer_menu(
        &mut self,
        want: bool,
        report: Box<dyn FnOnce(shell_menu::modern_menu::Status) + Send>,
    );
}

/// Event loop of the runner. Platform events, hotkeys, tray clicks and
/// messages posted through [`EventProxy`] all arrive in `handler`.
pub trait EventLoop: Sized {
    fn proxy(&self) -> EventProxy;
    fn run(&mut self, handler: &mut dyn FnMut(&mut Self, Event) -> Flow) -> Result<()>;
}

/// Window operations (Always on Top, Phase 2).
pub trait WindowOps {
    fn foreground_window(&self) -> Option<WindowId>;
    fn set_topmost(&mut self, window: WindowId, topmost: bool) -> Result<()>;
    fn is_topmost(&self, window: WindowId) -> Result<bool>;
    fn process_name(&self, window: WindowId) -> Result<String>;
}

/// Reading screen pixels (Color Picker, Phase 3).
pub trait ScreenCapture {
    /// sRGB color `0xRRGGBB` of the physical pixel at `p`.
    fn pixel_at(&self, p: Point) -> Result<u32>;
    /// `rect` as row-major `0xRRGGBB` pixels.
    fn capture(&self, rect: Rect) -> Result<Vec<u32>>;
}

/// Mouse cursor position in physical pixels (virtual-desktop coordinates).
pub trait Cursor {
    fn cursor_position(&self) -> Result<Point>;
}

pub trait Clipboard {
    fn set_clipboard_text(&mut self, text: &str) -> Result<()>;
}

/// Native transparent always-on-top surfaces (picker lens, window frame).
/// Shapes are defined in Phase 2/3; this is the lifecycle contract.
pub trait Overlay {
    fn show_overlay(&mut self, rect: Rect) -> Result<()>;
    fn hide_overlay(&mut self) -> Result<()>;
}

/// Cross-thread handle to wake the event loop with a user event.
#[derive(Clone)]
pub struct EventProxy(imp::ProxyInner);

impl EventProxy {
    pub fn send(&self, event: Event) -> Result<()> {
        self.0.send(event)
    }
}

impl std::fmt::Debug for EventProxy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EventProxy")
    }
}

/// Restart the current executable elevated (UAC prompt on Windows). Returns
/// `Ok(true)` if the elevated copy was started and this one should exit.
pub fn relaunch_elevated(args: &[String]) -> Result<bool> {
    imp::relaunch_elevated(args)
}

pub fn is_elevated() -> bool {
    imp::is_elevated()
}

/// Start a helper program (settings app, tool windows) without handing it
/// our elevation.
///
/// When this process is elevated (Windows "run as administrator"), `exe` is
/// started through the desktop shell so it runs with the signed-in user's
/// normal rights; if that is not possible, nothing is started and an error is
/// returned (never an elevated fallback). Otherwise this is a plain spawn.
pub fn spawn_unelevated(exe: &std::path::Path, args: &[std::ffi::OsString]) -> std::io::Result<()> {
    #[cfg(windows)]
    if is_elevated() {
        return windows::user_session::spawn_unelevated(exe, args);
    }
    std::process::Command::new(exe).args(args).spawn().map(drop)
}

/// Open a folder or file with the system shell.
pub fn open_path(path: &std::path::Path) -> Result<()> {
    imp::open_path(path)
}

/// Whether `hotkey` is free, i.e. no other program has registered it.
/// `Err(Unsupported)` where global hotkeys are not implemented yet.
pub fn hotkey_available(hotkey: &Hotkey) -> Result<bool> {
    imp::hotkey_available(hotkey)
}
