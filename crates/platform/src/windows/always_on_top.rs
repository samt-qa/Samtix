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
//!   exist) are an anti-aliased ring, concentric with the window's rounded
//!   corners, drawn in software into four thin click-through layered windows
//!   (no Direct2D, no window-sized surface). On Windows 11 the window's own
//!   border is recoloured as well, so the ring joins it without a seam.
//! - WinEvent hooks exist only while at least one window is pinned, and the
//!   per-window ones are scoped to the pinned windows' processes and to the
//!   exact events handled (location changes only for overlay frames).
//! - Ghost mode (new in Samtix): a pinned window made semi-transparent
//!   (`WS_EX_LAYERED` + `SetLayeredWindowAttributes(LWA_ALPHA)`) and
//!   click-through (`WS_EX_TRANSPARENT`). The original extended style and
//!   layered attributes are kept in the pin state and in a window property,
//!   and restored on un-ghost, unpin, disable and exit (and, after a crash,
//!   on the next start).
//!
//! Everything here runs on the event-loop thread; the state is thread-local
//! and the hook callbacks arrive through that thread's message loop.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};

use ::windows::Win32::Foundation::{
    COLORREF, CloseHandle, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE,
    SetLastError, WIN32_ERROR, WPARAM,
};
use ::windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_BORDER_COLOR, DWMWA_CLOAKED, DWMWA_COLOR_DEFAULT,
    DWMWA_EXCLUDED_FROM_PEEK, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DEFAULT, DWMWCP_ROUND, DWMWCP_ROUNDSMALL, DwmGetColorizationColor,
    DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use ::windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HGDIOBJ,
    RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow, SelectObject,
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
    BeginDeferWindowPos, CHILDID_SELF, CreateWindowExW, DefWindowProcW, DeferWindowPos,
    DestroyWindow, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, EndDeferWindowPos, EnumWindows,
    GWL_EXSTYLE, GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetLayeredWindowAttributes,
    GetPropW, GetShellWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    HTTRANSPARENT, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
    LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, LWA_COLORKEY, OBJID_WINDOW, RegisterClassW,
    RemovePropW, SW_HIDE, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetLayeredWindowAttributes, SetPropW, SetWindowLongPtrW, SetWindowPos, ShowWindow, ULW_ALPHA,
    UpdateLayeredWindow, WINEVENT_OUTOFCONTEXT, WM_NCHITTEST, WNDCLASSW, WS_DISABLED,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use ::windows::core::{BOOL, HSTRING, PCWSTR, PWSTR, w};

use super::os_err;
use crate::pin::{FrameKind, FrameStyle, PinSound, WindowInfo};
use crate::{PlatformError, Rect, Result, WindowId};

/// Marks windows pinned by Samtix (survives a runner restart).
const PIN_PROP: PCWSTR = w!("Samtix_AlwaysOnTop_Pinned");
/// Marks ghosted windows; its value is the encoded [`GhostOrig`], so a
/// window left ghosted by a crash can be restored on the next start.
const GHOST_PROP: PCWSTR = w!("Samtix_AlwaysOnTop_Ghost");
const FRAME_CLASS: PCWSTR = w!("SamtixPinFrame");
/// Up to this thickness (logical px) a Windows 11 DWM border is used; it is a
/// thin native line, so thicker frames need the overlay window.
const DWM_MAX_THICKNESS: u32 = 2;

