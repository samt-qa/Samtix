//! Always on Top: pin windows, draw their frame, keep it on the window.
//!
//! Behaviour derived from PowerToys `src/modules/alwaysontop/AlwaysOnTop/`:
//! - `AlwaysOnTop.cpp`  — `SetWindowPos(HWND_TOPMOST)` / `HWND_NOTOPMOST`, a
//!   window property marking windows we pinned (so a restart can take them
//!   back), re-asserting topmost after minimize/focus changes, unpinning only
//!   our own windows, the WinEvent subscriptions;
//! - `WindowBorder.cpp` — frame rect from `DWMWA_EXTENDED_FRAME_BOUNDS`
//!   inflated by the thickness, the frame window kept *behind* the tracked
//!   window, excluded from Aero Peek;
//! - `WindowCornersUtil.cpp` — corner radius from
//!   `DWMWA_WINDOW_CORNER_PREFERENCE`;
//! - `Sound.h` — `Speech On.wav` / `Speech Sleep.wav`;
//! - `src/common/utils/game_mode.h` — `SHQueryUserNotificationState`.
//!
//! Differences from PowerToys:
//! - Thin frames on Windows 11 recolour the window's own DWM border
//!   (`DWMWA_BORDER_COLOR`) instead of creating a window. The original colour
//!   is restored on unpin.
//! - Thicker frames (and Windows 10, where `DWMWA_BORDER_COLOR` does not
//!   exist) use one click-through layered window shaped with a window region
//!   (a ring) and painted with GDI, instead of a Direct2D surface. It has no
//!   anti-aliasing on rounded corners but costs almost no memory.
//! - WinEvent hooks exist only while at least one window is pinned, and the
//!   noisy ones (location changes) are scoped to the pinned windows' processes.
//!
//! Everything here runs on the event-loop thread; the state is thread-local
//! and the hook callbacks arrive through that thread's message loop.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};

