//! Undo Close Window on Windows: follow top-level windows, remember the ones
//! that close, open them again.
//!
//! No PowerToys equivalent; the hook handling follows the Always on Top
//! module here (`always_on_top.rs`). Techniques:
//! - out-of-context WinEvent hooks (`SetWinEventHook` with
//!   `WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS`): show/hide/destroy,
//!   foreground, end of move/size and minimize, plus name changes scoped to
//!   the File Explorer processes (the title follows the folder);
//! - the command line of another process through
//!   `NtQueryInformationProcess(ProcessCommandLineInformation)` (Windows 8.1+,
//!   no WMI, no reading of foreign memory);
//! - the folder of an Explorer window through `IShellWindows` → the tab's
//!   `IShellView` → `IFolderView::GetFolder(IPersistFolder2)`, as a
//!   desktop-absolute parsing name (also works for This PC, Libraries…);
//! - packaged apps through `GetApplicationUserModelId` and
//!   `shell:AppsFolder\<AUMID>`;
//! - when Samtix itself runs as administrator, apps that were not elevated are
//!   started through the desktop's shell (`IShellDispatch2::ShellExecute`),
//!   so they come back without administrator rights (Raymond Chen, "How can
//!   I launch an unelevated process from my elevated process").
//!
//! Window positions use `GetWindowPlacement` / `SetWindowPlacement`
//! (restored rectangle + maximized flag), converted between workspace and
//! screen coordinates.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use ::windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessCommandLineInformation};
use ::windows::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, HANDLE, HWND, LPARAM, POINT, RECT, UNICODE_STRING, WPARAM,
};
use ::windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
    MonitorFromPoint,
};
use ::windows::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use ::windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use ::windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize, IDispatch, IServiceProvider,
};
use ::windows::Win32::System::Diagnostics::Debug::MessageBeep;
use ::windows::Win32::System::Threading::{
    CreateProcessW, GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_INFORMATION,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    STARTUPINFOW,
};
use ::windows::Win32::System::Variant::VARIANT;
use ::windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use ::windows::Win32::UI::Shell::{
    IFolderView, IPersistFolder2, IShellBrowser, IShellDispatch2, IShellFolderViewDual,
    IShellWindows, IWebBrowserApp, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    SHGetNameFromIDList, SID_STopLevelBrowser, SIGDN_DESKTOPABSOLUTEPARSING, SVGIO_BACKGROUND,
    SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellExecuteExW, ShellWindows,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, CreateWindowExW, DestroyWindow, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE,
    EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MOVESIZEEND, EnumWindows, GA_ROOT, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor,
    GetClassNameW, GetCursorPos, GetWindow, GetWindowLongPtrW, GetWindowPlacement, GetWindowTextW,
    GetWindowThreadProcessId, IDYES, IsIconic, IsWindow, IsWindowVisible, IsZoomed, MB_ICONWARNING,
    MB_OK, MB_RIGHT, MB_RTLREADING, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MessageBoxW,
    OBJID_WINDOW, PostMessageW, SW_SHOWMAXIMIZED, SW_SHOWNORMAL, SetForegroundWindow,
    SetWindowPlacement, TPM_LAYOUTRTL, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTALIGN,
    TPM_RIGHTBUTTON, TrackPopupMenu, WINDOWPLACEMENT, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_NULL, WPF_RESTORETOMAXIMIZED, WS_CAPTION, WS_CHILD,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_POPUP, WS_SYSMENU,
};
use ::windows::Win32::UI::WindowsAndMessaging::{DestroyMenu, WINDOW_EX_STYLE};
use ::windows::core::{BOOL, BSTR, HSTRING, Interface, PCWSTR, PWSTR, w};
use samtix_utilities_core::Rect;
use samtix_utilities_core::closed::{ClosedWindow, EXPLORER_CLASS, LaunchPlan, Placement};

use super::os_err;
use crate::closed_windows::push_bounded;
use crate::{Menu, MenuId, PlatformError, Result};

/// How long a reopened program has to show its window before Samtix stops
/// waiting to put it back in place.
const PLACE_TIMEOUT: Duration = Duration::from_secs(20);
/// Windows that existed before tracking started count as long-lived.
const SEEDED_LIFETIME_MS: u64 = 3_600_000;
/// Command lines longer than this are not kept.
const MAX_COMMAND_LINE: usize = 32 * 1024;

#[derive(Debug, Clone, Default)]
struct ProcFacts {
    exe: String,
    command_line: Option<String>,
    app_id: Option<String>,
    elevated: bool,
}

#[derive(Debug, Clone)]
struct Tracked {
    pid: u32,
    class_name: String,
    title: String,
    placement: Placement,
    folder: Option<String>,
    seen_at: Instant,
    seeded: bool,
}

struct Pending {
    pid: Option<u32>,
    exe: Option<String>,
    class_name: String,
    placement: Placement,
    deadline: Instant,
}

#[derive(Default)]
struct State {
    running: bool,
    com_initialized: bool,
    skip_own: bool,
    hooks: Vec<HWINEVENTHOOK>,
    /// NAMECHANGE hooks for processes that own Explorer folder windows.
    explorer_hooks: HashMap<u32, HWINEVENTHOOK>,
    windows: HashMap<isize, Tracked>,
    procs: HashMap<u32, ProcFacts>,
    closed: VecDeque<ClosedWindow>,
    pending: Vec<Pending>,
    /// Explorer windows whose folder must be read once COM is free again.
    folder_refresh: Vec<isize>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    /// A cross-process COM call is running; nested hook callbacks must not
    /// start another one.
    static IN_COM: Cell<bool> = const { Cell::new(false) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().map(|mut s| f(&mut s)))
}