/// Event ranges hooked per pinned process (only that process's events reach
/// us). Each range covers exactly events [`State::on_event`] handles: a wide
/// range such as `DESTROY..LOCATIONCHANGE` would also deliver REORDER, FOCUS,
/// SELECTION and STATECHANGE, which apps like browsers raise constantly.
const PROCESS_EVENT_RANGES: [(u32, u32); 3] = [
    (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
    (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
    (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
];

/// Hooked only for processes with a window drawn by an overlay frame (the
/// only thing that follows live moves). Location changes are the noisiest
/// event of all: many apps raise one for every caret move while typing.
const LOCATION_EVENT_RANGE: (u32, u32) = (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE);

/// Hooks of one pinned process.
#[derive(Default)]
struct ProcessHooks {
    base: Vec<HWINEVENTHOOK>,
    location: Option<HWINEVENTHOOK>,
}

impl ProcessHooks {
    fn len(&self) -> usize {
        self.base.len() + usize::from(self.location.is_some())
    }

    fn unhook_all(&mut self) {
        for h in self.base.drain(..).chain(self.location.take()) {
            unhook(h);
        }
    }
}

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
    /// Top, bottom, left and right strips of the ring.
    strips: [HWND; 4],
    /// What the strips currently show (re-rendered when it changes).
    rendered: Option<(Ring, u32, u8)>,
    /// Screen rectangle of the whole ring while it is visible.
    placed: Option<RECT>,
    /// Original native border colour, if we recoloured it (Windows 11).
    dwm_border: Option<Option<u32>>,
    /// [`Ring::under`] for this window.
    under: i32,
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
    /// Set while the window is a ghost: its original state to restore.
    ghost: Option<GhostOrig>,
}

#[derive(Default)]
struct State {
    windows: HashMap<isize, Pinned>,
    style: Option<FrameStyle>,
    global_hooks: Vec<HWINEVENTHOOK>,
    process_hooks: HashMap<u32, ProcessHooks>,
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
        self.global_hooks.len()
            + self
                .process_hooks
                .values()
                .map(ProcessHooks::len)
                .sum::<usize>()
    }

    /// Hooks exist only while something is pinned: one global hook for
    /// foreground changes plus per-process hooks for the pinned windows
    /// (location changes only where an overlay frame has to follow them).
    fn sync_hooks(&mut self) {
        let pids: BTreeSet<u32> = self.windows.values().map(|p| p.pid).collect();
        let overlay_pids: BTreeSet<u32> = self
            .windows
            .values()
            .filter(|p| matches!(p.frame, Frame::Overlay(_)))
            .map(|p| p.pid)
            .collect();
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
                hooks.unhook_all();
            }
            keep
        });
        for pid in pids {
            let hooks = self
                .process_hooks
                .entry(pid)
                .or_insert_with(|| ProcessHooks {
                    base: PROCESS_EVENT_RANGES
                        .iter()
                        .filter_map(|&(min, max)| hook(min, max, pid))
                        .collect(),
                    location: None,
                });
            let want_location = overlay_pids.contains(&pid);
            if want_location && hooks.location.is_none() {
                let (min, max) = LOCATION_EVENT_RANGE;
                hooks.location = hook(min, max, pid);
            } else if !want_location && let Some(h) = hooks.location.take() {
                unhook(h);
            }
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
        let ghost = self.windows.get(&key(h)).and_then(|p| p.ghost);
        if let Some(old) = self.windows.insert(key(h), Pinned { pid, frame, ghost }) {
            remove_frame(h, old.frame);
        }
        if ghost.is_some() {
            self.set_overlay_under(h, 0);
        }
        self.sync_hooks();
    }

    /// Stop tracking `h`; restores its frame. Does not touch topmost.
    fn forget(&mut self, h: HWND) -> bool {
        let Some(p) = self.windows.remove(&key(h)) else {
            return false;
        };
        // A ghost becomes a normal window again before anything else.
        if let Some(g) = p.ghost {
            restore_ghost(h, &g);
        }
        remove_frame(h, p.frame);
        // SAFETY: removing our own property; harmless if the window is gone.
        unsafe {
            let _ = RemovePropW(h, PIN_PROP);
        }
        self.sync_hooks();
        true
    }

    /// Re-render the overlay of `h` reaching `under` px under the window.
    fn set_overlay_under(&mut self, h: HWND, under: i32) {
        let style = self.style;
        if let Some(Pinned {
            frame: Frame::Overlay(o),
            ..
        }) = self.windows.get_mut(&key(h))
            && o.under != under
        {
            o.under = under;
            o.rendered = None;
            place_overlay(h, o, style.as_ref());
        }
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
                if let Frame::Overlay(o) = &mut p.frame {
                    o.hide();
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
        for (_, mut hooks) in self.process_hooks.drain() {
            hooks.unhook_all();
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
        && let Some(original) = set_dwm_border(h, style.color)
    {
        return Frame::Dwm(original);
    }
    match create_overlay(h, style) {
        Ok(o) => Frame::Overlay(o),
        Err(e) => {
            tracing::warn!("cannot create the frame window: {e}");
            Frame::None
        }
    }
}

/// Recolour the window's own border (Windows 11). Returns the colour to
/// restore later (`Some(None)`: the system default), or `None` where the
/// attribute does not exist (Windows 10).
fn set_dwm_border(h: HWND, color: u32) -> Option<Option<u32>> {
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
    // SAFETY: COLORREF-sized input buffer. Fails on Windows 10.
    let set = unsafe {
        DwmSetWindowAttribute(
            h,
            DWMWA_BORDER_COLOR,
            std::ptr::from_ref(&c).cast(),
            size_of::<COLORREF>() as u32,
        )
    };
    match set {
        Ok(()) => Some(had.then_some(original)),
        Err(e) => {
            tracing::debug!("DWMWA_BORDER_COLOR unavailable ({})", e.message());
            None
        }
    }
}

fn restore_dwm_border(h: HWND, original: Option<u32>) {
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

fn remove_frame(h: HWND, frame: Frame) {
    match frame {
        Frame::None => {}
        Frame::Dwm(original) => restore_dwm_border(h, original),
        Frame::Overlay(o) => {
            if let Some(original) = o.dwm_border {
                restore_dwm_border(h, original);
            }
            for s in o.strips {
                // SAFETY: our own frame windows, destroyed once.
                unsafe {
                    let _ = DestroyWindow(s);
                }
            }
        }
    }
}

// ---- overlay frame --------------------------------------------------------
//
// A ring around the window's visible bounds, drawn with anti-aliased edges
// and concentric with the window's own rounded corners. It is split into four
// click-through layered windows (top and bottom bands with the corners, left
// and right sides), so the pixels kept by DWM are only the ring itself, not a
// window-sized surface. Its inner edge reaches `UNDER` pixels below the
// window (which hides that part), so no background shows between the ring and
// the window's anti-aliased corners. On Windows 11 the window's own border
// line is recoloured too, so ring and window join without a seam.

/// How far the ring reaches under the window, in physical pixels.
const UNDER: i32 = 2;

/// Ring geometry in physical pixels, relative to the ring's outer box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Ring {
    /// Outer box size.
    w: i32,
    h: i32,
    /// Visible width outside the window.
    t: i32,
    /// Corner radius of the window itself (0: square corners).
    r: i32,
    /// Round the outer corners (concentric with the window's).
    round_outside: bool,
    /// How far the ring reaches under the window ([`UNDER`], or 0 while the
    /// window is a see-through ghost, so no line shows through it).
    under: i32,
}

/// Signed distance from `p` to the rounded rectangle `rect` (x0, y0, x1, y1)
/// with corner radius `rad`; negative inside.
fn rounded_rect_sd(p: (f32, f32), rect: (f32, f32, f32, f32), rad: f32) -> f32 {
    let (x0, y0, x1, y1) = rect;
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hx, hy) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    let rad = rad.min(hx).min(hy).max(0.0);
    let qx = (p.0 - cx).abs() - (hx - rad);
    let qy = (p.1 - cy).abs() - (hy - rad);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    outside + qx.max(qy).min(0.0) - rad
}

impl Ring {
    /// Thickness of the bands that hold the corners.
    fn band(&self) -> i32 {
        (self.t + self.under + self.r).min(self.h / 2)
    }

    /// Coverage (0..=1) of the pixel at `(x, y)`.
    fn coverage(&self, x: i32, y: i32) -> f32 {
        let p = (x as f32 + 0.5, y as f32 + 0.5);
        let (w, h, t, r) = (self.w as f32, self.h as f32, self.t as f32, self.r as f32);
        let outer_r = if self.round_outside && self.r > 0 {
            r + t
        } else {
            0.0
        };
        let outer = rounded_rect_sd(p, (0.0, 0.0, w, h), outer_r);
        let under = self.under as f32;
        let u = t + under;
        let inner = rounded_rect_sd(p, (u, u, w - u, h - u), (r - under).max(0.0));
        let inside_outer = (0.5 - outer).clamp(0.0, 1.0);
        let inside_inner = (0.5 - inner).clamp(0.0, 1.0);
        inside_outer * (1.0 - inside_inner)
    }

    /// The four strips as `(x, y, width, height)` inside the outer box:
    /// top, bottom, left, right.
    fn strips(&self) -> [(i32, i32, i32, i32); 4] {
        let b = self.band();
        let side = (self.t + self.under).min(self.w / 2);
        let mid = (self.h - 2 * b).max(0);
        [
            (0, 0, self.w, b),
            (0, self.h - b, self.w, b),
            (0, b, side, mid),
            (self.w - side, b, side, mid),
        ]
    }

    /// Premultiplied BGRA pixels of one strip.
    fn render(&self, strip: (i32, i32, i32, i32), color: u32, opacity: u8) -> Vec<u32> {
        let (sx, sy, sw, sh) = strip;
        let (r, g, b) = samtix_core::brand::rgb_parts(color);
        let max_a = f32::from(opacity.min(100)) / 100.0;
        let mut out = Vec::with_capacity((sw.max(0) * sh.max(0)) as usize);
        for y in sy..sy + sh {
            for x in sx..sx + sw {
                let a = self.coverage(x, y) * max_a;
                let pm = |c: u8| (f32::from(c) * a + 0.5) as u32;
                let a8 = (a * 255.0 + 0.5) as u32;
                out.push((a8 << 24) | (pm(r) << 16) | (pm(g) << 8) | pm(b));
            }
        }
        out
    }
}

static FRAME_CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

extern "system" fn frame_wndproc(h: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(h, msg, wparam, lparam) },
    }
}