use ::windows::Win32::Foundation::{
    COLORREF, CloseHandle, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use ::windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_CLOAKED, DWMWA_COLOR_DEFAULT,
    DWMWA_EXCLUDED_FROM_PEEK, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DEFAULT, DWMWCP_ROUND, DWMWCP_ROUNDSMALL, DwmGetColorizationColor,
    DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use ::windows::Win32::Graphics::Gdi::{
    BeginPaint, CombineRgn, CreateRectRgn, CreateRoundRectRgn, CreateSolidBrush, DeleteObject,
    EndPaint, FillRect, HDC, HGDIOBJ, InvalidateRect, PAINTSTRUCT, RGN_DIFF, SetWindowRgn,
};
use ::windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use ::windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use ::windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use ::windows::Win32::UI::HiDpi::GetDpiForWindow;
use ::windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, CreateWindowExW, DefWindowProcW, DestroyWindow, EVENT_OBJECT_DESTROY,
    EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, EnumWindows,
    GWL_EXSTYLE, GWLP_USERDATA, GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetPropW,
    GetShellWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HTTRANSPARENT,
    HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, IsZoomed, LWA_ALPHA,
    OBJID_WINDOW, RegisterClassW, RemovePropW, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetPropW, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WINEVENT_OUTOFCONTEXT, WM_ERASEBKGND, WM_NCHITTEST, WM_PAINT, WNDCLASSW,
    WS_DISABLED, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use ::windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

use super::os_err;
use crate::pin::{FrameKind, FrameStyle, PinSound, WindowInfo};
use crate::{PlatformError, Rect, Result, WindowId};

/// Marks windows pinned by Samtix (survives a runner restart).
const PIN_PROP: PCWSTR = w!("Samtix_AlwaysOnTop_Pinned");
const FRAME_CLASS: PCWSTR = w!("SamtixPinFrame");
/// Up to this thickness (logical px) a Windows 11 DWM border is used; it is a
/// thin native line, so thicker frames need the overlay window.
const DWM_MAX_THICKNESS: u32 = 2;

/// Event ranges hooked per pinned process (cheap: only that process's
/// events reach us).
const PROCESS_EVENT_RANGES: [(u32, u32); 2] = [
    (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MINIMIZEEND),
    (EVENT_OBJECT_DESTROY, EVENT_OBJECT_LOCATIONCHANGE),
];

fn hwnd(w: WindowId) -> HWND {
    HWND(w.0 as isize as *mut _)
}

fn key(h: HWND) -> isize {
    h.0 as isize
}

fn colorref(rgb: u32) -> COLORREF {
    let (r, g, b) = samtix_core::brand::rgb_parts(rgb);
    COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

struct Overlay {
    hwnd: HWND,
    /// Size and radius the window region was built for.
    shape: (i32, i32, i32, i32),
}

enum Frame {
    None,
    /// Original border colour (`None`: restore the system default).
    Dwm(Option<u32>),
    Overlay(Overlay),
}

struct Pinned {
    pid: u32,
    frame: Frame,
}

#[derive(Default)]
struct State {
    windows: HashMap<isize, Pinned>,
    style: Option<FrameStyle>,
    global_hooks: Vec<HWINEVENTHOOK>,
    process_hooks: HashMap<u32, Vec<HWINEVENTHOOK>>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Run `f` on the state. `None` if it is already borrowed, which only happens
/// when a hook callback re-enters while a pin operation is in progress.
fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok().map(|mut s| f(&mut s)))
}

impl State {
    fn hook_count(&self) -> usize {
        self.global_hooks.len() + self.process_hooks.values().map(Vec::len).sum::<usize>()
    }

    /// Hooks exist only while something is pinned: one global hook for
    /// foreground changes plus per-process hooks for the pinned windows.
    fn sync_hooks(&mut self) {
        let pids: BTreeSet<u32> = self.windows.values().map(|p| p.pid).collect();
        if pids.is_empty() {
            for h in self.global_hooks.drain(..) {
                unhook(h);
            }
        } else if self.global_hooks.is_empty() {
            self.global_hooks
                .extend(hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0));
        }
        self.process_hooks.retain(|pid, hooks| {
            let keep = pids.contains(pid);
            if !keep {
                for h in hooks.drain(..) {
                    unhook(h);
                }
            }
            keep
        });
        for pid in pids {
            self.process_hooks.entry(pid).or_insert_with(|| {
                PROCESS_EVENT_RANGES
                    .iter()
                    .filter_map(|&(min, max)| hook(min, max, pid))
                    .collect()
            });
        }
    }

    fn track(&mut self, h: HWND) {
        let mut pid = 0u32;
        // SAFETY: `h` is a window handle; a stale one yields pid 0.
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        let frame = match self.style {
            Some(style) => create_frame(h, &style),
            None => Frame::None,
        };
        if let Some(old) = self.windows.insert(key(h), Pinned { pid, frame }) {
            remove_frame(h, old.frame);
        }
        self.sync_hooks();
    }

    /// Stop tracking `h`; restores its frame. Does not touch topmost.
    fn forget(&mut self, h: HWND) -> bool {
        let Some(p) = self.windows.remove(&key(h)) else {
            return false;
        };
        remove_frame(h, p.frame);
        // SAFETY: removing our own property; harmless if the window is gone.
        unsafe {
            let _ = RemovePropW(h, PIN_PROP);
        }
        self.sync_hooks();
        true
    }

    fn on_event(&mut self, event: u32, h: HWND) {
        if event == EVENT_SYSTEM_FOREGROUND {
            self.refresh_all();
            return;
        }
        let Some(p) = self.windows.get_mut(&key(h)) else {
            return;
        };
        match event {
            EVENT_OBJECT_DESTROY => {
                self.forget(h);
            }
            EVENT_SYSTEM_MINIMIZESTART | EVENT_OBJECT_HIDE => {
                if let Frame::Overlay(o) = &p.frame {
                    hide(o.hwnd);
                }
            }
            EVENT_SYSTEM_MINIMIZEEND => {
                // Some windows lose topmost while minimized (PowerToys #17332).
                set_topmost(h, true).ok();
                if let Frame::Overlay(o) = &mut p.frame {
                    place_overlay(h, o, self.style.as_ref());
                }
            }
            EVENT_OBJECT_SHOW | EVENT_OBJECT_LOCATIONCHANGE | EVENT_SYSTEM_MOVESIZEEND => {
                if let Frame::Overlay(o) = &mut p.frame {
                    place_overlay(h, o, self.style.as_ref());
                }
            }
            _ => {}
        }
    }

    /// After a foreground change: drop windows that are gone, put back
    /// topmost if an app reset it (PowerToys #19168) and re-stack the frames.
    fn refresh_all(&mut self) {
        let gone: Vec<isize> = self
            .windows
            .keys()
            .copied()
            .filter(|&k| {
                // SAFETY: IsWindow accepts any value.
                !unsafe { IsWindow(Some(HWND(k as *mut _))) }.as_bool()
            })
            .collect();
        for k in gone {
            self.forget(HWND(k as *mut _));
        }
        let style = self.style;
        for (&k, p) in &mut self.windows {
            let h = HWND(k as *mut _);
            if !topmost(h) {
                set_topmost(h, true).ok();
            }
            if let Frame::Overlay(o) = &mut p.frame {
                place_overlay(h, o, style.as_ref());
            }
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        let keys: Vec<isize> = self.windows.keys().copied().collect();
        for k in keys {
            let h = HWND(k as *mut _);
            self.forget(h);
            set_topmost(h, false).ok();
        }
        for h in self.global_hooks.drain(..) {
            unhook(h);
        }
        for (_, hooks) in self.process_hooks.drain() {
            for h in hooks {
                unhook(h);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// WinEvent hooks
// ---------------------------------------------------------------------------

fn hook(min: u32, max: u32, pid: u32) -> Option<HWINEVENTHOOK> {
    // SAFETY: out-of-context hook with a valid callback; it is delivered on
    // this thread's message loop and removed with UnhookWinEvent.
    let h = unsafe {
        SetWinEventHook(
            min,
            max,
            None,
            Some(win_event),
            pid,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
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
    if h.is_invalid() {
        return;
    }
    if event != EVENT_SYSTEM_FOREGROUND
        && (id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32)
    {
        return;
    }
    with_state(|s| s.on_event(event, h));
}

// ---------------------------------------------------------------------------
// Window helpers
// ---------------------------------------------------------------------------

fn topmost(h: HWND) -> bool {
    // SAFETY: reading the extended style of any window handle is harmless.
    let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) };
    ex as u32 & WS_EX_TOPMOST.0 != 0
}

fn set_topmost(h: HWND, on: bool) -> Result<()> {
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    // SAFETY: z-order change only (no move/size/activation).
    unsafe {
        SetWindowPos(
            h,
            Some(after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    }
    .map_err(os_err)
}

fn cloaked(h: HWND) -> bool {
    let mut v = 0u32;
    // SAFETY: the out buffer has the size the attribute requires.
    unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            std::ptr::from_mut(&mut v).cast(),
            size_of::<u32>() as u32,
        )
    }
    .is_ok()
        && v != 0
}

/// Visible bounds without the invisible resize borders.
fn frame_bounds(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    // SAFETY: the out buffer is a RECT as the attribute requires.
    let ok = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            std::ptr::from_mut(&mut r).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .is_ok();
    // SAFETY: plain query into a local RECT.
    (ok || unsafe { GetWindowRect(h, &mut r) }.is_ok()).then_some(r)
}

/// Corner radius of the window in physical pixels (0 on Windows 10).
fn corner_radius(h: HWND, dpi: u32) -> i32 {
    // SAFETY: plain query.
    if unsafe { IsZoomed(h) }.as_bool() {
        return 0;
    }
    let mut pref = DWM_WINDOW_CORNER_PREFERENCE(-1);
    // SAFETY: the out buffer has the size of the attribute.
    let ok = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_mut(&mut pref).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        )
    }
    .is_ok();
    let logical = match pref {
        _ if !ok => 0,
        DWMWCP_DEFAULT | DWMWCP_ROUND => 8,
        DWMWCP_ROUNDSMALL => 4,
        _ => 0,
    };
    scale(logical, dpi)
}

fn scale(v: i32, dpi: u32) -> i32 {
    (v * dpi as i32 + 48) / 96
}

fn dpi_of(h: HWND) -> u32 {
    // SAFETY: plain query; returns 0 for an invalid window.
    match unsafe { GetDpiForWindow(h) } {
        0 => 96,
        d => d,
    }
}

// ---------------------------------------------------------------------------
// Frames
// ---------------------------------------------------------------------------

fn create_frame(h: HWND, style: &FrameStyle) -> Frame {
    if style.thickness <= DWM_MAX_THICKNESS
        && let Some(f) = dwm_frame(h, style.color)
    {
        return f;
    }
    match create_overlay(h, style) {
        Ok(o) => Frame::Overlay(o),
        Err(e) => {
            tracing::warn!("cannot create the frame window: {e}");
            Frame::None
        }
    }
}

fn dwm_frame(h: HWND, color: u32) -> Option<Frame> {
    let mut original = 0u32;
    // SAFETY: u32 out buffer as the attribute requires. Reading may fail on
    // older builds; we then restore the system default instead.
    let had = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_BORDER_COLOR,
            std::ptr::from_mut(&mut original).cast(),
            size_of::<u32>() as u32,
        )
    }
    .is_ok();
    let c = colorref(color);
    // SAFETY: COLORREF-sized input buffer. Fails on Windows 10 (no such
    // attribute), which selects the overlay instead.
    let set = unsafe {
        DwmSetWindowAttribute(
            h,
            DWMWA_BORDER_COLOR,
            std::ptr::from_ref(&c).cast(),
            size_of::<COLORREF>() as u32,
        )
    };
    match set {
        Ok(()) => Some(Frame::Dwm(had.then_some(original))),
        Err(e) => {
            tracing::debug!(
                "DWMWA_BORDER_COLOR unavailable ({}), using overlay",
                e.message()
            );
            None
        }
    }
}

fn remove_frame(h: HWND, frame: Frame) {
    match frame {
        Frame::None => {}
        Frame::Dwm(original) => {
            let v = original.unwrap_or(DWMWA_COLOR_DEFAULT);
            // SAFETY: u32-sized input buffer; fails harmlessly if `h` is gone.
            unsafe {
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_BORDER_COLOR,
                    std::ptr::from_ref(&v).cast(),
                    size_of::<u32>() as u32,
                );
            }
        }
        Frame::Overlay(o) => {
            // SAFETY: our own frame window, destroyed once.
            unsafe {
                let _ = DestroyWindow(o.hwnd);
            }
        }
    }
}