fn key(h: HWND) -> isize {
    h.0 as isize
}

fn hwnd(k: isize) -> HWND {
    HWND(k as *mut _)
}

// ---------------------------------------------------------------------------
// Public API (see `crate::closed_windows`)
// ---------------------------------------------------------------------------

/// Install the hooks and take note of the windows already open.
pub fn start() -> Result<()> {
    start_with(true)
}

fn start_with(skip_own: bool) -> Result<()> {
    if is_running() {
        return Ok(());
    }
    // SAFETY: initialising COM on this (the event-loop) thread; balanced by
    // CoUninitialize in `stop` when this call did the initialisation.
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let com_initialized = hr.is_ok();
    let flags = WINEVENT_OUTOFCONTEXT | if skip_own { WINEVENT_SKIPOWNPROCESS } else { 0 };
    let ranges = [
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
        (EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZEEND),
    ];
    let mut hooks = Vec::new();
    for (min, max) in ranges {
        match hook(min, max, 0, flags) {
            Some(h) => hooks.push(h),
            None => {
                for h in hooks {
                    unhook(h);
                }
                if com_initialized {
                    // SAFETY: balances the successful CoInitializeEx above.
                    unsafe { CoUninitialize() };
                }
                return Err(PlatformError::Os("SetWinEventHook failed".into()));
            }
        }
    }
    with_state(|s| {
        s.running = true;
        s.com_initialized = com_initialized;
        s.skip_own = skip_own;
        s.hooks = hooks;
    });
    seed();
    tracing::debug!(
        windows = tracked_windows(),
        "closed-window tracking started"
    );
    Ok(())
}

/// Remove every hook and forget everything.
pub fn stop() {
    let taken = with_state(std::mem::take);
    let Some(s) = taken else { return };
    for h in s.hooks {
        unhook(h);
    }
    for (_, h) in s.explorer_hooks {
        unhook(h);
    }
    if s.com_initialized {
        // SAFETY: balances the CoInitializeEx done in `start`.
        unsafe { CoUninitialize() };
    }
}

pub fn is_running() -> bool {
    with_state(|s| s.running).unwrap_or(false)
}

/// Number of WinEvent hooks installed (0 while stopped).
pub fn active_hooks() -> usize {
    with_state(|s| s.hooks.len() + s.explorer_hooks.len()).unwrap_or(0)
}

/// Number of open windows being followed.
pub fn tracked_windows() -> usize {
    with_state(|s| s.windows.len()).unwrap_or(0)
}

/// Windows closed since the last call, oldest first.
pub fn take_closed() -> Vec<ClosedWindow> {
    with_state(|s| s.closed.drain(..).collect()).unwrap_or_default()
}