fn create_strip() -> Result<HWND> {
    // SAFETY: class registration with a 'static name and a valid wndproc;
    // the window is ours and destroyed in `remove_frame`.
    unsafe {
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
        Ok(h)
    }
}

fn create_overlay(target: HWND, style: &FrameStyle) -> Result<Overlay> {
    let mut strips = [HWND::default(); 4];
    for i in 0..strips.len() {
        match create_strip() {
            Ok(h) => strips[i] = h,
            Err(e) => {
                for s in &strips[..i] {
                    // SAFETY: destroying the strips created just above.
                    unsafe {
                        let _ = DestroyWindow(*s);
                    }
                }
                return Err(e);
            }
        }
    }
    let mut o = Overlay {
        strips,
        rendered: None,
        placed: None,
        dwm_border: set_dwm_border(target, style.color),
        under: UNDER,
    };
    place_overlay(target, &mut o, Some(style));
    Ok(o)
}

/// Apply a new colour/opacity: re-render on the next placement.
fn apply_overlay_style(target: HWND, o: &mut Overlay, style: &FrameStyle) {
    o.rendered = None;
    if o.dwm_border.is_some() {
        set_dwm_border(target, style.color);
    }
}

impl Overlay {
    fn hide(&mut self) {
        for s in self.strips {
            // SAFETY: hiding our own frame window.
            unsafe {
                let _ = ShowWindow(s, SW_HIDE);
            }
        }
        self.placed = None;
    }
}

/// Push premultiplied `pixels` (`w`×`hgt`) to layered window `h` at `(x, y)`.
fn update_strip(h: HWND, x: i32, y: i32, w: i32, hgt: i32, pixels: &[u32]) -> Result<()> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -hgt, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    // SAFETY: a fresh memory DC and a DIB section of exactly w*hgt*4 bytes,
    // filled from `pixels` (same length, checked); both are released before
    // returning. UpdateLayeredWindow copies the pixels, nothing is kept.
    unsafe {
        if pixels.len() != (w.max(0) * hgt.max(0)) as usize {
            return Err(PlatformError::Os("frame strip size mismatch".into()));
        }
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return Err(PlatformError::Os("CreateCompatibleDC failed".into()));
        }
        let bitmap = match CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(b) if !bits.is_null() => b,
            Ok(b) => {
                let _ = DeleteObject(HGDIOBJ(b.0));
                let _ = DeleteDC(dc);
                return Err(PlatformError::Os("DIB section without bits".into()));
            }
            Err(e) => {
                let _ = DeleteDC(dc);
                return Err(os_err(e));
            }
        };
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
        let old = SelectObject(dc, HGDIOBJ(bitmap.0));
        let dst = POINT { x, y };
        let size = SIZE { cx: w, cy: hgt };
        let src = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let r = UpdateLayeredWindow(
            h,
            None,
            Some(&dst),
            Some(&size),
            Some(dc),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        r.map_err(os_err)
    }
}

