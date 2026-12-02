//! Color picker overlay for Windows: a layered, click-through, topmost
//! window that follows the cursor, plus low-level mouse and keyboard hooks
//! that exist only while picking.
//!
//! Derived from PowerToys `src/modules/colorPicker/ColorPickerUI/`:
//! - `Mouse/MouseHook.cs`, `Keyboard/GlobalKeyboardHook.cs`,
//!   `Keyboard/KeyboardMonitor.cs` — `WH_MOUSE_LL` / `WH_KEYBOARD_LL` while
//!   active; left click picks, right click and Esc cancel, the wheel zooms,
//!   handled input is swallowed so the app underneath never sees it.
//! - `Mouse/MouseInfoProvider.cs` — follow the cursor, refresh limited to the
//!   display refresh rate.
//! - `Helpers/ZoomWindowHelper.cs`, `Views/ZoomView.xaml.cs` — magnifier
//!   levels and the pixel grid from 4× upwards with the cursor pixel framed.
//! - `Helpers/WindowCaptureExclusionHelper.cs` — `WDA_EXCLUDEFROMCAPTURE` so
//!   the overlay never ends up in its own screen sample.
//!
//! Only a small square around the cursor is copied with `BitBlt` (one pixel
//! without magnifier), never the whole screen. Rendering is plain GDI into a
//! premultiplied 32-bpp DIB pushed with `UpdateLayeredWindow`.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::{
    COLORREF, ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use ::windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, BitBlt,
    CAPTUREBLT, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection,
    CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CALCRECT, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_RTLREADING, DT_SINGLELINE, DT_TOP, DeleteDC, DeleteObject, DrawTextW, GdiFlush, GetDC,
    GetDeviceCaps, GetMonitorInfoW, HBITMAP, HDC, HFONT, HGDIOBJ, MONITOR_DEFAULTTONEAREST,
    MONITORINFO, MonitorFromPoint, OUT_DEFAULT_PRECIS, ROP_CODE, ReleaseDC, SRCCOPY, SelectObject,
    SetBkMode, SetTextColor, TRANSPARENT, VREFRESH,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use ::windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetThreadDpiAwarenessContext,
};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, HHOOK,
    KBDLLHOOKSTRUCT, KillTimer, MA_NOACTIVATE, MSLLHOOKSTRUCT, PostMessageW, RegisterClassW,
    SW_SHOWNOACTIVATE, SetCursorPos, SetTimer, SetWindowDisplayAffinity, SetWindowsHookExW,
    ShowWindow, ULW_ALPHA, UnhookWindowsHookEx, UpdateLayeredWindow, WDA_EXCLUDEFROMCAPTURE,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use ::windows::core::{PCWSTR, w};
use samtix_core::brand::{self, Palette};

use super::os_err;
use crate::picker::{self, PickerLabel, PickerOptions, PickerOutcome, metrics};
use crate::{PlatformError, Point, Rect, Result};

const CLASS_NAME: PCWSTR = w!("SamtixColorPickerOverlay");
const WM_PICK: u32 = WM_APP + 20;
const WM_CANCEL: u32 = WM_APP + 21;
const WM_ZOOM: u32 = WM_APP + 22;
const WM_MOVED: u32 = WM_APP + 23;
const WM_NUDGE: u32 = WM_APP + 24;
const TIMER_ID: usize = 1;

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    /// Overlay window the hooks post to; 0 when no session is open. The hook
    /// procedures read only this and `MOVE_PENDING`, never `SESSION`, so they
    /// cannot collide with a borrow held by the window procedure.
    static TARGET: Cell<isize> = const { Cell::new(0) };
    static MOVE_PENDING: Cell<bool> = const { Cell::new(false) };
}

fn post(msg: u32, wparam: usize, lparam: isize) {
    let hwnd = TARGET.with(Cell::get);
    if hwnd != 0 {
        // SAFETY: posting to our own overlay window; a stale handle just fails.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(hwnd as *mut _)),
                msg,
                WPARAM(wparam),
                LPARAM(lparam),
            )
        };
    }
}

// ---------------------------------------------------------------------------
// Public entry points (re-exported through `crate::picker`).
// ---------------------------------------------------------------------------

pub fn is_active() -> bool {
    TARGET.with(Cell::get) != 0
}

pub fn cancel() {
    post(WM_CANCEL, 0, 0);
}

