//! Hidden runner window, message loop, tray icon, global hotkeys and
//! notifications.
//!
//! Derived from PowerToys `src/runner/tray_icon.cpp` (hidden window owning the
//! icon, `TaskbarCreated` re-registration after Explorer restarts,
//! `SetForegroundWindow` before `TrackPopupMenu`) and
//! `src/runner/centralized_hotkeys.cpp` (`RegisterHotKey` with `MOD_NOREPEAT`
//! on the runner window, `WM_HOTKEY` dispatch).

use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use ::windows::Win32::Foundation::{
    ERROR_HOTKEY_ALREADY_REGISTERED, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use ::windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics, HICON, HMENU,
    MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, RegisterClassW,
    RegisterWindowMessageW, SM_CXSMICON, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LAYOUTRTL,
    TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu,
    TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU, WM_HOTKEY, WM_LBUTTONUP, WM_NULL,
    WM_RBUTTONUP, WNDCLASSW, WS_EX_TOOLWINDOW, WS_OVERLAPPED,
};
use ::windows::core::{HSTRING, PCWSTR, w};
use samtix_core::hotkey::Hotkey;

use super::{copy_wide, icon, keys, os_err};
use crate::{
    Event, EventLoop, EventProxy, Flow, HotkeyId, Hotkeys, Menu, MenuId, MenuItem, Notifier,
    NotifyKind, PlatformError, Result, Tray,
};

const WM_TRAY: u32 = WM_APP + 1;
const WM_WAKE: u32 = WM_APP + 2;
const TRAY_UID: u32 = 1;
const CLASS_NAME: PCWSTR = w!("SamtixRunnerWindow");

/// Registered id of the `TaskbarCreated` broadcast (Explorer restarted).
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

enum Internal {
    Event(Event),
    ShowMenu,
    RecreateTray,
}

thread_local! {
    /// Filled by the window procedure, drained by the loop after each message.
    static PENDING: RefCell<VecDeque<Internal>> = const { RefCell::new(VecDeque::new()) };
}

fn push(i: Internal) {
    PENDING.with(|p| p.borrow_mut().push_back(i));
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            push(Internal::Event(Event::Hotkey(HotkeyId(wparam.0 as u32))));
            LRESULT(0)
        }
        WM_TRAY => {
            match lparam.0 as u32 {
                WM_RBUTTONUP | WM_CONTEXTMENU => push(Internal::ShowMenu),
                WM_LBUTTONUP => push(Internal::Event(Event::TrayActivated)),
                _ => {}
            }
            LRESULT(0)
        }
        WM_WAKE => LRESULT(0),
        m if m != 0 && m == TASKBAR_CREATED.load(Ordering::Relaxed) => {
            push(Internal::RecreateTray);
            LRESULT(0)
        }
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[derive(Clone)]
pub struct ProxyInner {
    hwnd: isize,
    queue: Arc<Mutex<VecDeque<Event>>>,
}

impl ProxyInner {
    pub fn send(&self, event: Event) -> Result<()> {
        self.queue
            .lock()
            .map_err(|_| PlatformError::Os("event queue poisoned".into()))?
            .push_back(event);
        // SAFETY: PostMessageW is thread-safe; a stale HWND just fails.
        unsafe {
            PostMessageW(
                Some(HWND(self.hwnd as *mut _)),
                WM_WAKE,
                WPARAM(0),
                LPARAM(0),
            )
        }
        .map_err(os_err)
    }
}

pub struct NativePlatform {
    hwnd: HWND,
    icon: HICON,
    tray_added: bool,
    tooltip: String,
    menu: Menu,
    rtl: bool,
    hotkeys: BTreeSet<HotkeyId>,
    queue: Arc<Mutex<VecDeque<Event>>>,
}