/// Work areas of the connected monitors (physical pixels), primary first.
pub fn monitors() -> Vec<Rect> {
    extern "system" fn each(m: HMONITOR, _dc: HDC, _r: *mut RECT, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the `&mut Vec` passed below, alive for the call.
        let out = unsafe { &mut *(lparam.0 as *mut Vec<(bool, Rect)>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `info` is a correctly sized MONITORINFO.
        if unsafe { GetMonitorInfoW(m, &mut info) }.as_bool() {
            out.push((info.dwFlags & 1 != 0, rect(info.rcWork)));
        }
        BOOL::from(true)
    }
    let mut found: Vec<(bool, Rect)> = Vec::new();
    // SAFETY: the callback only writes into `found`, which outlives the call.
    let _ = unsafe {
        EnumDisplayMonitors(
            None,
            None,
            Some(each),
            LPARAM(std::ptr::from_mut(&mut found) as isize),
        )
    };
    found.sort_by_key(|(primary, _)| !primary);
    found.into_iter().map(|(_, r)| r).collect()
}

/// Start what `plan` describes. When the new window shows, it is moved to
/// `placement` (matched by process, executable and `class_name`).
pub fn reopen(plan: &LaunchPlan, class_name: &str, placement: Option<Placement>) -> Result<()> {
    let elevated_runner = super::is_elevated();
    let (pid, exe) = match plan {
        LaunchPlan::OpenFolder { folder } => {
            let args = super::quote_arg(folder);
            if elevated_runner {
                shell_execute_unelevated("explorer.exe", &args)?;
            } else {
                shell_execute("open", "explorer.exe", &args, None)?;
            }
            (None, None)
        }
        LaunchPlan::Packaged { app_id } => {
            let args = format!("shell:AppsFolder\\{app_id}");
            if elevated_runner {
                shell_execute_unelevated("explorer.exe", &args)?;
            } else {
                shell_execute("open", "explorer.exe", &args, None)?;
            }
            (None, None)
        }
        LaunchPlan::Process {
            exe,
            args,
            elevated,
        } => {
            let dir = std::path::Path::new(exe)
                .parent()
                .map(|d| d.display().to_string());
            let pid = if *elevated {
                // Only after the user confirmed (the module asks); Windows
                // shows its UAC prompt unless Samtix is elevated already.
                shell_execute("runas", exe, args, dir.as_deref())?
            } else if elevated_runner {
                shell_execute_unelevated(exe, args)?;
                None
            } else {
                Some(create_process(exe, args, dir.as_deref())?)
            };
            (pid, Some(exe.to_lowercase()))
        }
    };
    if let Some(placement) = placement {
        with_state(|s| {
            s.pending.push(Pending {
                pid,
                exe,
                class_name: class_name.to_owned(),
                placement,
                deadline: Instant::now() + PLACE_TIMEOUT,
            });
        });
    }
    Ok(())
}

/// Show `menu` at the mouse pointer and return the chosen item.
pub fn popup_menu(menu: &Menu, rtl: bool) -> Option<MenuId> {
    let built = match super::event_loop::NativePlatform::build_menu(&menu.items) {
        Ok(m) => m,
        Err(e) => {
            tracing::error!("cannot build menu: {e}");
            return None;
        }
    };
    // SAFETY: a hidden tool window owned by this thread only serves as the
    // menu owner and is destroyed below together with the menu.
    // SetForegroundWindow + WM_NULL make the menu close on outside clicks.
    unsafe {
        let owner = CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0),
            w!("STATIC"),
            w!("Samtix"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        );
        let Ok(owner) = owner else {
            let _ = DestroyMenu(built);
            return None;
        };
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(owner);
        let mut flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        flags |= if rtl {
            TPM_LAYOUTRTL | TPM_RIGHTALIGN
        } else {
            TPM_LEFTALIGN
        };
        let cmd = TrackPopupMenu(built, flags, pt.x, pt.y, None, owner, None);
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(built);
        let _ = DestroyWindow(owner);
        (cmd.0 > 0).then_some(MenuId(cmd.0 as u32))
    }
}

/// Yes/No question in a message box; `true` for Yes.
pub fn confirm(title: &str, body: &str, rtl: bool) -> bool {
    let mut style = MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST;
    if rtl {
        style |= MB_RTLREADING | MB_RIGHT;
    }
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let r = unsafe { MessageBoxW(None, &HSTRING::from(body), &HSTRING::from(title), style) };
    r == IDYES
}

/// The default system sound ("nothing to reopen").
pub fn beep() {
    // SAFETY: plain call.
    let _ = unsafe { MessageBeep(MB_OK) };
}

// ---------------------------------------------------------------------------
// Hooks
// ---------------------------------------------------------------------------

fn hook(min: u32, max: u32, pid: u32, flags: u32) -> Option<HWINEVENTHOOK> {
    // SAFETY: out-of-context hook with a valid callback; it is delivered on
    // this thread's message loop and removed with UnhookWinEvent.
    let h = unsafe { SetWinEventHook(min, max, None, Some(win_event), pid, 0, flags) };
    if h.is_invalid() {
        tracing::error!("SetWinEventHook({min:#x}..{max:#x}, pid {pid}) failed");
        None
    } else {
        Some(h)
    }
}

fn unhook(h: HWINEVENTHOOK) {
    // SAFETY: `h` came from SetWinEventHook on this thread and is removed once.
    unsafe {
        let _ = UnhookWinEvent(h);
    }
}

extern "system" fn win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if h.is_invalid() || id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 {
        return;
    }
    match event {
        EVENT_OBJECT_DESTROY => on_destroy(h),
        EVENT_OBJECT_SHOW => on_show(h),
        EVENT_OBJECT_NAMECHANGE => {
            if is_explorer_window(h) {
                refresh(h, true);
            }
        }
        EVENT_OBJECT_HIDE
        | EVENT_SYSTEM_FOREGROUND
        | EVENT_SYSTEM_MOVESIZEEND
        | EVENT_SYSTEM_MINIMIZEEND => {
            let tracked = with_state(|s| s.windows.contains_key(&key(h))).unwrap_or(false);
            if tracked {
                refresh(h, event != EVENT_OBJECT_HIDE);
            } else if event == EVENT_SYSTEM_FOREGROUND {
                on_show(h);
            }
        }
        _ => {}
    }
    process_folder_refresh();
}

fn on_show(h: HWND) {
    if !is_app_window(h) {
        return;
    }
    let known = with_state(|s| s.windows.contains_key(&key(h))).unwrap_or(true);
    if known {
        refresh(h, true);
        return;
    }
    let tracked = inspect(h, false);
    let pid = tracked.pid;
    let explorer = tracked.class_name == EXPLORER_CLASS;
    let facts = with_state(|s| s.procs.get(&pid).cloned()).flatten();
    let facts = facts.unwrap_or_else(|| process_facts(pid));
    let class_name = tracked.class_name.clone();
    with_state(|s| {
        s.procs.entry(pid).or_insert_with(|| facts.clone());
        s.windows.insert(key(h), tracked);
        if explorer {
            s.sync_explorer_hooks();
        }
        s.place_if_pending(h, pid, &facts.exe, &class_name);
    });
}

fn on_destroy(h: HWND) {
    with_state(|s| {
        let Some(t) = s.windows.remove(&key(h)) else {
            return;
        };
        let facts = s.procs.get(&t.pid).cloned().unwrap_or_default();
        let lifetime_ms = if t.seeded {
            SEEDED_LIFETIME_MS
        } else {
            t.seen_at.elapsed().as_millis() as u64
        };
        push_bounded(
            &mut s.closed,
            ClosedWindow {
                id: 0,
                title: t.title,
                class_name: t.class_name.clone(),
                exe: facts.exe,
                command_line: facts.command_line,
                app_id: facts.app_id,
                folder: t.folder,
                placement: t.placement,
                elevated: facts.elevated,
                lifetime_ms,
            },
        );
        // Forget processes that have no window left.
        if !s.windows.values().any(|w| w.pid == t.pid) {
            s.procs.remove(&t.pid);
        }
        if t.class_name == EXPLORER_CLASS {
            s.sync_explorer_hooks();
        }
    });
}