pub fn set_clipboard_text(text: &str) -> Result<()> {
    super::clipboard::set_text(text)
}

pub fn start(options: PickerOptions) -> Result<()> {
    let started = Instant::now();
    if is_active() {
        return Ok(());
    }
    let session = Session::new(options, started)?;
    TARGET.with(|t| t.set(session.hwnd.0 as isize));
    SESSION.with(|s| *s.borrow_mut() = Some(session));
    // First frame right away so the badge appears without waiting for a
    // timer tick or a mouse move.
    let first = with_session(Session::render);
    if let Some(Err(e)) = first {
        finish(PickerOutcome::Cancelled);
        return Err(e);
    }
    Ok(())
}

fn with_session<R>(f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSION.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

/// End the session: hooks, timer and window go away first, then the caller
/// is told the outcome.
fn finish(outcome: PickerOutcome) {
    let Some(mut session) = SESSION.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take()))
    else {
        return;
    };
    let on_finish = session.on_finish.take();
    drop(session);
    if let Some(f) = on_finish {
        f(outcome);
    }
}

// ---------------------------------------------------------------------------
// Hooks
// ---------------------------------------------------------------------------

extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && is_active() {
        match wparam.0 as u32 {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => return LRESULT(1),
            WM_LBUTTONUP => {
                post(WM_PICK, 0, 0);
                return LRESULT(1);
            }
            WM_RBUTTONUP => {
                post(WM_CANCEL, 0, 0);
                return LRESULT(1);
            }
            WM_MOUSEWHEEL => {
                // SAFETY: for WH_MOUSE_LL with code >= 0, lparam points to a
                // valid MSLLHOOKSTRUCT for the duration of the call.
                let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
                let delta = (info.mouseData >> 16) as u16 as i16;
                post(WM_ZOOM, usize::from(delta > 0), 0);
                return LRESULT(1);
            }
            WM_MOUSEMOVE if !MOVE_PENDING.with(|p| p.replace(true)) => post(WM_MOVED, 0, 0),
            _ => {}
        }
    }
    // SAFETY: forwarding the unmodified hook arguments.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && is_active() && matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        // SAFETY: for WH_KEYBOARD_LL with code >= 0, lparam points to a valid
        // KBDLLHOOKSTRUCT for the duration of the call.
        let vk = unsafe { (*(lparam.0 as *const KBDLLHOOKSTRUCT)).vkCode } as u16;
        let nudge = |dx: isize, dy: isize| post(WM_NUDGE, dx as usize, dy);
        let handled = match vk {
            v if v == VK_ESCAPE.0 => {
                post(WM_CANCEL, 0, 0);
                true
            }
            v if v == VK_RETURN.0 || v == VK_SPACE.0 => {
                post(WM_PICK, 0, 0);
                true
            }
            v if v == VK_LEFT.0 => {
                nudge(-1, 0);
                true
            }
            v if v == VK_RIGHT.0 => {
                nudge(1, 0);
                true
            }
            v if v == VK_UP.0 => {
                nudge(0, -1);
                true
            }
            v if v == VK_DOWN.0 => {
                nudge(0, 1);
                true
            }
            _ => false,
        };
        if handled {
            return LRESULT(1);
        }
    }
    // SAFETY: forwarding the unmodified hook arguments.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let render = |s: &mut Session| {
        if let Err(e) = s.render() {
            tracing::error!("color picker frame failed: {e}");
            post(WM_CANCEL, 0, 0);
        }
    };
    match msg {
        WM_PICK => {
            let color = with_session(Session::color_now);
            finish(color.map_or(PickerOutcome::Cancelled, PickerOutcome::Picked));
            LRESULT(0)
        }
        WM_CANCEL => {
            finish(PickerOutcome::Cancelled);
            LRESULT(0)
        }
        WM_ZOOM => {
            with_session(|s| {
                let zoom = if wparam.0 == 1 {
                    (s.zoom + 1).min(metrics::MAX_ZOOM)
                } else {
                    s.zoom.saturating_sub(1)
                };
                if zoom != s.zoom {
                    s.zoom = zoom;
                    render(s);
                }
            });
            LRESULT(0)
        }
        WM_MOVED => {
            MOVE_PENDING.with(|p| p.set(false));
            with_session(|s| {
                // The timer caps the rate; a move only renders early when a
                // whole frame interval has already passed.
                if s.last_frame.is_none_or(|t| t.elapsed() >= s.frame_interval) {
                    render(s);
                }
            });
            LRESULT(0)
        }
        WM_NUDGE => {
            let mut pt = POINT::default();
            // SAFETY: plain cursor query/move; failure only skips the nudge.
            unsafe {
                if GetCursorPos(&mut pt).is_ok() {
                    let _ = SetCursorPos(pt.x + wparam.0 as isize as i32, pt.y + lparam.0 as i32);
                }
            }
            with_session(render);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_ID => {
            with_session(render);
            LRESULT(0)
        }
        // The overlay sizes itself for the monitor under the cursor.
        WM_DPICHANGED => LRESULT(0),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ---------------------------------------------------------------------------
// GDI helpers
// ---------------------------------------------------------------------------

/// A memory DC with a selected top-down 32-bpp DIB section (also used by
/// the performance bar).
pub(crate) struct Surface {
    pub(crate) dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}

impl Surface {
    pub(crate) fn new(width: i32, height: i32) -> Result<Self> {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: a fresh memory DC and a DIB section described by `bmi`; on
        // success `bits` points to width*height*4 bytes owned by the section.
        // Everything created here is released in `Drop`, or right here when
        // a later step fails.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Err(PlatformError::Os("CreateCompatibleDC failed".into()));
            }
            let bitmap = match CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            {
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
            let old = SelectObject(dc, HGDIOBJ(bitmap.0));
            Ok(Self {
                dc,
                bitmap,
                old,
                bits: bits.cast(),
                width,
                height,
            })
        }
    }

    pub(crate) fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: `bits` points to width*height u32 owned by `bitmap`, which
        // lives as long as `self`; `&mut self` makes the slice exclusive. GDI
        // writes to it only during calls made through `&mut self` methods,
        // each followed by GdiFlush before the slice is used again.
        unsafe {
            std::slice::from_raw_parts_mut(self.bits, (self.width * self.height).max(0) as usize)
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: restoring the original bitmap, then deleting the objects
        // created in `new`.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

struct Fonts {
    dpi: u32,
    value: HFONT,
    name: HFONT,
}

impl Fonts {
    fn new(dpi: u32) -> Self {
        let make = |dip: i32, weight: i32| {
            // SAFETY: plain font creation with a static face name; the handle
            // is deleted in `Drop`.
            unsafe {
                CreateFontW(
                    -picker::scale(dip, dpi),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    0,
                    w!("Segoe UI"),
                )
            }
        };
        Self {
            dpi,
            value: make(15, 600),
            name: make(12, 400),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        // SAFETY: fonts created in `new` and not selected into any DC anymore
        // (every draw call restores the previous font).
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.value.0));
            let _ = DeleteObject(HGDIOBJ(self.name.0));
        }
    }
}

fn colorref(rgb: u32) -> COLORREF {
    let (r, g, b) = brand::rgb_parts(rgb);
    COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
}

/// Text extent of `text` in `font` (physical pixels).
fn measure(dc: HDC, font: HFONT, text: &str) -> (i32, i32) {
    if text.is_empty() {
        return (0, 0);
    }
    let mut buf: Vec<u16> = text.encode_utf16().collect();
    let mut rc = RECT::default();
    // SAFETY: valid memory DC and font; the previous font is restored.
    unsafe {
        let old = SelectObject(dc, HGDIOBJ(font.0));
        DrawTextW(
            dc,
            &mut buf,
            &mut rc,
            DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }
    (rc.right - rc.left, rc.bottom - rc.top)
}

pub(crate) fn system_uses_dark_theme() -> bool {
    let mut value: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: reading one DWORD into a u32 of matching size.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut value).cast()),
            Some(&mut size),
        )
    };
    r == ERROR_SUCCESS && value == 0
}