/// Move the frame around `target` and stack it right behind it. Hidden while
/// the target is minimized, hidden or cloaked (another virtual desktop).
fn place_overlay(target: HWND, o: &mut Overlay, style: Option<&FrameStyle>) {
    let Some(style) = style else { return };
    // SAFETY: plain queries on the target window.
    let shown = unsafe { IsWindowVisible(target).as_bool() && !IsIconic(target).as_bool() };
    let Some(b) = frame_bounds(target).filter(|_| shown && !cloaked(target)) else {
        o.hide();
        return;
    };
    let dpi = dpi_of(target);
    // The recoloured native border already draws one pixel of the frame.
    let native = i32::from(o.dwm_border.is_some());
    let t = (scale(style.thickness.clamp(1, 64) as i32, dpi) - native).max(1);
    let ring = Ring {
        w: b.right - b.left + 2 * t,
        h: b.bottom - b.top + 2 * t,
        t,
        r: corner_radius(target, dpi),
        round_outside: style.rounded,
        under: o.under,
    };
    if ring.w <= 2 * (t + o.under) || ring.h <= 2 * (t + o.under) {
        o.hide();
        return;
    }
    let (x, y) = (b.left - t, b.top - t);
    let key = (ring, style.color, style.opacity);
    let strips = ring.strips();
    if o.rendered != Some(key) {
        for (h, s) in o.strips.iter().zip(strips) {
            if s.2 <= 0 || s.3 <= 0 {
                continue;
            }
            let pixels = ring.render(s, style.color, style.opacity);
            if let Err(e) = update_strip(*h, x + s.0, y + s.1, s.2, s.3, &pixels) {
                tracing::warn!("frame update failed: {e}");
            }
        }
        o.rendered = Some(key);
    }
    // Move all four together, right below the target in z-order.
    // SAFETY: positions our own windows; the defer handle is consumed by
    // EndDeferWindowPos (the system frees it if a step fails).
    unsafe {
        if let Ok(mut dwp) = BeginDeferWindowPos(4) {
            let mut ok = true;
            for (h, s) in o.strips.iter().zip(strips) {
                let visibility = if s.2 > 0 && s.3 > 0 {
                    SWP_SHOWWINDOW
                } else {
                    SWP_HIDEWINDOW
                };
                let flags = SWP_NOACTIVATE | SWP_NOSIZE | visibility;
                match DeferWindowPos(dwp, *h, Some(target), x + s.0, y + s.1, 0, 0, flags) {
                    Ok(next) => dwp = next,
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                let _ = EndDeferWindowPos(dwp);
            }
        }
    }
    o.placed = Some(RECT {
        left: x,
        top: y,
        right: x + ring.w,
        bottom: y + ring.h,
    });
}

// ---------------------------------------------------------------------------
// Ghost mode
// ---------------------------------------------------------------------------
//
// A ghost is a pinned window made semi-transparent and click-through. What
// it looked like before is remembered here and in `GHOST_PROP` and put back
// exactly: only the two style bits we change are touched (the app may change
// others meanwhile), and a window that was already layered gets its own
// colour key and alpha back. Windows that draw their own transparency with
// `UpdateLayeredWindow` have no attributes to restore and are refused.

/// The state of a window before it became a ghost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GhostOrig {
    /// `WS_EX_LAYERED` was set.
    layered: bool,
    /// `WS_EX_TRANSPARENT` was set.
    transparent: bool,
    /// Layered attributes of an already layered window: colour key
    /// (`COLORREF`), alpha and `LWA_*` flags.
    attrs: Option<(u32, u8, u32)>,
    /// Samtix pinned the window for the ghost (unpinned again with it).
    pinned_by_ghost: bool,
    /// The window was topmost on its own before (left topmost then).
    topmost: bool,
}

impl GhostOrig {
    /// Pack into a window property value (never 0). The colour key needs a
    /// 64-bit `usize`, which every supported Windows build has.
    fn encode(&self) -> u64 {
        let (key, alpha, flags) = self.attrs.unwrap_or((0, 0, 0));
        1 | (u64::from(self.layered) << 1)
            | (u64::from(self.transparent) << 2)
            | (u64::from(self.attrs.is_some()) << 3)
            | (u64::from(self.pinned_by_ghost) << 4)
            | (u64::from(self.topmost) << 5)
            | (u64::from(alpha) << 8)
            | (u64::from(flags & 0xFF) << 16)
            | (u64::from(key & 0x00FF_FFFF) << 24)
    }

    fn decode(v: u64) -> Option<Self> {
        if v & 1 == 0 {
            return None;
        }
        let bit = |n: u32| v & (1 << n) != 0;
        Some(Self {
            layered: bit(1),
            transparent: bit(2),
            attrs: bit(3).then_some((
                ((v >> 24) & 0x00FF_FFFF) as u32,
                ((v >> 8) & 0xFF) as u8,
                ((v >> 16) & 0xFF) as u32,
            )),
            pinned_by_ghost: bit(4),
            topmost: bit(5),
        })
    }

    /// Alpha of the ghost: `opacity` percent of the window's own alpha.
    fn alpha(&self, opacity: u8) -> u8 {
        let base = match self.attrs {
            Some((_, a, flags)) if flags & LWA_ALPHA.0 != 0 => u32::from(a),
            _ => 255,
        };
        let pct = u32::from(opacity.clamp(1, 100));
        ((base * pct + 50) / 100).clamp(1, 255) as u8
    }
}

fn ex_style(h: HWND) -> u32 {
    // SAFETY: reading the extended style of any window handle is harmless.
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 }
}

fn set_ex_style(h: HWND, style: u32) -> Result<()> {
    // SAFETY: SetWindowLongPtrW returns the previous value, which may be 0;
    // clearing the last error first tells a failure from a 0 style. Only the
    // extended style is changed (no window procedure or pointer).
    unsafe {
        SetLastError(WIN32_ERROR(0));
        if SetWindowLongPtrW(h, GWL_EXSTYLE, style as isize) == 0 {
            let e = GetLastError();
            if e.0 != 0 {
                return Err(PlatformError::Os(format!(
                    "cannot change the window style (error {})",
                    e.0
                )));
            }
        }
    }
    Ok(())
}

/// Layered attributes set with `SetLayeredWindowAttributes`, or `None` for
/// a window that uses `UpdateLayeredWindow` (or was never given any).
fn layered_attrs(h: HWND) -> Option<(u32, u8, u32)> {
    let mut key = COLORREF(0);
    let mut alpha = 0u8;
    let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
    // SAFETY: three local out buffers of the types the call expects.
    unsafe {
        GetLayeredWindowAttributes(
            h,
            Some(std::ptr::from_mut(&mut key)),
            Some(std::ptr::from_mut(&mut alpha)),
            Some(std::ptr::from_mut(&mut flags)),
        )
    }
    .ok()
    .map(|()| (key.0, alpha, flags.0))
}

fn set_layered_attrs(h: HWND, key: u32, alpha: u8, flags: u32) -> Result<()> {
    // SAFETY: plain call on a layered window; fails harmlessly otherwise.
    unsafe {
        SetLayeredWindowAttributes(
            h,
            COLORREF(key),
            alpha,
            LAYERED_WINDOW_ATTRIBUTES_FLAGS(flags),
        )
    }
    .map_err(os_err)
}