/// Re-read title, placement and (for Explorer) folder of a tracked window.
fn refresh(h: HWND, alive_check: bool) {
    // SAFETY: IsWindow accepts any value.
    if alive_check && !unsafe { IsWindow(Some(h)) }.as_bool() {
        return;
    }
    let explorer = is_explorer_window(h);
    let title = window_text(h);
    let placement = placement_of(h);
    let folder = if explorer { folder_of(h) } else { None };
    with_state(|s| {
        if let Some(t) = s.windows.get_mut(&key(h)) {
            if !title.is_empty() {
                t.title = title;
            }
            if let Some(p) = placement {
                t.placement = p;
            }
            if folder.is_some() {
                t.folder = folder;
            }
        }
    });
}

/// Explorer windows that changed while a COM call was running.
fn process_folder_refresh() {
    if IN_COM.with(Cell::get) {
        return;
    }
    let todo = with_state(|s| std::mem::take(&mut s.folder_refresh)).unwrap_or_default();
    for k in todo {
        refresh(hwnd(k), true);
    }
}

/// Take note of the windows that are already open.
fn seed() {
    extern "system" fn collect(h: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the `&mut Vec<isize>` passed to EnumWindows
        // below, alive for the whole enumeration.
        let found = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
        found.push(key(h));
        BOOL::from(true)
    }
    let mut found: Vec<isize> = Vec::new();
    // SAFETY: the callback only touches `found`, which outlives the call.
    let _ = unsafe {
        EnumWindows(
            Some(collect),
            LPARAM(std::ptr::from_mut(&mut found) as isize),
        )
    };
    let skip_own = with_state(|s| s.skip_own).unwrap_or(true);
    // SAFETY: plain query.
    let own = unsafe { GetCurrentProcessId() };
    for k in found {
        let h = hwnd(k);
        if !is_app_window(h) {
            continue;
        }
        let t = inspect(h, true);
        if skip_own && t.pid == own {
            continue;
        }
        let pid = t.pid;
        let has = with_state(|s| s.procs.contains_key(&pid)).unwrap_or(true);
        let facts = (!has).then(|| process_facts(pid));
        with_state(|s| {
            if let Some(f) = facts {
                s.procs.insert(pid, f);
            }
            s.windows.insert(k, t);
        });
    }
    with_state(State::sync_explorer_hooks);
}

impl State {
    /// One NAMECHANGE hook per process that owns Explorer folder windows.
    fn sync_explorer_hooks(&mut self) {
        let mut pids: Vec<u32> = self
            .windows
            .values()
            .filter(|w| w.class_name == EXPLORER_CLASS)
            .map(|w| w.pid)
            .collect();
        pids.sort_unstable();
        pids.dedup();
        self.explorer_hooks.retain(|pid, h| {
            let keep = pids.contains(pid);
            if !keep {
                unhook(*h);
            }
            keep
        });
        let flags = WINEVENT_OUTOFCONTEXT
            | if self.skip_own {
                WINEVENT_SKIPOWNPROCESS
            } else {
                0
            };
        for pid in pids {
            if !self.explorer_hooks.contains_key(&pid)
                && let Some(h) = hook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, pid, flags)
            {
                self.explorer_hooks.insert(pid, h);
            }
        }
    }

    /// Move a reopened window back to where it was.
    fn place_if_pending(&mut self, h: HWND, pid: u32, exe: &str, class_name: &str) {
        let now = Instant::now();
        self.pending.retain(|p| p.deadline > now);
        let exe = exe.to_lowercase();
        let Some(i) = self.pending.iter().position(|p| {
            let same_process = p.pid == Some(pid) || p.exe.as_deref() == Some(exe.as_str());
            let explorer = p.class_name == EXPLORER_CLASS && class_name == EXPLORER_CLASS;
            let class_ok = p.class_name.is_empty() || p.class_name == class_name;
            (same_process && class_ok) || explorer
        }) else {
            return;
        };
        let p = self.pending.remove(i);
        set_placement(h, &p.placement);
    }
}

// ---------------------------------------------------------------------------
// Window facts
// ---------------------------------------------------------------------------

fn style(h: HWND) -> u32 {
    // SAFETY: reading the style of any window handle is harmless.
    unsafe { GetWindowLongPtrW(h, GWL_STYLE) as u32 }
}

fn ex_style(h: HWND) -> u32 {
    // SAFETY: as above.
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 }
}