/// Display refresh interval of the primary display (fallback 60 Hz).
fn frame_interval() -> Duration {
    // SAFETY: screen DC obtained and released here.
    let hz = unsafe {
        let dc = GetDC(None);
        let hz = GetDeviceCaps(Some(dc), VREFRESH);
        ReleaseDC(None, dc);
        hz
    };
    let hz = if hz > 1 { hz as u64 } else { 60 };
    Duration::from_micros(1_000_000 / hz.clamp(30, 240))
}

fn monitor_at(pt: POINT) -> (Rect, u32) {
    // SAFETY: MonitorFromPoint with DEFAULTTONEAREST always returns a
    // monitor; the info struct carries its size as the API requires.
    unsafe {
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let rect = if GetMonitorInfoW(mon, &mut info).as_bool() {
            let r = info.rcMonitor;
            Rect {
                x: r.left,
                y: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            }
        } else {
            Rect {
                x: pt.x - 400,
                y: pt.y - 400,
                width: 800,
                height: 800,
            }
        };
        let (mut dx, mut dy) = (96u32, 96u32);
        let dpi = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() {
            dx
        } else {
            96
        };
        (rect, dpi)
    }
}

// ---------------------------------------------------------------------------
// Drawing into a premultiplied BGRA buffer
// ---------------------------------------------------------------------------

