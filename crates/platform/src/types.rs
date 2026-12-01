use samtix_core::ipc::IpcMessage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct HotkeyId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MenuId(pub u32);

/// Opaque native window handle (HWND on Windows, XID on X11, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotifyKind {
    Info,
    Warning,
    Error,
}

/// Something the runner must react to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A registered global hotkey fired.
    Hotkey(HotkeyId),
    /// A tray menu item was chosen.
    Menu(MenuId),
    /// The tray icon was clicked (open settings).
    TrayActivated,
    /// A message from the settings app or another instance.
    Ipc(IpcMessage),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Exit,
}