impl NativePlatform {
    /// Create the hidden runner window and the tray icon. Must be called on
    /// the thread that will run the loop.
    pub fn new() -> Result<Self> {
        // SAFETY: plain Win32 setup calls with valid, 'static class/title
        // strings; the window procedure is a valid `extern "system"` fn.
        unsafe {
            // Per-Monitor v2 so coordinates are physical pixels on every screen.
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

            let hinstance = GetModuleHandleW(None).map_err(os_err)?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinstance.into(),
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            // Re-registration fails harmlessly if the class already exists.
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0),
                CLASS_NAME,
                w!("Samtix"),
                WS_OVERLAPPED,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .map_err(os_err)?;
            TASKBAR_CREATED.store(
                RegisterWindowMessageW(w!("TaskbarCreated")),
                Ordering::Relaxed,
            );
            let size = GetSystemMetrics(SM_CXSMICON).max(16) as u32;
            let icon = icon::create_brand_icon(size)?;
            let mut this = Self {
                hwnd,
                icon,
                tray_added: false,
                tooltip: samtix_core::brand::NAME_EN.to_owned(),
                menu: Menu::new(),
                rtl: false,
                hotkeys: BTreeSet::new(),
                queue: Arc::new(Mutex::new(VecDeque::new())),
            };
            this.add_tray();
            Ok(this)
        }
    }

    fn base_nid(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_UID,
            ..Default::default()
        }
    }

    fn add_tray(&mut self) {
        let mut nid = self.base_nid();
        nid.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        nid.uCallbackMessage = WM_TRAY;
        nid.hIcon = self.icon;
        copy_wide(&mut nid.szTip, &self.tooltip);
        // SAFETY: `nid` is fully initialised and references our live window.
        // Explorer may not be ready at logon; TaskbarCreated retries later.
        self.tray_added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
        if !self.tray_added {
            tracing::warn!("tray icon not added yet (Explorer not ready?)");
        }
    }

    pub(crate) fn build_menu(items: &[MenuItem]) -> Result<HMENU> {
        // SAFETY: menu handles are created here and either attached to the
        // parent menu (which then owns them) or destroyed on error.
        unsafe {
            let menu = CreatePopupMenu().map_err(os_err)?;
            for item in items {
                let r = match item {
                    MenuItem::Action { id, label, enabled } => {
                        let flags = if *enabled {
                            MF_STRING
                        } else {
                            MF_STRING | MF_GRAYED
                        };
                        AppendMenuW(menu, flags, id.0 as usize, &HSTRING::from(label.as_str()))
                    }
                    MenuItem::Check {
                        id,
                        label,
                        checked,
                        enabled,
                    } => {
                        let mut flags = MF_STRING;
                        if *checked {
                            flags |= MF_CHECKED;
                        }
                        if !*enabled {
                            flags |= MF_GRAYED;
                        }
                        AppendMenuW(menu, flags, id.0 as usize, &HSTRING::from(label.as_str()))
                    }
                    MenuItem::Submenu { label, items } => match Self::build_menu(items) {
                        Ok(sub) => AppendMenuW(
                            menu,
                            MF_POPUP,
                            sub.0 as usize,
                            &HSTRING::from(label.as_str()),
                        ),
                        Err(e) => {
                            let _ = DestroyMenu(menu);
                            return Err(e);
                        }
                    },
                    MenuItem::Separator => AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()),
                };
                if let Err(e) = r {
                    let _ = DestroyMenu(menu);
                    return Err(os_err(e));
                }
            }
            Ok(menu)
        }
    }

    /// Show the context menu at the cursor and return the chosen item.
    fn show_menu(&mut self) -> Option<MenuId> {
        let menu = match Self::build_menu(&self.menu.items) {
            Ok(m) => m,
            Err(e) => {
                tracing::error!("cannot build tray menu: {e}");
                return None;
            }
        };
        let mut pt = POINT::default();
        // SAFETY: `menu` is a valid popup menu destroyed below; `self.hwnd` is
        // our window. SetForegroundWindow + WM_NULL is the documented way to
        // make the menu close when the user clicks elsewhere.
        let cmd = unsafe {
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let mut flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
            flags |= if self.rtl {
                TPM_LAYOUTRTL | TPM_RIGHTALIGN
            } else {
                TPM_LEFTALIGN
            };
            let cmd = TrackPopupMenu(menu, flags, pt.x, pt.y, None, self.hwnd, None);
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            cmd.0
        };
        (cmd > 0).then_some(MenuId(cmd as u32))
    }
}