struct Canvas<'a> {
    px: &'a mut [u32],
    stride: i32,
    width: i32,
    height: i32,
}

/// Coverage (0..1) of pixel (x, y) by a rounded rectangle.
fn rrect_coverage(x: i32, y: i32, r: Rect, radius: f32) -> f32 {
    let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
    let hw = r.width as f32 / 2.0;
    let hh = r.height as f32 / 2.0;
    let rad = radius.min(hw).min(hh).max(0.0);
    let qx = (cx - (r.x as f32 + hw)).abs() - (hw - rad);
    let qy = (cy - (r.y as f32 + hh)).abs() - (hh - rad);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    let d = outside + qx.max(qy).min(0.0) - rad;
    (0.5 - d).clamp(0.0, 1.0)
}

fn blend(dst: u32, rgb: u32, a: f32) -> u32 {
    if a <= 0.0 {
        return dst;
    }
    let ia = 1.0 - a;
    let ch = |shift: u32, src: f32| {
        let d = ((dst >> shift) & 0xFF) as f32;
        ((src * a + d * ia).round() as u32).min(255) << shift
    };
    let (r, g, b) = brand::rgb_parts(rgb);
    ch(24, 255.0) | ch(16, f32::from(r)) | ch(8, f32::from(g)) | ch(0, f32::from(b))
}

impl Canvas<'_> {
    fn clear(&mut self) {
        for y in 0..self.height {
            let row = (y * self.stride) as usize;
            self.px[row..row + self.width as usize].fill(0);
        }
    }

    fn fill_rrect(&mut self, r: Rect, radius: f32, rgb: u32, alpha: f32) {
        let x0 = r.x.max(0);
        let y0 = r.y.max(0);
        let x1 = (r.x + r.width).min(self.width);
        let y1 = (r.y + r.height).min(self.height);
        for y in y0..y1 {
            for x in x0..x1 {
                let cov = rrect_coverage(x, y, r, radius) * alpha;
                let i = (y * self.stride + x) as usize;
                self.px[i] = blend(self.px[i], rgb, cov);
            }
        }
    }

    /// Mark a text area opaque again (GDI clears the alpha byte of pixels
    /// it touches). Only used on areas over an opaque background.
    fn make_opaque(&mut self, r: Rect) {
        for y in r.y.max(0)..(r.y + r.height).min(self.height) {
            for x in r.x.max(0)..(r.x + r.width).min(self.width) {
                let i = (y * self.stride + x) as usize;
                self.px[i] |= 0xFF00_0000;
            }
        }
    }
}

fn inset(r: Rect, by: i32) -> Rect {
    Rect {
        x: r.x + by,
        y: r.y + by,
        width: (r.width - 2 * by).max(0),
        height: (r.height - 2 * by).max(0),
    }
}

fn is_light(rgb: u32) -> bool {
    let (r, g, b) = brand::rgb_parts(rgb);
    299 * u32::from(r) + 587 * u32::from(g) + 114 * u32::from(b) > 140_000
}

// ---------------------------------------------------------------------------
// Session
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FrameKey {
    cursor: Point,
    zoom: u32,
    dpi: u32,
    pixels: u64,
}

struct Session {
    hwnd: HWND,
    mouse_hook: Option<HHOOK>,
    keyboard_hook: Option<HHOOK>,
    label: Box<dyn Fn(u32) -> PickerLabel>,
    on_finish: Option<Box<dyn FnOnce(PickerOutcome)>>,
    rtl: bool,
    palette: Palette,
    zoom: u32,
    rop: ROP_CODE,
    canvas: Option<Surface>,
    sample: Option<Surface>,
    fonts: Option<Fonts>,
    last_key: Option<FrameKey>,
    last_label: Option<(u32, PickerLabel)>,
    frame_interval: Duration,
    last_frame: Option<Instant>,
    started: Instant,
    shown: bool,
}