/// Make `h` see-through (`opacity` percent) and click-through.
fn apply_ghost(h: HWND, orig: &GhostOrig, opacity: u8) -> Result<()> {
    let ex = ex_style(h);
    set_ex_style(h, ex | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0)?;
    // Keep the window's own colour key, if it has one.
    let (key, keyed) = match orig.attrs {
        Some((k, _, f)) => (k, f & LWA_COLORKEY.0),
        None => (0, 0),
    };
    if let Err(e) = set_layered_attrs(h, key, orig.alpha(opacity), keyed | LWA_ALPHA.0) {
        restore_style_bits(h, orig);
        return Err(e);
    }
    Ok(())
}

/// Put back the two style bits a ghost changes, leaving the others alone.
fn restore_style_bits(h: HWND, orig: &GhostOrig) {
    let mut ex = ex_style(h) & !(WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0);
    if orig.layered {
        ex |= WS_EX_LAYERED.0;
    }
    if orig.transparent {
        ex |= WS_EX_TRANSPARENT.0;
    }
    if let Err(e) = set_ex_style(h, ex) {
        tracing::warn!("cannot restore a ghosted window: {e}");
    }
}

/// Undo [`apply_ghost`] and remove the ghost marker.
fn restore_ghost(h: HWND, orig: &GhostOrig) {
    if let Some((key, alpha, flags)) = orig.attrs {
        let _ = set_layered_attrs(h, key, alpha, flags);
    }
    restore_style_bits(h, orig);
    if !orig.layered {
        // Leaving layered mode: the window must repaint itself (MSDN,
        // "Using Layered Windows").
        // SAFETY: plain repaint request; harmless if the window is gone.
        unsafe {
            let _ = RedrawWindow(
                Some(h),
                None,
                None,
                RDW_ERASE | RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN,
            );
        }
    }
    // SAFETY: removing our own property; harmless if absent or gone.
    unsafe {
        let _ = RemovePropW(h, GHOST_PROP);
    }
}

/// Windows still marked as ghosts by a previous run that ended without
/// restoring them (a crash): make them normal again. Returns how many.
fn restore_orphan_ghosts() -> usize {
    let mut n = 0;
    for k in windows_with_prop(GHOST_PROP) {
        let h = HWND(k as *mut _);
        if with_state(|s| s.windows.get(&k).is_some_and(|p| p.ghost.is_some())).unwrap_or(true) {
            continue; // ours, still tracked
        }
        // SAFETY: plain query on an enumerated window.
        let v = unsafe { GetPropW(h, GHOST_PROP) }.0 as usize as u64;
        let Some(orig) = GhostOrig::decode(v) else {
            continue;
        };
        restore_ghost(h, &orig);
        if orig.pinned_by_ghost {
            // SAFETY: removing our own marker.
            unsafe {
                let _ = RemovePropW(h, PIN_PROP);
            }
            if !orig.topmost {
                set_topmost(h, false).ok();
            }
        }
        n += 1;
    }
    n
}

/// Top-level windows that carry the property `prop`.
fn windows_with_prop(prop: PCWSTR) -> Vec<isize> {
    struct Search {
        prop: PCWSTR,
        found: Vec<isize>,
    }
    extern "system" fn collect(h: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the `&mut Search` passed to EnumWindows below,
        // alive for the whole enumeration.
        let search = unsafe { &mut *(lparam.0 as *mut Search) };
        // SAFETY: plain query on an enumerated window.
        if !unsafe { GetPropW(h, search.prop) }.is_invalid() {
            search.found.push(key(h));
        }
        BOOL::from(true)
    }
    let mut search = Search {
        prop,
        found: Vec::new(),
    };
    // SAFETY: the callback only touches `search`, which outlives the call.
    let _ = unsafe {
        EnumWindows(
            Some(collect),
            LPARAM(std::ptr::from_mut(&mut search) as isize),
        )
    };
    search.found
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

pub(crate) fn process_path(h: HWND) -> Option<String> {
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
/// Windows a crashed run left as ghosts are made normal again first (a
/// click-through window nobody can un-ghost would be unusable).
pub fn adopt_pinned(frame: Option<FrameStyle>) -> usize {
    let ghosts = restore_orphan_ghosts();
    if ghosts > 0 {
        tracing::info!(ghosts, "restored windows left as ghosts");
    }
    let mut n = 0;
    for k in windows_with_prop(PIN_PROP) {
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
                apply_overlay_style(h, o, f);
                place_overlay(h, o, Some(f));
                continue;
            }
            let previous = std::mem::replace(&mut p.frame, Frame::None);
            remove_frame(h, previous);
            if let Some(f) = frame {
                p.frame = create_frame(h, &f);
            }
        }
        // Overlay frames appeared or went away: location hooks follow.
        s.sync_hooks();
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
        let r = o.placed?;
        Some(Rect {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        })
    })
    .flatten()
}

/// Make `w` a ghost: pinned (pinned now if it was not), `opacity` percent
/// opaque and click-through. Fails for windows that draw their own
/// transparency, and for windows of a more privileged process.
pub fn ghost(w: WindowId, frame: Option<FrameStyle>, opacity: u8) -> Result<()> {
    let h = hwnd(w);
    // SAFETY: IsWindow accepts any value.
    if !unsafe { IsWindow(Some(h)) }.as_bool() {
        return Err(PlatformError::Os("not a window".into()));
    }
    if is_ghosted(w) {
        return set_ghost_opacity_of(h, opacity);
    }
    let ex = ex_style(h);
    let layered = ex & WS_EX_LAYERED.0 != 0;
    let attrs = if layered {
        Some(
            layered_attrs(h)
                .ok_or_else(|| PlatformError::Os("the window draws its own transparency".into()))?,
        )
    } else {
        None
    };
    let was_pinned = is_pinned(w);
    let orig = GhostOrig {
        layered,
        transparent: ex & WS_EX_TRANSPARENT.0 != 0,
        attrs,
        pinned_by_ghost: !was_pinned,
        topmost: topmost(h),
    };
    if !was_pinned {
        pin(w, frame)?;
    }
    if let Err(e) = apply_ghost(h, &orig, opacity) {
        if !was_pinned {
            let _ = unpin_keeping(h, orig.topmost);
        }
        return Err(e);
    }
    // SAFETY: a non-null value on the window; removed on un-ghost.
    if let Err(e) = unsafe {
        SetPropW(
            h,
            GHOST_PROP,
            Some(HANDLE(std::ptr::without_provenance_mut(
                orig.encode() as usize
            ))),
        )
    } {
        tracing::warn!("SetPropW failed: {}", e.message());
    }
    with_state(|s| {
        if let Some(p) = s.windows.get_mut(&key(h)) {
            p.ghost = Some(orig);
        }
        s.set_overlay_under(h, 0);
    })
    .ok_or_else(|| PlatformError::Os("pin state busy".into()))
}