impl Drop for NativePlatform {
    fn drop(&mut self) {
        for id in std::mem::take(&mut self.hotkeys) {
            // SAFETY: ids were registered on this window.
            unsafe {
                let _ = UnregisterHotKey(Some(self.hwnd), id.0 as i32);
            }
        }
        let nid = self.base_nid();
        // SAFETY: removing our own icon, then destroying our own window/icon.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            let _ = DestroyWindow(self.hwnd);
            let _ = DestroyIcon(self.icon);
        }
    }
}

impl EventLoop for NativePlatform {
    fn proxy(&self) -> EventProxy {
        EventProxy(ProxyInner {
            hwnd: self.hwnd.0 as isize,
            queue: Arc::clone(&self.queue),
        })
    }

    fn run(&mut self, handler: &mut dyn FnMut(&mut Self, Event) -> Flow) -> Result<()> {
        let mut msg = MSG::default();
        loop {
            // SAFETY: standard message loop on the thread owning the window.
            let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
            match r.0 {
                0 => return Ok(()), // WM_QUIT
                -1 => return Err(PlatformError::Os("GetMessageW failed".into())),
                _ => {}
            }
            // SAFETY: `msg` was filled by GetMessageW.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            loop {
                let next = PENDING.with(|p| p.borrow_mut().pop_front()).or_else(|| {
                    self.queue
                        .lock()
                        .ok()
                        .and_then(|mut q| q.pop_front())
                        .map(Internal::Event)
                });
                let Some(item) = next else { break };
                let event = match item {
                    Internal::Event(e) => Some(e),
                    Internal::ShowMenu => self.show_menu().map(Event::Menu),
                    Internal::RecreateTray => {
                        self.add_tray();
                        None
                    }
                };
                if let Some(event) = event
                    && handler(self, event) == Flow::Exit
                {
                    return Ok(());
                }
            }
        }
    }
}

impl Hotkeys for NativePlatform {
    fn register_hotkey(&mut self, id: HotkeyId, hotkey: &Hotkey) -> Result<()> {
        if self.hotkeys.contains(&id) {
            self.unregister_hotkey(id)?;
        }
        let (mods, vk) = keys::split(hotkey);
        // SAFETY: registering on our own window with a caller-chosen id.
        match unsafe { RegisterHotKey(Some(self.hwnd), id.0 as i32, mods, vk) } {
            Ok(()) => {
                self.hotkeys.insert(id);
                Ok(())
            }
            Err(e) if e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() => {
                Err(PlatformError::HotkeyInUse(*hotkey))
            }
            Err(e) => Err(os_err(e)),
        }
    }

    fn unregister_hotkey(&mut self, id: HotkeyId) -> Result<()> {
        if !self.hotkeys.remove(&id) {
            return Ok(());
        }
        // SAFETY: `id` was registered on this window.
        unsafe { UnregisterHotKey(Some(self.hwnd), id.0 as i32) }.map_err(os_err)
    }
}

impl Tray for NativePlatform {
    fn set_tooltip(&mut self, text: &str) -> Result<()> {
        text.clone_into(&mut self.tooltip);
        let mut nid = self.base_nid();
        nid.uFlags = NIF_TIP;
        copy_wide(&mut nid.szTip, text);
        // SAFETY: modifying our own icon with an initialised struct.
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) };
        Ok(())
    }

    fn set_menu(&mut self, menu: Menu, rtl: bool) -> Result<()> {
        self.menu = menu;
        self.rtl = rtl;
        Ok(())
    }
}

impl Notifier for NativePlatform {
    fn notify(&mut self, kind: NotifyKind, title: &str, body: &str) -> Result<()> {
        let mut nid = self.base_nid();
        nid.uFlags = NIF_INFO;
        copy_wide(&mut nid.szInfoTitle, title);
        copy_wide(&mut nid.szInfo, body);
        nid.dwInfoFlags = match kind {
            NotifyKind::Info => NIIF_INFO,
            NotifyKind::Warning => NIIF_WARNING,
            NotifyKind::Error => NIIF_ERROR,
        };
        // SAFETY: modifying our own icon with an initialised struct.
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) }.as_bool() {
            Ok(())
        } else {
            Err(PlatformError::Os(
                "Shell_NotifyIconW(NIF_INFO) failed".into(),
            ))
        }
    }
}