static FRAME_CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

extern "system" fn frame_wndproc(h: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: standard paint cycle on our own window; the brush is
            // created and deleted here. The colour lives in GWLP_USERDATA.
            unsafe {
                let dc: HDC = BeginPaint(h, &mut ps);
                let color = GetWindowLongPtrW(h, GWLP_USERDATA) as u32;
                let brush = CreateSolidBrush(COLORREF(color));
                FillRect(dc, &ps.rcPaint, brush);
                let _ = DeleteObject(HGDIOBJ(brush.0));
                let _ = EndPaint(h, &ps);
            }
            LRESULT(0)
        }
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(h, msg, wparam, lparam) },
    }
}

fn create_overlay(target: HWND, style: &FrameStyle) -> Result<Overlay> {
    // SAFETY: class registration with a 'static name and a valid wndproc;
    // the window is ours and destroyed in `remove_frame`.
    let h = unsafe {
        let hinstance = GetModuleHandleW(None).map_err(os_err)?;
        if !FRAME_CLASS_REGISTERED.swap(true, Ordering::Relaxed) {
            let class = WNDCLASSW {
                lpfnWndProc: Some(frame_wndproc),
                hInstance: hinstance.into(),
                lpszClassName: FRAME_CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
        }
        let h = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            FRAME_CLASS,
            PCWSTR::null(),
            WS_POPUP | WS_DISABLED,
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
        let peek = BOOL::from(true);
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_EXCLUDED_FROM_PEEK,
            std::ptr::from_ref(&peek).cast(),
            size_of::<BOOL>() as u32,
        );
        h
    };
    let mut o = Overlay {
        hwnd: h,
        shape: (0, 0, 0, 0),
    };
    apply_overlay_style(&o, style);
    place_overlay(target, &mut o, Some(style));
    Ok(o)
}

