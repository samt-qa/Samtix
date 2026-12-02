//! Shared stub implementation for operating systems that are not supported
//! yet (Linux, macOS). Everything compiles and the runner works headless
//! (settings + IPC), while OS integrations return `Unsupported`.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};

use samtix_core::hotkey::Hotkey;

use crate::{
    Autostart, Clipboard, Cursor, Event, EventLoop, EventProxy, Flow, HotkeyId, Hotkeys, Menu,
    Notifier, NotifyKind, Overlay, PlatformError, Point, Rect, Result, ScreenCapture, Tray,
    WindowId, WindowOps,
};

pub fn config_dir() -> Result<PathBuf> {
    directories::ProjectDirs::from(
        "",
        samtix_core::brand::VENDOR_DIR,
        samtix_core::brand::PRODUCT_DIR,
    )
    .map(|d| d.config_dir().to_owned())
    .ok_or_else(|| PlatformError::Os("no home directory".into()))
}

pub fn remove_autostart() -> Result<()> {
    Ok(())
}

/// Holds an exclusive lock on `runner.lock` for the life of the process.
#[derive(Debug)]
pub struct InstanceGuard {
    _file: File,
}

pub fn acquire_single_instance() -> Result<Option<InstanceGuard>> {
    let dir = config_dir()?;
    std::fs::create_dir_all(&dir)?;
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("runner.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(InstanceGuard { _file: file })),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

pub fn relaunch_elevated(_args: &[String]) -> Result<bool> {
    Err(PlatformError::Unsupported)
}

pub fn is_elevated() -> bool {
    false
}

pub fn hotkey_available(_hotkey: &samtix_core::hotkey::Hotkey) -> Result<bool> {
    Err(PlatformError::Unsupported)
}

pub fn open_path(path: &Path) -> Result<()> {
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener).arg(path).spawn()?;
    Ok(())
}

#[derive(Clone)]
pub struct ProxyInner(Sender<Event>);

impl ProxyInner {
    pub fn send(&self, event: Event) -> Result<()> {
        self.0
            .send(event)
            .map_err(|_| PlatformError::Os("event loop has exited".into()))
    }
}

pub struct NativePlatform {
    tx: Sender<Event>,
    rx: Receiver<Event>,
}

impl NativePlatform {
    pub fn new() -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        Ok(Self { tx, rx })
    }
}

impl EventLoop for NativePlatform {
    fn proxy(&self) -> EventProxy {
        EventProxy(ProxyInner(self.tx.clone()))
    }

    fn run(&mut self, handler: &mut dyn FnMut(&mut Self, Event) -> Flow) -> Result<()> {
        while let Ok(event) = self.rx.recv() {
            if handler(self, event) == Flow::Exit {
                break;
            }
        }
        Ok(())
    }
}

impl Hotkeys for NativePlatform {
    fn register_hotkey(&mut self, _id: HotkeyId, _hotkey: &Hotkey) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    fn unregister_hotkey(&mut self, _id: HotkeyId) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
}

impl Tray for NativePlatform {
    fn set_tooltip(&mut self, _text: &str) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    fn set_menu(&mut self, _menu: Menu, _rtl: bool) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
}

impl Notifier for NativePlatform {
    fn notify(&mut self, _kind: NotifyKind, title: &str, body: &str) -> Result<()> {
        tracing::info!("notification: {title}: {body}");
        Err(PlatformError::Unsupported)
    }
}

impl Autostart for NativePlatform {
    fn autostart_enabled(&self) -> Result<bool> {
        Err(PlatformError::Unsupported)
    }
    fn set_autostart(&mut self, _enabled: bool) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
}

impl WindowOps for NativePlatform {
    fn foreground_window(&self) -> Option<WindowId> {
        None
    }
    fn set_topmost(&mut self, _window: WindowId, _topmost: bool) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    fn is_topmost(&self, _window: WindowId) -> Result<bool> {
        Err(PlatformError::Unsupported)
    }
    fn process_name(&self, _window: WindowId) -> Result<String> {
        Err(PlatformError::Unsupported)
    }
}

impl ScreenCapture for NativePlatform {
    fn pixel_at(&self, _p: Point) -> Result<u32> {
        Err(PlatformError::Unsupported)
    }
    fn capture(&self, _rect: Rect) -> Result<Vec<u32>> {
        Err(PlatformError::Unsupported)
    }
}

impl Cursor for NativePlatform {
    fn cursor_position(&self) -> Result<Point> {
        Err(PlatformError::Unsupported)
    }
}

impl Clipboard for NativePlatform {
    fn set_clipboard_text(&mut self, _text: &str) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
}

impl Overlay for NativePlatform {
    fn show_overlay(&mut self, _rect: Rect) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    fn hide_overlay(&mut self) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
}

impl crate::ExplorerMenu for NativePlatform {
    fn sync_explorer_menu(
        &mut self,
        want: bool,
        report: Box<dyn FnOnce(crate::shell_menu::modern_menu::Status) + Send>,
    ) {
        use crate::shell_menu::modern_menu::Status;
        report(if want {
            Status::Unavailable("Windows 11 only".into())
        } else {
            Status::Off
        });
    }
}