/// Unpin `h` but leave it topmost if it was topmost on its own.
fn unpin_keeping(h: HWND, topmost: bool) -> Result<()> {
    with_state(|s| s.forget(h));
    // SAFETY: removing our marker (no-op if absent).
    unsafe {
        let _ = RemovePropW(h, PIN_PROP);
    }
    if topmost {
        Ok(())
    } else {
        set_topmost(h, false)
    }
}

fn set_ghost_opacity_of(h: HWND, opacity: u8) -> Result<()> {
    let orig = with_state(|s| s.windows.get(&key(h)).and_then(|p| p.ghost)).flatten();
    match orig {
        Some(o) => apply_ghost(h, &o, opacity),
        None => Ok(()),
    }
}

/// Make `w` a normal window again; unpin it if the ghost pinned it.
pub fn unghost(w: WindowId) -> Result<()> {
    let h = hwnd(w);
    let orig = with_state(|s| s.windows.get_mut(&key(h)).and_then(|p| p.ghost.take())).flatten();
    let Some(orig) = orig else {
        return Ok(());
    };
    restore_ghost(h, &orig);
    if orig.pinned_by_ghost {
        unpin_keeping(h, orig.topmost)
    } else {
        with_state(|s| s.set_overlay_under(h, UNDER));
        Ok(())
    }
}

/// Whether `w` is a ghost.
pub fn is_ghosted(w: WindowId) -> bool {
    with_state(|s| {
        s.windows
            .get(&key(hwnd(w)))
            .is_some_and(|p| p.ghost.is_some())
    })
    .unwrap_or(false)
}

pub fn ghosted_windows() -> Vec<WindowId> {
    with_state(|s| {
        s.windows
            .iter()
            .filter(|(_, p)| p.ghost.is_some())
            .map(|(&k, _)| WindowId(k as u64))
            .collect()
    })
    .unwrap_or_default()
}

/// Un-ghost every ghost. Returns how many.
pub fn unghost_all() -> usize {
    let windows = ghosted_windows();
    for &w in &windows {
        if let Err(e) = unghost(w) {
            tracing::warn!("unghost {w:?} failed: {e}");
        }
    }
    windows.len()
}