impl Session {
    fn new(options: PickerOptions, started: Instant) -> Result<Self> {
        // SAFETY: Win32 setup with 'static class/title strings and valid
        // `extern "system"` procedures. Every handle created is owned by the
        // returned session and released in its `Drop`.
        unsafe {
            // Physical pixels on every monitor, whatever the process default.
            let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hinstance = GetModuleHandleW(None).map_err(os_err)?;
            let class = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinstance.into(),
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            // Fails harmlessly when the class is already registered.
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT,
                CLASS_NAME,
                w!("Samtix color picker"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .map_err(os_err)?;
            // Without capture exclusion, plain SRCCOPY still skips layered
            // windows (ours included), only missing other layered windows.
            let rop = if SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_ok() {
                SRCCOPY | CAPTUREBLT
            } else {
                SRCCOPY
            };
            let mut session = Self {
                hwnd,
                mouse_hook: None,
                keyboard_hook: None,
                label: options.label,
                on_finish: Some(options.on_finish),
                rtl: options.rtl,
                palette: if system_uses_dark_theme() {
                    brand::DARK
                } else {
                    brand::LIGHT
                },
                zoom: 0,
                rop,
                canvas: None,
                sample: None,
                fonts: None,
                last_key: None,
                last_label: None,
                frame_interval: frame_interval(),
                last_frame: None,
                started,
                shown: false,
            };
            // From here on `Drop` cleans up whatever was created.
            session.mouse_hook = Some(
                SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(hinstance.into()), 0)
                    .map_err(os_err)?,
            );
            session.keyboard_hook = Some(
                SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(keyboard_proc),
                    Some(hinstance.into()),
                    0,
                )
                .map_err(os_err)?,
            );
            let ms = session.frame_interval.as_millis().max(1) as u32;
            if SetTimer(Some(hwnd), TIMER_ID, ms, None) == 0 {
                return Err(PlatformError::Os("SetTimer failed".into()));
            }
            Ok(session)
        }
    }

    /// Copy the `n`×`n` screen square centred on `c` (physical pixels) and
    /// return it as row-major `0xRRGGBB`.
    fn sample(&mut self, c: Point, n: i32) -> Result<Vec<u32>> {
        if self.sample.as_ref().is_none_or(|s| s.width < n) {
            self.sample = None;
            self.sample = Some(Surface::new(n, n)?);
        }
        let rop = self.rop;
        let s = self
            .sample
            .as_mut()
            .ok_or_else(|| PlatformError::Os("no sample surface".into()))?;
        let half = n / 2;
        // SAFETY: the screen DC is released right after the copy; the target
        // is our own memory DC with a DIB of at least n×n pixels. GdiFlush
        // completes the blit before the bits are read.
        unsafe {
            let screen = GetDC(None);
            let r = BitBlt(s.dc, 0, 0, n, n, Some(screen), c.x - half, c.y - half, rop);
            ReleaseDC(None, screen);
            r.map_err(os_err)?;
            let _ = GdiFlush();
        }
        let stride = s.width as usize;
        let px = s.pixels();
        let mut out = Vec::with_capacity((n * n) as usize);
        for y in 0..n as usize {
            out.extend(
                px[y * stride..y * stride + n as usize]
                    .iter()
                    .map(|p| p & 0x00FF_FFFF),
            );
        }
        Ok(out)
    }

    /// The color under the cursor right now (fresh sample, for the click).
    fn color_now(&mut self) -> u32 {
        let mut pt = POINT::default();
        // SAFETY: plain cursor query.
        let ok = unsafe { GetCursorPos(&mut pt) }.is_ok();
        let fallback = self.last_label.as_ref().map_or(0, |(c, _)| *c);
        if !ok {
            return fallback;
        }
        self.sample(Point { x: pt.x, y: pt.y }, 1)
            .ok()
            .and_then(|v| v.first().copied())
            .unwrap_or(fallback)
    }

    fn label_for(&mut self, color: u32) -> PickerLabel {
        match &self.last_label {
            Some((c, l)) if *c == color => l.clone(),
            _ => {
                let l = (self.label)(color);
                self.last_label = Some((color, l.clone()));
                l
            }
        }
    }

    fn render(&mut self) -> Result<()> {
        self.last_frame = Some(Instant::now());
        let mut pt = POINT::default();
        // SAFETY: plain cursor query.
        unsafe { GetCursorPos(&mut pt) }.map_err(os_err)?;
        let cursor = Point { x: pt.x, y: pt.y };
        let (monitor, dpi) = monitor_at(pt);
        let (n, cell) = if self.zoom > 0 {
            picker::loupe_grid(self.zoom, dpi)
        } else {
            (1, 1)
        };
        let pixels = self.sample(cursor, n)?;
        let center = (n / 2 * n + n / 2) as usize;
        let color = pixels.get(center).copied().unwrap_or(0);
        let key = FrameKey {
            cursor,
            zoom: self.zoom,
            dpi,
            pixels: fnv(&pixels),
        };
        if self.last_key == Some(key) {
            return Ok(());
        }
        let label = self.label_for(color);
        if self.fonts.as_ref().is_none_or(|f| f.dpi != dpi) {
            self.fonts = Some(Fonts::new(dpi));
        }
        let s = |v: i32| picker::scale(v, dpi);
        let Some(fonts) = self.fonts.as_ref() else {
            return Ok(());
        };
        let (value_font, name_font) = (fonts.value, fonts.name);

        // ---- layout --------------------------------------------------------
        let measure_dc = self
            .sample
            .as_ref()
            .map(|m| m.dc)
            .ok_or_else(|| PlatformError::Os("no measuring DC".into()))?;
        let value_size = measure(measure_dc, value_font, &label.value);
        let name = label.name.as_deref().filter(|n| !n.is_empty());
        let name_size = name.map_or((0, 0), |n| measure(measure_dc, name_font, n));
        let (pad_x, pad_y, gap, swatch) = (s(10), s(8), s(10), s(30));
        let line_gap = if name.is_some() { s(1) } else { 0 };
        let text_w = value_size.0.max(name_size.0);
        let text_h = value_size.1 + line_gap + name_size.1;
        let card_w = pad_x + swatch + gap + text_w + pad_x + s(4);
        let card_h = swatch.max(text_h) + 2 * pad_y;
        let border = s(2).max(1);
        let loupe = (self.zoom > 0).then_some(n * cell + 2 * border);
        let gap_out = if loupe.is_some() {
            s(metrics::LOUPE_GAP)
        } else {
            s(metrics::CURSOR_GAP)
        };
        let place = picker::place(cursor, (card_w, card_h), loupe, monitor, gap_out, self.rtl);
        let (ww, wh) = (place.window.width, place.window.height);

        if self
            .canvas
            .as_ref()
            .is_none_or(|c| c.width < ww || c.height < wh)
        {
            self.canvas = None;
            // Grow with headroom so small size changes don't reallocate.
            self.canvas = Some(Surface::new(ww + s(64), wh + s(32))?);
        }
        let surface = self
            .canvas
            .as_mut()
            .ok_or_else(|| PlatformError::Os("no canvas".into()))?;
        let pal = self.palette;
        let rtl = self.rtl;

        // ---- shapes --------------------------------------------------------
        let stride = surface.width;
        let mut canvas = Canvas {
            px: surface.pixels(),
            stride,
            width: ww,
            height: wh,
        };
        canvas.clear();
        let card = place.card;
        let one = s(1).max(1);
        canvas.fill_rrect(card, s(8) as f32, pal.border, 1.0);
        canvas.fill_rrect(inset(card, one), (s(8) - one) as f32, pal.surface_2, 1.0);
        let swatch_x = if rtl {
            card.x + card.width - pad_x - swatch
        } else {
            card.x + pad_x
        };
        let swatch_rect = Rect {
            x: swatch_x,
            y: card.y + (card.height - swatch) / 2,
            width: swatch,
            height: swatch,
        };
        canvas.fill_rrect(swatch_rect, s(6) as f32, pal.border, 1.0);
        canvas.fill_rrect(inset(swatch_rect, one), (s(6) - one) as f32, color, 1.0);

        if let Some(l) = place.loupe {
            draw_loupe(&mut canvas, l, border, n, cell, &pixels, pal.primary, s);
        }

        // ---- text ----------------------------------------------------------
        let text_x = if rtl {
            card.x + pad_x + s(4)
        } else {
            swatch_x + swatch + gap
        };
        let text_rect = Rect {
            x: text_x,
            y: card.y + (card.height - text_h) / 2,
            width: text_w,
            height: text_h,
        };
        let dc = surface.dc;
        let align = if rtl { DT_RIGHT } else { DT_LEFT };
        // SAFETY: drawing into our own memory DC; fonts are valid and the
        // previous font is restored. GdiFlush finishes GDI work before the
        // bits are touched again.
        unsafe {
            SetBkMode(dc, TRANSPARENT);
            let old = SelectObject(dc, HGDIOBJ(value_font.0));
            SetTextColor(dc, colorref(pal.text));
            let mut rc = RECT {
                left: text_rect.x,
                top: text_rect.y,
                right: text_rect.x + text_rect.width,
                bottom: text_rect.y + value_size.1,
            };
            let mut buf: Vec<u16> = label.value.encode_utf16().collect();
            DrawTextW(
                dc,
                &mut buf,
                &mut rc,
                align | DT_TOP | DT_SINGLELINE | DT_NOPREFIX,
            );
            if let Some(name) = name {
                SelectObject(dc, HGDIOBJ(name_font.0));
                SetTextColor(dc, colorref(pal.text_muted));
                let mut rc = RECT {
                    left: text_rect.x,
                    top: text_rect.y + value_size.1 + line_gap,
                    right: text_rect.x + text_rect.width,
                    bottom: text_rect.y + text_h,
                };
                let mut buf: Vec<u16> = name.encode_utf16().collect();
                let dir = if rtl {
                    DT_RTLREADING
                } else {
                    Default::default()
                };
                DrawTextW(
                    dc,
                    &mut buf,
                    &mut rc,
                    align | dir | DT_TOP | DT_SINGLELINE | DT_NOPREFIX,
                );
            }
            SelectObject(dc, old);
            let _ = GdiFlush();
        }
        let mut canvas = Canvas {
            px: surface.pixels(),
            stride,
            width: ww,
            height: wh,
        };
        canvas.make_opaque(text_rect);

        // ---- present -------------------------------------------------------
        let dst = POINT {
            x: place.window.x,
            y: place.window.y,
        };
        let size = SIZE { cx: ww, cy: wh };
        let src = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: our own layered window and memory DC; all pointers refer to
        // locals that outlive the call.
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&dst),
                Some(&size),
                Some(surface.dc),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .map_err(os_err)?;
            if !self.shown {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }
        if !self.shown {
            self.shown = true;
            tracing::info!(
                latency_us = self.started.elapsed().as_micros() as u64,
                dpi,
                "color picker visible"
            );
        }
        self.last_key = Some(key);
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_loupe(
    canvas: &mut Canvas<'_>,
    l: Rect,
    border: i32,
    n: i32,
    cell: i32,
    pixels: &[u32],
    frame: u32,
    s: impl Fn(i32) -> i32,
) {
    let radius = s(10) as f32;
    canvas.fill_rrect(l, radius, frame, 1.0);
    let inner = inset(l, border);
    let inner_radius = (radius - border as f32).max(0.0);
    let grid = cell >= picker::scale(metrics::GRID_MIN_CELL, 96).max(8);
    let mid = n / 2;
    for y in inner.y.max(0)..(inner.y + inner.height).min(canvas.height) {
        for x in inner.x.max(0)..(inner.x + inner.width).min(canvas.width) {
            let cov = rrect_coverage(x, y, inner, inner_radius);
            if cov <= 0.0 {
                continue;
            }
            let (lx, ly) = (x - inner.x, y - inner.y);
            let (cx, cy) = ((lx / cell).min(n - 1), (ly / cell).min(n - 1));
            let rgb = pixels.get((cy * n + cx) as usize).copied().unwrap_or(0);
            let i = (y * canvas.stride + x) as usize;
            let mut px = blend(canvas.px[i], rgb, cov);
            if grid && (lx % cell == 0 || ly % cell == 0) {
                let line = if is_light(rgb) { 0x000000 } else { 0xFFFFFF };
                px = blend(px, line, 0.18 * cov);
            }
            canvas.px[i] = px;
        }
    }
    // Frame the cursor pixel in a color that contrasts with it.
    let center = pixels.get((mid * n + mid) as usize).copied().unwrap_or(0);
    let ring = if is_light(center) { 0x000000 } else { 0xFFFFFF };
    let t = s(2).max(1);
    let c = Rect {
        x: inner.x + mid * cell - t,
        y: inner.y + mid * cell - t,
        width: cell + 2 * t,
        height: cell + 2 * t,
    };
    for (x, y, w, h) in [
        (c.x, c.y, c.width, t),
        (c.x, c.y + c.height - t, c.width, t),
        (c.x, c.y, t, c.height),
        (c.x + c.width - t, c.y, t, c.height),
    ] {
        canvas.fill_rrect(
            Rect {
                x,
                y,
                width: w,
                height: h,
            },
            0.0,
            ring,
            1.0,
        );
    }
}