/// A visible top-level window that shows up in Alt+Tab: not a child, not a
/// tool window, unowned (or explicitly an app window), with a system menu
/// or caption.
fn is_app_window(h: HWND) -> bool {
    // SAFETY: plain queries on a window handle.
    unsafe {
        if GetAncestor(h, GA_ROOT) != h || !IsWindowVisible(h).as_bool() {
            return false;
        }
    }
    let st = style(h);
    let ex = ex_style(h);
    if st & WS_CHILD.0 != 0 || ex & WS_EX_TOOLWINDOW.0 != 0 {
        return false;
    }
    // SAFETY: plain query; an error means "no owner".
    let owned = unsafe { GetWindow(h, GW_OWNER) }.is_ok_and(|o| !o.is_invalid());
    if owned && ex & WS_EX_APPWINDOW.0 == 0 {
        return false;
    }
    st & (WS_SYSMENU.0 | WS_CAPTION.0) != 0 || ex & WS_EX_APPWINDOW.0 != 0
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: the buffer outlives the call; the length is returned.
    let n = unsafe { GetClassNameW(h, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

fn is_explorer_window(h: HWND) -> bool {
    class_of(h) == EXPLORER_CLASS
}

fn window_text(h: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: the buffer outlives the call; the length is returned.
    let n = unsafe { GetWindowTextW(h, &mut buf) }.max(0) as usize;
    String::from_utf16_lossy(&buf[..n.min(buf.len())])
}

fn rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// Offset between workspace coordinates (`WINDOWPLACEMENT`) and screen
/// coordinates: the position of the primary monitor's work area.
fn workspace_offset() -> (i32, i32) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain queries with a correctly sized MONITORINFO.
    unsafe {
        let m = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if !GetMonitorInfoW(m, &mut info).as_bool() {
            return (0, 0);
        }
    }
    (
        info.rcWork.left - info.rcMonitor.left,
        info.rcWork.top - info.rcMonitor.top,
    )
}

fn placement_of(h: HWND) -> Option<Placement> {
    let mut wp = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: `wp` is a correctly sized WINDOWPLACEMENT.
    unsafe { GetWindowPlacement(h, &mut wp) }.ok()?;
    // SAFETY: plain queries.
    let maximized = unsafe {
        IsZoomed(h).as_bool()
            || (IsIconic(h).as_bool() && wp.flags.0 & WPF_RESTORETOMAXIMIZED.0 != 0)
    };
    let mut r = rect(wp.rcNormalPosition);
    // Tool windows use screen coordinates, everything else workspace ones.
    if ex_style(h) & WS_EX_TOOLWINDOW.0 == 0 {
        let (dx, dy) = workspace_offset();
        r.x += dx;
        r.y += dy;
    }
    (r.width > 0 && r.height > 0).then_some(Placement { rect: r, maximized })
}

fn set_placement(h: HWND, p: &Placement) {
    let target = samtix_utilities_core::closed::restore_rect(p.rect, &monitors());
    let (dx, dy) = if ex_style(h) & WS_EX_TOOLWINDOW.0 == 0 {
        workspace_offset()
    } else {
        (0, 0)
    };
    let wp = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        showCmd: if p.maximized {
            SW_SHOWMAXIMIZED.0 as u32
        } else {
            SW_SHOWNORMAL.0 as u32
        },
        rcNormalPosition: RECT {
            left: target.x - dx,
            top: target.y - dy,
            right: target.right() - dx,
            bottom: target.bottom() - dy,
        },
        ..Default::default()
    };
    // SAFETY: `wp` is a fully initialised WINDOWPLACEMENT for a window that
    // the user asked to reopen.
    if let Err(e) = unsafe { SetWindowPlacement(h, &wp) } {
        tracing::debug!("SetWindowPlacement failed: {}", e.message());
    }
}

fn inspect(h: HWND, seeded: bool) -> Tracked {
    let mut pid = 0u32;
    // SAFETY: plain query into a local.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    let class_name = class_of(h);
    let folder = if class_name == EXPLORER_CLASS {
        folder_of(h)
    } else {
        None
    };
    Tracked {
        pid,
        title: window_text(h),
        placement: placement_of(h).unwrap_or_default(),
        folder,
        class_name,
        seen_at: Instant::now(),
        seeded,
    }
}

// ---------------------------------------------------------------------------
// Process facts
// ---------------------------------------------------------------------------

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by us and is closed exactly once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn process_facts(pid: u32) -> ProcFacts {
    if pid == 0 {
        return ProcFacts::default();
    }
    // SAFETY: the handle is wrapped and closed on drop.
    let Ok(h) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else {
        // Protected or more privileged than Samtix.
        return ProcFacts {
            elevated: !super::is_elevated(),
            ..Default::default()
        };
    };
    let h = OwnedHandle(h);
    ProcFacts {
        exe: image_path(h.0).unwrap_or_default(),
        command_line: command_line(h.0),
        app_id: app_user_model_id(h.0),
        elevated: token_elevated(h.0),
    }
}

fn image_path(h: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: the buffer outlives the call and `len` holds its capacity.
    unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) }
        .ok()?;
    Some(String::from_utf16_lossy(
        &buf[..(len as usize).min(buf.len())],
    ))
}

/// The process command line (Windows 8.1+).
fn command_line(h: HANDLE) -> Option<String> {
    let mut needed = 0u32;
    // SAFETY: a size query with no buffer; it fails with
    // STATUS_INFO_LENGTH_MISMATCH and reports the size needed.
    let _ = unsafe {
        NtQueryInformationProcess(
            h,
            ProcessCommandLineInformation,
            std::ptr::null_mut(),
            0,
            &mut needed,
        )
    };
    let needed = needed as usize;
    if needed < size_of::<UNICODE_STRING>() || needed > MAX_COMMAND_LINE * 2 + 64 {
        return None;
    }
    // u64 elements keep the UNICODE_STRING header aligned.
    let mut buf = vec![0u64; needed.div_ceil(8)];
    let bytes = buf.len() * 8;
    let mut ret = 0u32;
    // SAFETY: `buf` is writable for `bytes` bytes; the call fills it with a
    // UNICODE_STRING followed by the characters it points to.
    let status = unsafe {
        NtQueryInformationProcess(
            h,
            ProcessCommandLineInformation,
            buf.as_mut_ptr().cast(),
            bytes as u32,
            &mut ret,
        )
    };
    if status.is_err() {
        return None;
    }
    let base = buf.as_ptr() as usize;
    // SAFETY: the buffer starts with an initialised, aligned UNICODE_STRING.
    let us = unsafe { &*(buf.as_ptr().cast::<UNICODE_STRING>()) };
    let start = us.Buffer.0 as usize;
    let len = usize::from(us.Length);
    // The characters must lie inside our buffer, after the header.
    if us.Buffer.is_null()
        || start < base + size_of::<UNICODE_STRING>()
        || start + len > base + bytes
        || len % 2 != 0
    {
        return None;
    }
    // SAFETY: bounds checked just above; the data is UTF-16 written by the
    // kernel into our own buffer.
    let chars = unsafe { std::slice::from_raw_parts(us.Buffer.0.cast_const(), len / 2) };
    let s = String::from_utf16_lossy(chars);
    (!s.trim().is_empty()).then_some(s)
}