fn apply_overlay_style(o: &Overlay, style: &FrameStyle) {
    let alpha = (u32::from(style.opacity.min(100)) * 255 / 100) as u8;
    // SAFETY: our own window; colour stored for WM_PAINT, then repainted.
    unsafe {
        SetWindowLongPtrW(o.hwnd, GWLP_USERDATA, colorref(style.color).0 as isize);
        let _ = SetLayeredWindowAttributes(o.hwnd, COLORREF(0), alpha, LWA_ALPHA);
        let _ = InvalidateRect(Some(o.hwnd), None, true);
    }
}

fn hide(h: HWND) {
    // SAFETY: hiding our own frame window.
    unsafe {
        let _ = ShowWindow(h, SW_HIDE);
    }
}

/// Move the frame around `target` and stack it right behind it. Hidden while
/// the target is minimized, hidden or cloaked (another virtual desktop).
fn place_overlay(target: HWND, o: &mut Overlay, style: Option<&FrameStyle>) {
    let Some(style) = style else { return };
    // SAFETY: plain queries on the target window.
    let shown = unsafe { IsWindowVisible(target).as_bool() && !IsIconic(target).as_bool() };
    let Some(b) = frame_bounds(target).filter(|_| shown && !cloaked(target)) else {
        hide(o.hwnd);
        return;
    };
    let dpi = dpi_of(target);
    let t = scale(style.thickness.clamp(1, 64) as i32, dpi).max(1);
    let inner_r = if style.rounded {
        corner_radius(target, dpi)
    } else {
        0
    };
    let (x, y) = (b.left - t, b.top - t);
    let (cx, cy) = (b.right - b.left + 2 * t, b.bottom - b.top + 2 * t);
    if cx <= 2 * t || cy <= 2 * t {
        hide(o.hwnd);
        return;
    }
    let shape = (cx, cy, t, inner_r);
    if o.shape != shape {
        set_ring_region(o.hwnd, cx, cy, t, inner_r);
        o.shape = shape;
    }
    // SAFETY: positions our own window just below the target in z-order.
    unsafe {
        let _ = SetWindowPos(
            o.hwnd,
            Some(target),
            x,
            y,
            cx,
            cy,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

/// Shape the window as a ring `t` pixels wide.
fn set_ring_region(h: HWND, cx: i32, cy: i32, t: i32, inner_r: i32) {
    // SAFETY: regions are created here; `inner` is deleted, `outer` is handed
    // to the system by SetWindowRgn (which then owns it) or deleted on failure.
    unsafe {
        let (outer, inner) = if inner_r > 0 {
            let outer_r = inner_r + t;
            (
                CreateRoundRectRgn(0, 0, cx + 1, cy + 1, 2 * outer_r, 2 * outer_r),
                CreateRoundRectRgn(t, t, cx - t + 1, cy - t + 1, 2 * inner_r, 2 * inner_r),
            )
        } else {
            (
                CreateRectRgn(0, 0, cx, cy),
                CreateRectRgn(t, t, cx - t, cy - t),
            )
        };
        CombineRgn(Some(outer), Some(outer), Some(inner), RGN_DIFF);
        let _ = DeleteObject(HGDIOBJ(inner.0));
        if SetWindowRgn(h, Some(outer), true) == 0 {
            let _ = DeleteObject(HGDIOBJ(outer.0));
        }
    }
}

// ---------------------------------------------------------------------------
// Public API (see `crate::pin`)
// ---------------------------------------------------------------------------

pub fn foreground_window() -> Option<WindowId> {
    // SAFETY: plain query.
    let h = unsafe { GetForegroundWindow() };
    (!h.is_invalid()).then(|| WindowId(key(h) as u64))
}

pub fn window_info(w: WindowId) -> Result<WindowInfo> {
    let h = hwnd(w);
    // SAFETY: IsWindow accepts any value.
    if !unsafe { IsWindow(Some(h)) }.as_bool() {
        return Err(PlatformError::Os("not a window".into()));
    }
    let mut class = [0u16; 256];
    // SAFETY: the buffer outlives the call; the length is returned.
    let n = unsafe { GetClassNameW(h, &mut class) }.max(0) as usize;
    let class_name = String::from_utf16_lossy(&class[..n.min(class.len())]);
    // SAFETY: plain queries.
    let shell = unsafe { h == GetShellWindow() || h == GetDesktopWindow() };
    Ok(WindowInfo {
        process_path: process_path(h).unwrap_or_default(),
        class_name,
        shell,
    })
}

fn process_path(h: HWND) -> Option<String> {
    let mut pid = 0u32;
    // SAFETY: plain query into a local.
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    // SAFETY: the handle is closed below; the buffer outlives the call and
    // `len` holds its capacity in characters.
    unsafe {
        let process: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        r.ok()?;
        Some(String::from_utf16_lossy(
            &buf[..(len as usize).min(buf.len())],
        ))
    }
}

pub fn is_topmost(w: WindowId) -> Result<bool> {
    let h = hwnd(w);
    // SAFETY: IsWindow accepts any value.
    if !unsafe { IsWindow(Some(h)) }.as_bool() {
        return Err(PlatformError::Os("not a window".into()));
    }
    Ok(topmost(h))
}

/// Make `w` topmost, mark it as ours, draw its frame and start tracking it.
pub fn pin(w: WindowId, frame: Option<FrameStyle>) -> Result<()> {
    let h = hwnd(w);
    // SAFETY: IsWindow accepts any value.
    if !unsafe { IsWindow(Some(h)) }.as_bool() {
        return Err(PlatformError::Os("not a window".into()));
    }
    set_topmost(h, true)?;
    // SAFETY: a non-null marker value on the window; removed on unpin.
    if let Err(e) = unsafe {
        SetPropW(
            h,
            PIN_PROP,
            Some(HANDLE(std::ptr::without_provenance_mut(1))),
        )
    } {
        tracing::warn!("SetPropW failed: {}", e.message());
    }
    with_state(|s| {
        s.style = frame;
        s.track(h);
    })
    .ok_or_else(|| PlatformError::Os("pin state busy".into()))
}

/// Remove topmost from `w`, and its frame and tracking if Samtix pinned it.
pub fn unpin(w: WindowId) -> Result<()> {
    let h = hwnd(w);
    with_state(|s| s.forget(h));
    // SAFETY: removing our marker (no-op if absent).
    unsafe {
        let _ = RemovePropW(h, PIN_PROP);
    }
    set_topmost(h, false)
}

/// Whether Samtix pinned `w` (and still tracks it).
pub fn is_pinned(w: WindowId) -> bool {
    with_state(|s| s.windows.contains_key(&key(hwnd(w)))).unwrap_or(false)
}

pub fn pinned_windows() -> Vec<WindowId> {
    with_state(|s| s.windows.keys().map(|&k| WindowId(k as u64)).collect()).unwrap_or_default()
}

/// Unpin every window Samtix pinned (and only those). Returns how many.
pub fn unpin_all() -> usize {
    let windows = pinned_windows();
    for &w in &windows {
        if let Err(e) = unpin(w) {
            tracing::warn!("unpin {w:?} failed: {e}");
        }
    }
    windows.len()
}

/// Re-track windows still marked as pinned by a previous Samtix run (for
/// example after a crash), so they get their frame and are unpinned on exit.
pub fn adopt_pinned(frame: Option<FrameStyle>) -> usize {
    extern "system" fn collect(h: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the `&mut Vec<isize>` passed to EnumWindows
        // below, alive for the whole enumeration.
        let found = unsafe { &mut *(lparam.0 as *mut Vec<isize>) };
        // SAFETY: plain query on an enumerated window.
        if !unsafe { GetPropW(h, PIN_PROP) }.is_invalid() {
            found.push(key(h));
        }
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
    let mut n = 0;
    for k in found {
        let w = WindowId(k as u64);
        if !is_pinned(w) && pin(w, frame).is_ok() {
            n += 1;
        }
    }
    n
}

/// Change the frame of every pinned window (`None`: no frame).
pub fn set_frame(frame: Option<FrameStyle>) {
    with_state(|s| {
        let old = s.style;
        s.style = frame;
        let keys: Vec<isize> = s.windows.keys().copied().collect();
        for k in keys {
            let h = HWND(k as *mut _);
            let Some(p) = s.windows.get_mut(&k) else {
                continue;
            };
            // Same kind of frame: update in place; otherwise rebuild it.
            let same_kind = match (&p.frame, frame) {
                (Frame::Overlay(_), Some(f)) => f.thickness > DWM_MAX_THICKNESS,
                _ => false,
            };
            if same_kind && let (Frame::Overlay(o), Some(f)) = (&mut p.frame, frame.as_ref()) {
                apply_overlay_style(o, f);
                o.shape = (0, 0, 0, 0);
                place_overlay(h, o, Some(f));
                continue;
            }
            let previous = std::mem::replace(&mut p.frame, Frame::None);
            remove_frame(h, previous);
            if let Some(f) = frame {
                p.frame = create_frame(h, &f);
            }
        }
        tracing::debug!(?old, ?frame, "frame style updated");
    });
}

/// Number of WinEvent hooks currently installed (0 when nothing is pinned).
pub fn active_hooks() -> usize {
    with_state(|s| s.hook_count()).unwrap_or(0)
}

pub fn frame_kind(w: WindowId) -> Option<FrameKind> {
    with_state(|s| {
        s.windows.get(&key(hwnd(w))).map(|p| match p.frame {
            Frame::None => FrameKind::None,
            Frame::Dwm(_) => FrameKind::Dwm,
            Frame::Overlay(_) => FrameKind::Overlay,
        })
    })
    .flatten()
}

/// Screen rectangle of the overlay frame of `w`, if it has a visible one.
pub fn overlay_rect(w: WindowId) -> Option<Rect> {
    with_state(|s| {
        let Frame::Overlay(o) = &s.windows.get(&key(hwnd(w)))?.frame else {
            return None;
        };
        // SAFETY: plain queries on our own window.
        if !unsafe { IsWindowVisible(o.hwnd) }.as_bool() {
            return None;
        }
        let mut r = RECT::default();
        // SAFETY: plain query into a local RECT.
        unsafe { GetWindowRect(o.hwnd, &mut r) }.ok()?;
        Some(Rect {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        })
    })
    .flatten()
}

/// A full-screen Direct3D app (game) is running: what Windows calls Game
/// Mode for notifications, and what PowerToys checks (`detect_game_mode`).
pub fn game_mode_active() -> bool {
    // SAFETY: plain query.
    matches!(unsafe { SHQueryUserNotificationState() }, Ok(s) if s == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Windows accent colour as `0xRRGGBB`.
pub fn accent_color() -> Option<u32> {
    let mut abgr = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: DWORD-sized out buffer with its size; valid key/value names.
    let e = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            w!("AccentColor"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut abgr).cast()),
            Some(&mut size),
        )
    };
    if e.is_ok() {
        let (r, g, b) = (abgr & 0xFF, (abgr >> 8) & 0xFF, (abgr >> 16) & 0xFF);
        return Some((r << 16) | (g << 8) | b);
    }
    let mut argb = 0u32;
    let mut opaque = BOOL::default();
    // SAFETY: plain query into locals.
    unsafe { DwmGetColorizationColor(&mut argb, &mut opaque) }
        .ok()
        .map(|()| argb & 0x00FF_FFFF)
}

pub fn play_sound(sound: PinSound) {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let file = match sound {
        PinSound::On => "Speech On.wav",
        PinSound::Off => "Speech Sleep.wav",
    };
    let path = HSTRING::from(format!("{root}\\Media\\{file}"));
    // SAFETY: the path string outlives the call; SND_ASYNC copies what it needs.
    let ok = unsafe { PlaySoundW(&path, None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT) };
    if !ok.as_bool() {
        tracing::debug!("cannot play {file}");
    }
}

#[cfg(test)]
mod tests {
    //! These tests create real windows in this process and pump messages, so
    //! they exercise the actual Win32 paths.
    use super::*;
    use ::windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage, WS_EX_APPWINDOW,
        WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    fn pump(ms: u64) {
        let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        let mut msg = MSG::default();
        while std::time::Instant::now() < end {
            // SAFETY: standard message pump on this thread.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn test_window() -> HWND {
        // SAFETY: a plain visible top-level window of the system "STATIC"
        // class, owned by this test thread and destroyed by the test.
        unsafe {
            CreateWindowExW(
                WS_EX_APPWINDOW,
                w!("STATIC"),
                w!("samtix pin test"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                200,
                200,
                400,
                300,
                None,
                None,
                None,
                None,
            )
            .expect("create test window")
        }
    }

    const STYLE: FrameStyle = FrameStyle {
        color: 0x8A1538,
        thickness: 6,
        opacity: 80,
        rounded: true,
    };

    #[test]
    fn pin_tracks_frames_and_unpin_releases_everything() {
        let h = test_window();
        let w = WindowId(key(h) as u64);
        assert_eq!(active_hooks(), 0, "no hook before anything is pinned");

        pin(w, Some(STYLE)).expect("pin");
        assert!(is_topmost(w).expect("topmost"));
        assert!(is_pinned(w));
        assert!(active_hooks() > 0);
        assert_eq!(frame_kind(w), Some(FrameKind::Overlay));
        pump(50);
        let before = overlay_rect(w).expect("overlay visible");

        // Move the window: the frame follows (LOCATIONCHANGE hook).
        // SAFETY: moving our own test window.
        unsafe {
            SetWindowPos(h, None, 300, 260, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE).expect("move");
        }
        pump(100);
        let after = overlay_rect(w).expect("overlay visible");
        assert_ne!((after.x, after.y), (before.x, before.y), "frame moved");
        // It surrounds the window's visible bounds (coordinates may be scaled
        // when the test process is not DPI aware, so compare with DWM's view).
        let b = frame_bounds(h).expect("bounds");
        assert!(after.x < b.left && after.y < b.top, "{after:?} vs {b:?}");
        assert!(after.x + after.width > b.right && after.y + after.height > b.bottom);
        assert_eq!(
            b.left - after.x,
            after.x + after.width - b.right,
            "even ring"
        );

        // Thin frame switches to the DWM border where available.
        set_frame(Some(FrameStyle {
            thickness: 1,
            ..STYLE
        }));
        assert!(matches!(
            frame_kind(w),
            Some(FrameKind::Dwm | FrameKind::Overlay)
        ));
        set_frame(None);
        assert_eq!(frame_kind(w), Some(FrameKind::None));

        unpin(w).expect("unpin");
        assert!(!is_topmost(w).expect("topmost"));
        assert!(!is_pinned(w));
        assert_eq!(active_hooks(), 0, "hooks removed after the last unpin");

        // A window destroyed while pinned is forgotten and its hooks go away.
        pin(w, Some(STYLE)).expect("pin again");
        // SAFETY: destroying our own test window.
        unsafe { DestroyWindow(h).expect("destroy") };
        pump(100);
        assert!(pinned_windows().is_empty());
        assert_eq!(active_hooks(), 0);
    }

    #[test]
    fn helpers() {
        assert_eq!(colorref(0x112233), COLORREF(0x332211));
        assert_eq!(scale(4, 144), 6);
        assert_eq!(scale(8, 96), 8);
        let _ = game_mode_active();
        let _ = accent_color();
    }

    fn windows_of_class(class: &str) -> Vec<isize> {
        use ::windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowTextLengthW};
        let class = HSTRING::from(class);
        let mut out = Vec::new();
        let mut after: Option<HWND> = None;
        loop {
            // SAFETY: plain enumeration of top-level windows by class.
            let h = unsafe { FindWindowExW(None, after, &class, PCWSTR::null()) };
            match h {
                Ok(h) if !h.is_invalid() => {
                    // SAFETY: plain queries.
                    let real =
                        unsafe { IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0 };
                    if real {
                        out.push(key(h));
                    }
                    after = Some(h);
                }
                _ => return out,
            }
        }
    }

    /// Start `program`, wait for a new visible window of `class`, then pin,
    /// move, re-style and unpin it, and close it again.
    fn smoke(program: &str, args: &[&str], class: &str) {
        use ::windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
        let before = windows_of_class(class);
        // The app may hand off to an already running instance; its window is
        // closed with WM_CLOSE below rather than by waiting on this process.
        #[expect(clippy::zombie_processes, reason = "closed through its window")]
        let _child = std::process::Command::new(program)
            .args(args)
            .spawn()
            .expect("start program");
        let mut h = None;
        for _ in 0..200 {
            pump(50);
            if let Some(k) = windows_of_class(class)
                .into_iter()
                .find(|k| !before.contains(k))
            {
                h = Some(HWND(k as *mut _));
                break;
            }
        }
        let h = h.expect("new window");
        pump(1000);
        let w = WindowId(key(h) as u64);
        let info = window_info(w).expect("info");
        eprintln!("{program}: {info:?}");

        /// Never leave a foreign window topmost if an assertion fails.
        struct Unpin;
        impl Drop for Unpin {
            fn drop(&mut self) {
                unpin_all();
            }
        }
        let _unpin = Unpin;

        assert_eq!(active_hooks(), 0);
        pin(w, Some(STYLE)).expect("pin");
        assert!(is_topmost(w).expect("topmost"), "WS_EX_TOPMOST set");
        assert_eq!(active_hooks(), 3, "1 global + 2 for the window's process");
        assert_eq!(frame_kind(w), Some(FrameKind::Overlay));
        pump(100);
        let a = overlay_rect(w).expect("overlay");

        // Move it relative to where it opened (apps restore their position).
        let mut r = RECT::default();
        // SAFETY: querying and moving the window this test opened.
        unsafe {
            GetWindowRect(h, &mut r).expect("rect");
            let (x, y) = if r.left > 300 { (-80, -60) } else { (80, 60) };
            SetWindowPos(
                h,
                None,
                r.left + x,
                r.top + y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .expect("move");
        }
        pump(300);
        let b = overlay_rect(w).expect("overlay");
        assert_ne!((a.x, a.y), (b.x, b.y), "frame followed the window");
        let fb = frame_bounds(h).expect("bounds");
        assert!(b.x < fb.left && b.x + b.width > fb.right, "{b:?} vs {fb:?}");

        set_frame(Some(FrameStyle {
            thickness: 1,
            ..STYLE
        }));
        let thin = frame_kind(w);
        eprintln!("thin frame kind: {thin:?}");

        unpin(w).expect("unpin");
        assert!(!is_topmost(w).expect("topmost"), "WS_EX_TOPMOST cleared");
        assert_eq!(active_hooks(), 0, "no hook once nothing is pinned");

        // SAFETY: asking the window this test opened to close.
        unsafe {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        assert_eq!(thin, Some(FrameKind::Dwm), "Windows 11 uses the DWM border");
    }

    /// Cross-process smoke test against a real Notepad window:
    /// `cargo test -p samtix-platform -- --ignored smoke`.
    #[test]
    #[ignore = "opens a Notepad window on the interactive desktop"]
    fn notepad_smoke() {
        smoke("notepad.exe", &[], "Notepad");
    }

    #[test]
    #[ignore = "opens a File Explorer window on the interactive desktop"]
    fn explorer_smoke() {
        smoke("explorer.exe", &[r"C:\Windows"], "CabinetWClass");
    }

    /// Any other program: `SAMTIX_SMOKE_EXE`, `SAMTIX_SMOKE_ARGS` (spaces),
    /// `SAMTIX_SMOKE_CLASS`, e.g. Chrome with `--new-window about:blank` and
    /// `Chrome_WidgetWin_1`.
    #[test]
    #[ignore = "opens a window of the given program"]
    fn program_smoke() {
        let Ok(exe) = std::env::var("SAMTIX_SMOKE_EXE") else {
            return;
        };
        let args = std::env::var("SAMTIX_SMOKE_ARGS").unwrap_or_default();
        let args: Vec<&str> = args.split_whitespace().collect();
        let class = std::env::var("SAMTIX_SMOKE_CLASS").expect("SAMTIX_SMOKE_CLASS");
        smoke(&exe, &args, &class);
    }
}