fn fnv(v: &[u32]) -> u64 {
    v.iter().fold(0xcbf2_9ce4_8422_2325, |h, p| {
        (h ^ u64::from(*p)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Drop for Session {
    fn drop(&mut self) {
        TARGET.with(|t| t.set(0));
        MOVE_PENDING.with(|p| p.set(false));
        // SAFETY: releasing exactly the hooks, timer and window this session
        // created, on the thread that created them.
        unsafe {
            if let Some(h) = self.mouse_hook.take() {
                let _ = UnhookWindowsHookEx(h);
            }
            if let Some(h) = self.keyboard_hook.take() {
                let _ = UnhookWindowsHookEx(h);
            }
            let _ = KillTimer(Some(self.hwnd), TIMER_ID);
            let _ = DestroyWindow(self.hwnd);
        }
        tracing::debug!("color picker closed");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_of_rounded_rect() {
        let r = Rect {
            x: 0,
            y: 0,
            width: 20,
            height: 10,
        };
        assert_eq!(rrect_coverage(10, 5, r, 4.0), 1.0);
        assert_eq!(rrect_coverage(0, 0, r, 4.0), 0.0, "rounded corner is cut");
        assert_eq!(rrect_coverage(0, 0, r, 0.0), 1.0, "square corner");
        assert_eq!(rrect_coverage(25, 5, r, 4.0), 0.0);
    }

    #[test]
    fn premultiplied_blend() {
        assert_eq!(blend(0, 0xFF0000, 1.0), 0xFFFF_0000);
        assert_eq!(blend(0x1234_5678, 0xFF0000, 0.0), 0x1234_5678);
        let half = blend(0, 0xFFFFFF, 0.5);
        assert_eq!(half >> 24, 128);
        assert_eq!(half & 0xFF, 128, "color premultiplied by alpha");
    }

    #[test]
    fn contrast_choice() {
        assert!(is_light(0xFFFFFF));
        assert!(!is_light(0x000000));
        assert!(!is_light(0x8A1538));
    }

    /// End-to-end on a real desktop: the overlay must not see itself, and
    /// must appear fast. Ignored by default (needs an interactive session);
    /// run with `cargo test -p samtix-platform -- --ignored picker_live`.
    #[test]
    #[ignore = "needs an interactive desktop"]
    fn picker_live() {
        let start = Instant::now();
        let shown = std::rc::Rc::new(Cell::new(0u32));
        let s2 = std::rc::Rc::clone(&shown);
        crate::picker::start(PickerOptions {
            label: Box::new(move |c| {
                s2.set(s2.get() + 1);
                PickerLabel {
                    value: format!("#{c:06X}"),
                    name: Some("اختبار".into()),
                }
            }),
            on_finish: Box::new(|_| {}),
            rtl: true,
        })
        .expect("start");
        let elapsed = start.elapsed();
        assert!(is_active());
        assert!(shown.get() >= 1, "label computed for the first frame");
        assert!(elapsed < Duration::from_millis(100), "{elapsed:?}");
        // Sample a point covered by the badge, with the overlay shown and
        // hidden: both samples must match (the overlay is never captured).
        let hwnd = with_session(|s| s.hwnd).expect("session");
        let mut pt = POINT::default();
        // SAFETY: plain cursor query.
        unsafe { GetCursorPos(&mut pt) }.expect("cursor");
        let p = Point {
            x: pt.x + 40,
            y: pt.y + 35,
        };
        let shown_px = with_session(|s| s.sample(p, 1))
            .expect("session")
            .expect("sample");
        // SAFETY: hiding our own overlay window.
        let _ = unsafe { ShowWindow(hwnd, ::windows::Win32::UI::WindowsAndMessaging::SW_HIDE) };
        std::thread::sleep(Duration::from_millis(150));
        let hidden_px = with_session(|s| s.sample(p, 1))
            .expect("session")
            .expect("sample");
        assert_eq!(shown_px, hidden_px, "overlay leaked into its own sample");
        finish(PickerOutcome::Cancelled);
        assert!(!is_active());
        println!("first frame after {elapsed:?}");
    }
}