fn app_user_model_id(h: HANDLE) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    // SAFETY: the buffer outlives the call and `len` holds its capacity in
    // characters (including the terminating NUL).
    let e = unsafe { GetApplicationUserModelId(h, &mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    if e != ERROR_SUCCESS {
        return None;
    }
    let n = (len as usize).saturating_sub(1).min(buf.len());
    Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.is_empty())
}

fn token_elevated(h: HANDLE) -> bool {
    let mut token = HANDLE::default();
    // SAFETY: `token` is closed below; the out buffer has the exact size.
    unsafe {
        if OpenProcessToken(h, TOKEN_QUERY, &mut token).is_err() {
            // Cannot read the token of a more privileged process.
            return !super::is_elevated();
        }
        let token = OwnedHandle(token);
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token.0,
            TokenElevation,
            Some(std::ptr::from_mut(&mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        ok && elevation.TokenIsElevated != 0
    }
}

// ---------------------------------------------------------------------------
// File Explorer folders (COM)
// ---------------------------------------------------------------------------

/// Run a cross-process COM query, unless one is already running further up
/// the stack (COM pumps messages while it waits, so hook callbacks nest).
fn com_call<T>(h: HWND, f: impl FnOnce() -> Option<T>) -> Option<T> {
    if IN_COM.with(Cell::get) {
        with_state(|s| {
            if !s.folder_refresh.contains(&key(h)) {
                s.folder_refresh.push(key(h));
            }
        });
        return None;
    }
    IN_COM.with(|c| c.set(true));
    let r = f();
    IN_COM.with(|c| c.set(false));
    r
}

/// Folder shown by the Explorer window `h` (its visible tab).
fn folder_of(h: HWND) -> Option<String> {
    com_call(h, || explorer_folder(h))
}

fn explorer_folder(target: HWND) -> Option<String> {
    // SAFETY: COM calls on interfaces obtained from the shell; every PIDL
    // returned is freed with CoTaskMemFree, every PWSTR as well.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        let count = windows.Count().ok()?;
        let mut fallback = None;
        for i in 0..count {
            let Ok(disp) = windows.Item(&VARIANT::from(i)) else {
                continue;
            };
            let Ok(browser) = disp.cast::<IWebBrowserApp>() else {
                continue;
            };
            if browser.HWND().ok().map(|v| v.0) != Some(key(target)) {
                continue;
            }
            let Some((path, visible)) = tab_folder(&browser) else {
                continue;
            };
            if visible {
                return Some(path);
            }
            fallback.get_or_insert(path);
        }
        fallback
    }
}

/// Folder of one Explorer tab and whether that tab is the one on screen.
///
/// # Safety
/// `browser` must be a live interface from `IShellWindows`.
unsafe fn tab_folder(browser: &IWebBrowserApp) -> Option<(String, bool)> {
    // SAFETY: as documented on the function; the PIDL and the name are freed
    // with CoTaskMemFree after use.
    unsafe {
        let sp: IServiceProvider = browser.cast().ok()?;
        let shell_browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser).ok()?;
        let view = shell_browser.QueryActiveShellView().ok()?;
        let visible = view
            .GetWindow()
            .ok()
            .is_some_and(|w| IsWindowVisible(w).as_bool());
        let folder_view: IFolderView = view.cast().ok()?;
        let folder: IPersistFolder2 = folder_view.GetFolder().ok()?;
        let pidl = folder.GetCurFolder().ok()?;
        let name = SHGetNameFromIDList(pidl, SIGDN_DESKTOPABSOLUTEPARSING);
        CoTaskMemFree(Some(pidl as *const _));
        let name = name.ok()?;
        let s = name.to_string();
        CoTaskMemFree(Some(name.0 as *const _));
        Some((s.ok()?, visible))
    }
}

// ---------------------------------------------------------------------------
// Launching
// ---------------------------------------------------------------------------

/// ShellExecuteEx; returns the new process id when Windows reports one.
fn shell_execute(verb: &str, file: &str, args: &str, dir: Option<&str>) -> Result<Option<u32>> {
    let verb = HSTRING::from(verb);
    let file = HSTRING::from(file);
    let args = HSTRING::from(args);
    let dir = dir.map(HSTRING::from);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        lpDirectory: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: every string is NUL-terminated and outlives the call; the
    // process handle we may get back is closed right away.
    unsafe {
        ShellExecuteExW(&mut info).map_err(os_err)?;
        if info.hProcess.is_invalid() {
            return Ok(None);
        }
        let h = OwnedHandle(info.hProcess);
        let pid = ::windows::Win32::System::Threading::GetProcessId(h.0);
        Ok((pid != 0).then_some(pid))
    }
}