/// Change the opacity of every ghost (percent).
pub fn set_ghost_opacity(opacity: u8) {
    for w in ghosted_windows() {
        if let Err(e) = set_ghost_opacity_of(hwnd(w), opacity) {
            tracing::warn!("ghost opacity of {w:?}: {e}");
        }
    }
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
        assert_eq!(
            active_hooks(),
            1 + PROCESS_EVENT_RANGES.len(),
            "no location hook without an overlay frame"
        );
        set_frame(Some(STYLE));
        assert_eq!(frame_kind(w), Some(FrameKind::Overlay));
        assert_eq!(active_hooks(), 1 + PROCESS_EVENT_RANGES.len() + 1);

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

    /// The per-process hooks deliver exactly the events `on_event` handles,
    /// nothing in between (REORDER, FOCUS, STATECHANGE... would wake the
    /// runner for every keystroke in some apps).
    #[test]
    fn hook_ranges_cover_only_handled_events() {
        let handled = [
            EVENT_SYSTEM_MOVESIZEEND,
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZEEND,
            EVENT_OBJECT_DESTROY,
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_HIDE,
            EVENT_OBJECT_LOCATIONCHANGE,
        ];
        let ranges: Vec<(u32, u32)> = PROCESS_EVENT_RANGES
            .iter()
            .copied()
            .chain([LOCATION_EVENT_RANGE])
            .collect();
        let delivered: Vec<u32> = ranges.iter().flat_map(|&(a, b)| a..=b).collect();
        for e in handled {
            assert_eq!(
                delivered.iter().filter(|&&d| d == e).count(),
                1,
                "{e:#x} delivered once"
            );
        }
        for d in &delivered {
            assert!(handled.contains(d), "{d:#x} hooked but never handled");
        }
    }

    const RING: Ring = Ring {
        w: 300,
        h: 200,
        t: 6,
        r: 12,
        round_outside: true,
        under: UNDER,
    };

    #[test]
    fn ring_is_solid_outside_the_window_and_empty_inside() {
        let r = RING;
        // Middle of each edge, inside the visible band: fully covered.
        for (x, y) in [(150, 2), (150, 197), (2, 100), (297, 100)] {
            assert!((r.coverage(x, y) - 1.0).abs() < 1e-6, "({x},{y})");
        }
        // Reaches UNDER px below the window edge, then stops.
        assert!(r.coverage(150, r.t + UNDER - 1) > 0.99);
        assert!(r.coverage(150, r.t + UNDER + 1) < 0.01);
        // Deep inside the window: nothing.
        assert_eq!(r.coverage(150, 100), 0.0);
        // Outside the rounded outer corner: nothing; on its edge: partial
        // (anti-aliased), not a hard step.
        assert_eq!(r.coverage(0, 0), 0.0);
        let partial = (0..r.band())
            .flat_map(|y| (0..r.band()).map(move |x| (x, y)))
            .map(|(x, y)| r.coverage(x, y))
            .filter(|c| *c > 0.05 && *c < 0.95)
            .count();
        assert!(
            partial > 4,
            "corner edge is smoothed ({partial} partial pixels)"
        );
    }

    #[test]
    fn square_ring_when_not_rounded() {
        let r = Ring {
            r: 0,
            round_outside: false,
            ..RING
        };
        assert!((r.coverage(0, 0) - 1.0).abs() < 1e-6);
        assert!((r.coverage(299, 199) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn strips_cover_the_ring_exactly_once() {
        for ring in [
            RING,
            Ring {
                r: 0,
                round_outside: false,
                ..RING
            },
            Ring {
                w: 40,
                h: 30,
                ..RING
            },
        ] {
            let strips = ring.strips();
            for y in 0..ring.h {
                for x in 0..ring.w {
                    let n = strips
                        .iter()
                        .filter(|s| x >= s.0 && x < s.0 + s.2 && y >= s.1 && y < s.1 + s.3)
                        .count();
                    assert!(n <= 1, "{ring:?}: ({x},{y}) in {n} strips");
                    if ring.coverage(x, y) > 0.0 {
                        assert_eq!(n, 1, "{ring:?}: ({x},{y}) not drawn");
                    }
                }
            }
        }
    }

    #[test]
    fn render_is_premultiplied() {
        let px = RING.render((0, 0, RING.w, 1), 0x8A1538, 100);
        let mid = px[150];
        assert_eq!(mid >> 24, 255);
        assert_eq!((mid >> 16) & 0xFF, 0x8A);
        assert_eq!(mid & 0xFF, 0x38);
        let half = RING.render((0, 0, RING.w, 1), 0x8A1538, 50)[150];
        assert_eq!(half >> 24, 128);
        assert_eq!((half >> 16) & 0xFF, 0x45);
    }

    #[test]
    fn ghost_state_round_trips_through_the_property() {
        let plain = GhostOrig {
            layered: false,
            transparent: false,
            attrs: None,
            pinned_by_ghost: true,
            topmost: false,
        };
        let layered = GhostOrig {
            layered: true,
            transparent: true,
            attrs: Some((0x00AB_CDEF, 200, LWA_ALPHA.0 | LWA_COLORKEY.0)),
            pinned_by_ghost: false,
            topmost: true,
        };
        for g in [plain, layered] {
            assert_ne!(g.encode(), 0, "a property value is never 0");
            assert_eq!(GhostOrig::decode(g.encode()), Some(g));
        }
        assert_eq!(GhostOrig::decode(0), None);
        assert_eq!(GhostOrig::decode(2), None, "no marker bit");
    }

    #[test]
    fn ghost_alpha_scales_the_window_alpha() {
        let plain = GhostOrig {
            layered: false,
            transparent: false,
            attrs: None,
            pinned_by_ghost: true,
            topmost: false,
        };
        assert_eq!(plain.alpha(50), 128);
        assert_eq!(plain.alpha(20), 51);
        assert_eq!(plain.alpha(90), 230);
        assert_eq!(plain.alpha(0), 3, "never fully invisible");
        assert_eq!(plain.alpha(200), 255);
        let half = GhostOrig {
            layered: true,
            attrs: Some((0, 128, LWA_ALPHA.0)),
            ..plain
        };
        assert_eq!(half.alpha(50), 64);
        // A colour-keyed window without its own alpha counts as opaque.
        let keyed = GhostOrig {
            layered: true,
            attrs: Some((0xFF00FF, 0, LWA_COLORKEY.0)),
            ..plain
        };
        assert_eq!(keyed.alpha(50), 128);
    }

    #[test]
    fn ring_under_is_configurable() {
        let flush = Ring { under: 0, ..RING };
        // Stops right at the window edge: nothing drawn under the window.
        assert!(flush.coverage(150, flush.t - 1) > 0.99);
        assert!(flush.coverage(150, flush.t + 1) < 0.01);
        assert!(flush.band() < RING.band());
    }

    fn layered_info(h: HWND) -> (bool, bool, Option<(u32, u8, u32)>) {
        let ex = ex_style(h);
        (
            ex & WS_EX_LAYERED.0 != 0,
            ex & WS_EX_TRANSPARENT.0 != 0,
            layered_attrs(h),
        )
    }

    /// Ghost mode on test windows this test creates (never another app's):
    /// see-through, click-through, pinned; restored exactly on un-ghost,
    /// unpin, `unpin_all` (module disable / exit) and after a "crash".
    /// `cargo test -p samtix-platform -- --ignored ghost_live --nocapture`
    #[test]
    #[ignore = "shows test windows on the interactive desktop"]
    fn ghost_live() {
        use ::windows::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
        };
        use ::windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, WindowFromPoint};
        // SAFETY: plain per-thread setting, before any window is created.
        unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let h = test_window();
        let w = WindowId(key(h) as u64);
        pump(200);
        let ex_before = ex_style(h);
        assert_eq!(layered_info(h), (false, false, None));
        assert!(!topmost(h));

        // 1. Ghost an unpinned window: pinned, 50 % alpha, click-through.
        ghost(w, Some(STYLE), 50).expect("ghost");
        pump(100);
        assert!(is_ghosted(w) && is_pinned(w) && topmost(h));
        assert_eq!(ghosted_windows(), vec![w]);
        let (layered, transparent, attrs) = layered_info(h);
        assert!(layered && transparent);
        assert_eq!(
            attrs.map(|a| (a.1, a.2 & LWA_ALPHA.0)),
            Some((128, LWA_ALPHA.0))
        );
        // SAFETY: plain query on our own window property.
        assert!(!unsafe { GetPropW(h, GHOST_PROP) }.is_invalid());
        // The frame stays, flush with the window (nothing shows through it).
        assert_eq!(frame_kind(w), Some(FrameKind::Overlay));
        let o = overlay_rect(w).expect("overlay");
        let b = frame_bounds(h).expect("bounds");
        assert!(o.x < b.left && o.x + o.width > b.right);
        // Clicks at its centre reach whatever is below, not the ghost.
        let centre = POINT {
            x: (b.left + b.right) / 2,
            y: (b.top + b.bottom) / 2,
        };
        // SAFETY: plain hit-test queries.
        let hit = unsafe { GetAncestor(WindowFromPoint(centre), GA_ROOT) };
        assert_ne!(hit, h, "the ghost is click-through");

        set_ghost_opacity(30);
        assert_eq!(layered_info(h).2.map(|a| a.1), Some(77));
        // Ghosting again only updates the opacity.
        ghost(w, Some(STYLE), 90).expect("ghost again");
        assert_eq!(layered_info(h).2.map(|a| a.1), Some(230));

        // 2. Un-ghost: exactly as before, unpinned, no hooks left.
        assert_eq!(unghost_all(), 1);
        pump(50);
        assert_eq!(ex_style(h), ex_before, "extended style restored");
        assert!(!is_ghosted(w) && !is_pinned(w) && !topmost(h));
        assert_eq!(active_hooks(), 0);
        // SAFETY: plain query.
        assert!(unsafe { GetPropW(h, GHOST_PROP) }.is_invalid());
        // SAFETY: plain query.
        assert!(unsafe { GetPropW(h, PIN_PROP) }.is_invalid());

        // 3. A window pinned before stays pinned after un-ghosting, and the
        //    frame reaches under it again.
        pin(w, Some(STYLE)).expect("pin");
        ghost(w, Some(STYLE), 50).expect("ghost pinned");
        unghost(w).expect("unghost");
        assert!(is_pinned(w) && topmost(h) && !is_ghosted(w));
        assert_eq!(ex_style(h), ex_before | WS_EX_TOPMOST.0);
        // Unpinning a ghost restores it too.
        ghost(w, Some(STYLE), 50).expect("ghost");
        unpin(w).expect("unpin");
        assert_eq!(ex_style(h), ex_before);
        // So does `unpin_all` (module disable, runner exit).
        ghost(w, Some(STYLE), 50).expect("ghost");
        assert_eq!(unpin_all(), 1);
        assert_eq!(ex_style(h), ex_before);
        assert_eq!(active_hooks(), 0);

        // 4. An already layered window keeps its own alpha.
        set_ex_style(h, ex_before | WS_EX_LAYERED.0).expect("layered");
        set_layered_attrs(h, 0, 200, LWA_ALPHA.0).expect("alpha");
        ghost(w, Some(STYLE), 50).expect("ghost layered");
        assert_eq!(layered_info(h).2.map(|a| a.1), Some(100));
        unghost(w).expect("unghost layered");
        assert_eq!(layered_info(h), (true, false, Some((0, 200, LWA_ALPHA.0))));
        set_ex_style(h, ex_before).expect("plain again");

        // 5. A window left as a ghost by a crash is restored on the next
        //    start (`adopt_pinned`), and not pinned again.
        ghost(w, Some(STYLE), 50).expect("ghost");
        with_state(|s| {
            // Forget everything without restoring, as a crash would.
            for (_, p) in s.windows.drain() {
                if let Frame::Overlay(o) = p.frame {
                    for strip in o.strips {
                        // SAFETY: our own frame windows.
                        unsafe {
                            let _ = DestroyWindow(strip);
                        }
                    }
                }
            }
            s.sync_hooks();
        });
        assert_eq!(ex_style(h) & WS_EX_TRANSPARENT.0, WS_EX_TRANSPARENT.0);
        assert_eq!(adopt_pinned(Some(STYLE)), 0, "not pinned again");
        assert_eq!(ex_style(h), ex_before, "restored after the crash");
        assert!(!topmost(h));

        // 6. A window that draws its own transparency (UpdateLayeredWindow)
        //    is refused and left untouched.
        let u = test_window();
        let uw = WindowId(key(u) as u64);
        let ex_u = ex_style(u) | WS_EX_LAYERED.0;
        set_ex_style(u, ex_u).expect("layered");
        update_strip(u, 600, 300, 64, 48, &[0x8000_0000; 64 * 48]).expect("ULW");
        assert_eq!(layered_attrs(u), None, "per-pixel layered window");
        assert!(ghost(uw, Some(STYLE), 50).is_err());
        assert!(!is_pinned(uw) && !topmost(u));
        assert_eq!(ex_style(u), ex_u);
        assert_eq!(active_hooks(), 0);

        // SAFETY: destroying our own test windows.
        unsafe {
            let _ = DestroyWindow(u);
            let _ = DestroyWindow(h);
        }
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
        assert_eq!(
            active_hooks(),
            1 + PROCESS_EVENT_RANGES.len() + 1,
            "1 global + the process ranges + location (overlay frame)"
        );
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

    /// Pin a test window of our own with a frame and keep it on screen for
    /// `SAMTIX_PREVIEW_SECS` (default 15) so the frame can be looked at or
    /// captured. `SAMTIX_PREVIEW_THICKNESS` sets the thickness (default 4).
    /// Prints the window's visible bounds in physical pixels.
    /// `cargo test -p samtix-platform -- --ignored frame_preview --nocapture`
    #[test]
    #[ignore = "shows a window on the interactive desktop"]
    fn frame_preview() {
        use ::windows::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
        };
        let env = |k: &str, d: u64| {
            std::env::var(k)
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(d)
        };
        let secs = env("SAMTIX_PREVIEW_SECS", 15);
        let thickness = env("SAMTIX_PREVIEW_THICKNESS", 4) as u32;
        // Same awareness as the runner, so coordinates are physical pixels.
        // SAFETY: plain per-thread setting, before any window is created.
        unsafe {
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        let h = test_window();
        // SAFETY: placing our own test window.
        unsafe {
            let _ = SetWindowPos(h, None, 300, 220, 900, 600, SWP_NOACTIVATE);
        }
        pump(500);
        let w = WindowId(key(h) as u64);
        pin(
            w,
            Some(FrameStyle {
                color: 0x8A1538,
                thickness,
                opacity: 100,
                rounded: true,
            }),
        )
        .expect("pin");
        pump(300);
        let fb = frame_bounds(h).expect("bounds");
        eprintln!(
            "PREVIEW bounds={},{},{},{} overlay={:?} dpi={} radius={}",
            fb.left,
            fb.top,
            fb.right,
            fb.bottom,
            overlay_rect(w),
            dpi_of(h),
            corner_radius(h, dpi_of(h))
        );
        pump(secs * 1000);
        unpin_all();
        // SAFETY: destroying our own test window.
        unsafe {
            let _ = DestroyWindow(h);
        }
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