fn create_process(exe: &str, args: &str, dir: Option<&str>) -> Result<u32> {
    let app = HSTRING::from(exe);
    let mut cmd = super::wide(format!("\"{exe}\" {args}").trim_end());
    let dir = dir.map(HSTRING::from);
    let si = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    // SAFETY: `cmd` is a writable NUL-terminated buffer as CreateProcessW
    // requires; the strings outlive the call; both returned handles are
    // closed below.
    unsafe {
        CreateProcessW(
            &app,
            Some(PWSTR(cmd.as_mut_ptr())),
            None,
            None,
            false,
            Default::default(),
            None,
            dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
            &si,
            &mut pi,
        )
        .map_err(os_err)?;
        let _ = CloseHandle(pi.hThread);
        let _ = CloseHandle(pi.hProcess);
    }
    Ok(pi.dwProcessId)
}

/// Start `file` through the desktop's shell, i.e. with the rights of the
/// signed-in user even when Samtix runs as administrator.
fn shell_execute_unelevated(file: &str, args: &str) -> Result<()> {
    // SAFETY: COM calls on interfaces obtained from the shell; the VARIANTs
    // and BSTRs own their data and outlive the calls.
    unsafe {
        let windows: IShellWindows =
            CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).map_err(os_err)?;
        let desktop = VARIANT::from(0i32); // CSIDL_DESKTOP
        let empty = VARIANT::default();
        let mut found = 0i32;
        let disp = windows
            .FindWindowSW(&desktop, &empty, SWC_DESKTOP, &mut found, SWFO_NEEDDISPATCH)
            .map_err(os_err)?;
        let sp: IServiceProvider = disp.cast().map_err(os_err)?;
        let browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser).map_err(os_err)?;
        let view = browser.QueryActiveShellView().map_err(os_err)?;
        let background: IDispatch = view.GetItemObject(SVGIO_BACKGROUND).map_err(os_err)?;
        let folder_view: IShellFolderViewDual = background.cast().map_err(os_err)?;
        let shell: IShellDispatch2 = folder_view
            .Application()
            .map_err(os_err)?
            .cast()
            .map_err(os_err)?;
        shell
            .ShellExecute(
                &BSTR::from(file),
                &VARIANT::from(args),
                &VARIANT::from(""),
                &VARIANT::from("open"),
                &VARIANT::from(SW_SHOWNORMAL.0),
            )
            .map_err(os_err)
    }
}

#[cfg(test)]
mod tests {
    //! The tracking tests install global hooks and show windows of this test
    //! process only; nothing else on the desktop is touched.
    use super::*;
    use ::windows::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
    };
    use ::windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
        TranslateMessage, WM_CLOSE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    fn pump(ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        let mut msg = MSG::default();
        while Instant::now() < end {
            // SAFETY: standard message pump on this thread.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn per_monitor_dpi() {
        // SAFETY: plain per-thread setting, same awareness as the runner.
        unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    }

    fn test_window(title: &str) -> HWND {
        // SAFETY: a plain visible top-level window of the system "STATIC"
        // class, owned by this test thread and destroyed by the test.
        unsafe {
            CreateWindowExW(
                WS_EX_APPWINDOW,
                w!("STATIC"),
                &HSTRING::from(title),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                220,
                180,
                520,
                340,
                None,
                None,
                None,
                None,
            )
            .expect("create test window")
        }
    }

    #[test]
    fn monitors_and_helpers() {
        let m = monitors();
        assert!(!m.is_empty(), "at least one monitor");
        assert!(m[0].width > 0 && m[0].height > 0);
        let _ = workspace_offset();
        // Our own process: path and command line are readable.
        // SAFETY: plain query.
        let facts = process_facts(unsafe { GetCurrentProcessId() });
        assert!(facts.exe.to_lowercase().ends_with(".exe"), "{facts:?}");
        let cmd = facts.command_line.expect("own command line");
        let exe_name = samtix_utilities_core::exe_file_name(&facts.exe);
        assert!(cmd.to_lowercase().contains(&exe_name), "{cmd}");
        assert!(facts.app_id.is_none(), "a test binary is not packaged");
        assert_eq!(facts.elevated, super::super::is_elevated());
    }

    /// Track a window of this process, move it, close it, and find it in the
    /// closed queue with its last position and our command line.
    /// `cargo test -p samtix-platform -- --ignored closed_window_tracking --nocapture`
    #[test]
    #[ignore = "installs global WinEvent hooks and shows a window"]
    fn closed_window_tracking() {
        per_monitor_dpi();
        assert_eq!(active_hooks(), 0, "nothing before start");
        start_with(false).expect("start");
        assert!(is_running());
        assert_eq!(active_hooks(), 4);
        let h = test_window("samtix closed-window test");
        pump(300);
        assert!(
            with_state(|s| s.windows.contains_key(&key(h))).unwrap_or(false),
            "new window is tracked"
        );
        // SAFETY: moving our own test window; MOVESIZEEND is not sent for a
        // programmatic move, so refresh as the foreground hook would.
        unsafe {
            SetWindowPos(h, None, 260, 210, 600, 380, SWP_NOACTIVATE | SWP_NOZORDER).expect("move");
        }
        refresh(h, true);
        let expected = placement_of(h).expect("placement");
        // SAFETY: destroying our own test window.
        unsafe { DestroyWindow(h).expect("destroy") };
        pump(300);
        let closed = take_closed();
        let w = closed
            .iter()
            .find(|c| c.title == "samtix closed-window test")
            .expect("closed window reported");
        eprintln!("{w:?}");
        assert_eq!(w.placement, expected);
        assert_eq!(w.class_name.to_lowercase(), "static");
        assert!(w.exe.to_lowercase().ends_with(".exe"));
        assert!(w.command_line.is_some());
        assert!(w.lifetime_ms >= 300);
        stop();
        assert_eq!(active_hooks(), 0, "stop removes every hook");
        assert!(!is_running());
    }

    /// Helper started by `reopen_restores_position`: shows a window of its own
    /// process for a few seconds. Does nothing unless the parent test set
    /// `SAMTIX_UNDO_CLOSE_HELPER`.
    #[test]
    #[ignore = "helper process for reopen_restores_position"]
    fn undo_close_helper_window() {
        if std::env::var_os("SAMTIX_UNDO_CLOSE_HELPER").is_none() {
            return;
        }
        per_monitor_dpi();
        let h = test_window("samtix reopen helper");
        pump(6000);
        // SAFETY: destroying the helper's own window.
        unsafe {
            let _ = DestroyWindow(h);
        }
    }

    /// Reopen a "closed" program (this test binary in helper mode) and check
    /// that its new window lands where the old one was.
    /// `cargo test -p samtix-platform -- --ignored reopen_restores_position --nocapture`
    #[test]
    #[ignore = "starts a helper process that shows a window"]
    fn reopen_restores_position() {
        per_monitor_dpi();
        start_with(false).expect("start");
        let exe = std::env::current_exe().expect("exe").display().to_string();
        // SAFETY: setting an env var before any helper thread reads it; the
        // child inherits it.
        unsafe { std::env::set_var("SAMTIX_UNDO_CLOSE_HELPER", "1") };
        let m = monitors();
        let want = Rect::new(m[0].x + 140, m[0].y + 120, 640, 400);
        let plan = LaunchPlan::Process {
            exe: exe.clone(),
            args: "--ignored --exact windows::closed_windows::tests::undo_close_helper_window"
                .into(),
            elevated: false,
        };
        reopen(
            &plan,
            "Static",
            Some(Placement {
                rect: want,
                maximized: false,
            }),
        )
        .expect("reopen");
        assert_eq!(with_state(|s| s.pending.len()), Some(1));
        let mut found = None;
        for _ in 0..200 {
            pump(50);
            found = with_state(|s| {
                s.windows
                    .iter()
                    .find(|(_, t)| t.title == "samtix reopen helper")
                    .map(|(k, _)| *k)
            })
            .flatten();
            if found.is_some() && with_state(|s| s.pending.is_empty()) == Some(true) {
                break;
            }
        }
        let k = found.expect("helper window appeared");
        pump(200);
        let got = placement_of(hwnd(k)).expect("placement").rect;
        eprintln!("want {want:?} got {got:?}");
        stop();
        assert_eq!(got, want, "window placed where the closed one was");
    }

    /// Open a File Explorer window on a temporary folder of our own, read its
    /// folder through IShellWindows, close that window and find the folder
    /// in the closed queue. Only the window this test opened is closed.
    /// `cargo test -p samtix-platform -- --ignored explorer_folder_roundtrip --nocapture`
    #[test]
    #[ignore = "opens and closes a File Explorer window on a temp folder"]
    fn explorer_folder_roundtrip() {
        per_monitor_dpi();
        let dir = std::env::temp_dir().join(format!("samtix-undo-close-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        start_with(false).expect("start");
        // Windows that existed before: never close these (Explorer may open
        // the folder as a tab of a window the user already has).
        let before: std::collections::HashSet<isize> =
            with_state(|s| s.windows.keys().copied().collect()).unwrap_or_default();
        let folder = dir.display().to_string();
        reopen(
            &LaunchPlan::OpenFolder {
                folder: folder.clone(),
            },
            EXPLORER_CLASS,
            None,
        )
        .expect("open folder");
        let mut found = None;
        for _ in 0..200 {
            pump(50);
            found = with_state(|s| {
                s.windows
                    .iter()
                    .find(|(k, t)| {
                        !before.contains(k)
                            && t.folder
                                .as_deref()
                                .is_some_and(|f| f.eq_ignore_ascii_case(&folder))
                    })
                    .map(|(k, _)| *k)
            })
            .flatten();
            if found.is_some() {
                break;
            }
            // The folder is known only after Explorer navigated.
            let explorer: Vec<isize> = with_state(|s| {
                s.windows
                    .iter()
                    .filter(|(k, t)| t.class_name == EXPLORER_CLASS && !before.contains(k))
                    .map(|(k, _)| *k)
                    .collect()
            })
            .unwrap_or_default();
            for k in explorer {
                refresh(hwnd(k), true);
            }
        }
        let k = found.expect("our Explorer window is tracked with its folder");
        // SAFETY: closing the Explorer window this test opened.
        unsafe {
            let _ = PostMessageW(Some(hwnd(k)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        let mut closed = Vec::new();
        for _ in 0..100 {
            pump(50);
            closed.extend(take_closed());
            if closed
                .iter()
                .any(|c| c.folder.as_deref() == Some(folder.as_str()))
            {
                break;
            }
        }
        stop();
        let _ = std::fs::remove_dir_all(&dir);
        let w = closed
            .iter()
            .find(|c| c.folder.as_deref() == Some(folder.as_str()))
            .expect("closed Explorer window reported with its folder");
        assert_eq!(w.class_name, EXPLORER_CLASS);
        assert!(w.is_explorer_folder());
    }
}
