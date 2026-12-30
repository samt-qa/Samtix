//! The performance bar's native window (see [`crate::perf_bar`]).
//!
//! A layered, topmost, never-activated tool window on its own thread with
//! its own message loop. A `SetTimer` at the refresh interval samples the
//! PDH counters on that thread and repaints: shapes and icons are drawn by
//! [`crate::perf_bar::raster`] into a premultiplied DIB, text by GDI, and
//! the result goes to the screen with `UpdateLayeredWindow`. Hiding the bar
//! ends the thread, so a hidden bar costs nothing.
//!
//! Control functions ([`show`], [`hide`], ...) may be called from any
//! thread; they hand the configuration over and post a message.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;

use ::windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use ::windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateFontW, DEFAULT_CHARSET, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_LEFT,
    DT_NOCLIP, DT_NOPREFIX, DT_RIGHT, DT_RTLREADING, DT_SINGLELINE, DT_VCENTER, DeleteDC,
    DeleteObject, DrawTextW, GdiFlush, GetMonitorInfoW, HDC, HFONT, HGDIOBJ,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromRect, OUT_DEFAULT_PRECIS,
    SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::Controls::{
    ICC_BAR_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, NMHDR, NMTTDISPINFOW,
    TOOLTIPS_CLASSW, TTF_RTLREADING, TTF_SUBCLASS, TTM_ADDTOOLW, TTM_DELTOOLW, TTN_GETDISPINFOW,
    TTS_ALWAYSTIP, TTS_NOPREFIX, TTTOOLINFOW, WM_MOUSELEAVE,
};
use ::windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, GetDpiForWindow,
    MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext,
};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWL_EXSTYLE,
    GetCursorPos, GetMessageW, GetWindowLongPtrW, IDC_ARROW, KillTimer, LoadCursorW, MA_NOACTIVATE,
    MSG, PostMessageW, PostQuitMessage, RegisterClassW, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SendMessageW, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow,
    WINDOW_STYLE, WM_APP, WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NOTIFY, WM_SETTINGCHANGE,
    WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use ::windows::core::{PCWSTR, PWSTR, w};
use samtix_core::i18n::Localizer;

use super::color_picker::{Surface, system_uses_dark_theme};
use super::{copy_wide, os_err};
use crate::perf::{Sample, Sampler};
use crate::perf_bar::layout::{Font, Layout, layout, px};
use crate::perf_bar::raster::{Canvas, Icon, RectF};
use crate::perf_bar::{
    BarConfig, ItemView, Metric, clamp_into, load_position, palette, save_position, starts_rtl,
    top_center, views,
};
use crate::{PlatformError, Rect, Result};

const CLASS_NAME: PCWSTR = w!("SamtixPerfBar");
/// The configuration in [`Shared`] changed.
const WM_APP_CONFIG: u32 = WM_APP + 70;
const TIMER_ID: usize = 1;
/// Tooltip id of the close button (readings use their index).
const CLOSE_TOOL: usize = 1000;
/// Movement (pixels) before a press becomes a drag.
const DRAG_SLOP: i32 = 2;

// ---------------------------------------------------------------------------
// Control (any thread)
// ---------------------------------------------------------------------------

struct Shared {
    config: Mutex<BarConfig>,
    /// The window exists (cleared when it is destroyed).
    alive: AtomicBool,
    hwnd: AtomicIsize,
}

struct Control {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

static CONTROL: Mutex<Option<Control>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn post(shared: &Shared, msg: u32) {
    let h = shared.hwnd.load(Ordering::SeqCst);
    if h != 0 {
        // SAFETY: posting to the bar's window; a stale handle only makes
        // the call fail.
        let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(0), LPARAM(0)) };
    }
}

fn join(mut c: Control) {
    if let Some(t) = c.thread.take() {
        let _ = t.join();
    }
}

/// Show the bar, or apply `cfg` to it when it is already shown.
pub fn show(cfg: BarConfig) -> Result<()> {
    let mut ctl = lock(&CONTROL);
    if let Some(c) = ctl
        .as_ref()
        .filter(|c| c.shared.alive.load(Ordering::SeqCst))
    {
        *lock(&c.shared.config) = cfg;
        post(&c.shared, WM_APP_CONFIG);
        return Ok(());
    }
    // Closed with its own button: collect the finished thread.
    if let Some(old) = ctl.take() {
        join(old);
    }
    let shared = Arc::new(Shared {
        config: Mutex::new(cfg),
        alive: AtomicBool::new(true),
        hwnd: AtomicIsize::new(0),
    });
    let (tx, rx) = mpsc::channel();
    let for_thread = Arc::clone(&shared);
    let thread = std::thread::Builder::new()
        .name("samtix-perf-bar".into())
        .spawn(move || run(for_thread, tx))?;
    match rx.recv() {
        Ok(Ok(())) => {
            *ctl = Some(Control {
                shared,
                thread: Some(thread),
            });
            Ok(())
        }
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            let _ = thread.join();
            Err(PlatformError::Os("performance bar thread ended".into()))
        }
    }
}

/// Close the bar (and end its thread). Does nothing when it is hidden.
pub fn hide() {
    let taken = lock(&CONTROL).take();
    if let Some(c) = taken {
        if c.shared.alive.load(Ordering::SeqCst) {
            post(&c.shared, WM_CLOSE);
        }
        join(c);
    }
}

pub fn is_shown() -> bool {
    lock(&CONTROL)
        .as_ref()
        .is_some_and(|c| c.shared.alive.load(Ordering::SeqCst))
}

/// Show the bar when it is hidden, hide it when it is shown. Returns
/// whether it is shown now.
pub fn toggle(cfg: BarConfig) -> Result<bool> {
    if is_shown() {
        hide();
        Ok(false)
    } else {
        show(cfg).map(|()| true)
    }
}

/// Apply new settings to the bar when it is shown.
pub fn update(cfg: BarConfig) {
    let ctl = lock(&CONTROL);
    if let Some(c) = ctl
        .as_ref()
        .filter(|c| c.shared.alive.load(Ordering::SeqCst))
    {
        *lock(&c.shared.config) = cfg;
        post(&c.shared, WM_APP_CONFIG);
    }
}

// ---------------------------------------------------------------------------
// The bar thread
// ---------------------------------------------------------------------------

thread_local! {
    static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
}

/// Run `f` on the bar of this thread. `None` when there is none or it is
/// already borrowed (a message sent while the bar is busy, for example by
/// `SetWindowPos`; such messages are left to `DefWindowProc`).
fn with_bar<R>(f: impl FnOnce(&mut Bar) -> R) -> Option<R> {
    BAR.with(|b| {
        let mut b = b.try_borrow_mut().ok()?;
        b.as_mut().map(f)
    })
}

fn run(shared: Arc<Shared>, ready: mpsc::Sender<Result<()>>) {
    // SAFETY: per-thread setting, before any window of this thread exists.
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let cfg = lock(&shared.config).clone();
    let hwnd = match create_window(cfg.click_through) {
        Ok(h) => h,
        Err(e) => {
            shared.alive.store(false, Ordering::SeqCst);
            let _ = ready.send(Err(e));
            return;
        }
    };
    shared.hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
    let _ = ready.send(Ok(()));
    let bar = Bar::new(hwnd, cfg, Arc::clone(&shared));
    BAR.with(|b| *b.borrow_mut() = Some(bar));
    with_bar(Bar::start);
    let mut msg = MSG::default();
    // SAFETY: the standard message loop of this thread's windows.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    BAR.with(|b| drop(b.borrow_mut().take()));
    shared.hwnd.store(0, Ordering::SeqCst);
    shared.alive.store(false, Ordering::SeqCst);
}

fn create_window(click_through: bool) -> Result<HWND> {
    // SAFETY: class registration (repeated registrations fail harmlessly)
    // and creation of our own popup with a static class name.
    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(os_err)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            lpszClassName: CLASS_NAME,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let mut ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED;
        if click_through {
            ex |= WS_EX_TRANSPARENT;
        }
        CreateWindowExW(
            ex,
            CLASS_NAME,
            w!("Samtix"),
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
        .map_err(os_err)
    }
}

fn colorref(rgb: u32) -> COLORREF {
    COLORREF(((rgb >> 16) & 0xFF) | (rgb & 0xFF00) | ((rgb & 0xFF) << 16))
}

fn rect(r: Rect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.x + r.width,
        bottom: r.y + r.height,
    }
}

fn cursor() -> POINT {
    let mut pt = POINT::default();
    // SAFETY: plain cursor query into a local.
    let _ = unsafe { GetCursorPos(&mut pt) };
    pt
}

fn monitor_info(
    mon: ::windows::Win32::Graphics::Gdi::HMONITOR,
    fallback: (i32, i32),
) -> (Rect, u32) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a monitor handle from MonitorFrom*; out values are locals.
    unsafe {
        let work = if GetMonitorInfoW(mon, &mut info).as_bool() {
            let r = info.rcWork;
            Rect {
                x: r.left,
                y: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            }
        } else {
            Rect {
                x: fallback.0 - 400,
                y: fallback.1 - 300,
                width: 800,
                height: 600,
            }
        };
        let (mut dx, mut dy) = (96u32, 96u32);
        let dpi = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() {
            dx
        } else {
            96
        };
        (work, dpi)
    }
}

/// Work area and DPI of the monitor nearest to `pt`.
fn work_area_at(pt: POINT) -> (Rect, u32) {
    // SAFETY: DEFAULTTONEAREST always returns a monitor.
    let mon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    monitor_info(mon, (pt.x, pt.y))
}

/// Work area of the monitor that holds most of `r`.
fn work_area_of(r: Rect) -> Rect {
    let rc = rect(r);
    // SAFETY: DEFAULTTONEAREST always returns a monitor; `rc` is a local.
    let mon = unsafe { MonitorFromRect(&rc, MONITOR_DEFAULTTONEAREST) };
    monitor_info(mon, (r.x, r.y)).0
}

/// GDI fonts and a memory DC to measure with, for one DPI.
struct Gdi {
    dpi: u32,
    dc: HDC,
    value: HFONT,
    label: HFONT,
    body: HFONT,
}

impl Gdi {
    fn new(dpi: u32) -> Self {
        let make = |font: Font, weight: i32, face: PCWSTR| {
            // SAFETY: plain font creation with a static face name; deleted
            // in `Drop`.
            unsafe {
                CreateFontW(
                    -px(font.size() as f32, dpi),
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
                    face,
                )
            }
        };
        Self {
            dpi,
            // SAFETY: a memory DC compatible with the screen, deleted in Drop.
            dc: unsafe { CreateCompatibleDC(None) },
            value: make(Font::Value, 600, w!("Segoe UI Semibold")),
            label: make(Font::Label, 400, w!("Segoe UI")),
            body: make(Font::Body, 400, w!("Segoe UI")),
        }
    }

    fn font(&self, f: Font) -> HFONT {
        match f {
            Font::Value => self.value,
            Font::Label => self.label,
            Font::Body => self.body,
        }
    }

    /// Width and line height of `text` in `font`.
    fn measure(&self, font: Font, text: &str) -> (i32, i32) {
        let sample = if text.is_empty() { "Ag" } else { text };
        let mut buf: Vec<u16> = sample.encode_utf16().collect();
        let mut rc = RECT::default();
        // SAFETY: our memory DC and font; the previous font is restored.
        unsafe {
            let old = SelectObject(self.dc, HGDIOBJ(self.font(font).0));
            DrawTextW(
                self.dc,
                &mut buf,
                &mut rc,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(self.dc, old);
        }
        let w = if text.is_empty() {
            0
        } else {
            rc.right - rc.left
        };
        (w, rc.bottom - rc.top)
    }
}

impl Drop for Gdi {
    fn drop(&mut self) {
        // SAFETY: objects created in `new`; none is selected into a DC
        // anymore (every use restores the previous font).
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.value.0));
            let _ = DeleteObject(HGDIOBJ(self.label.0));
            let _ = DeleteObject(HGDIOBJ(self.body.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

struct Drag {
    cursor: POINT,
    origin: (i32, i32),
    moved: bool,
}

/// What a frame depends on; an identical frame is not drawn again.
#[derive(PartialEq)]
struct FrameKey {
    views: Vec<ItemView>,
    layout: Layout,
    close: Option<bool>,
    dark: bool,
}

struct Bar {
    hwnd: HWND,
    shared: Arc<Shared>,
    cfg: BarConfig,
    loc: Localizer,
    sampler: Option<Sampler>,
    sample: Option<Sample>,
    views: Vec<ItemView>,
    dark: bool,
    gdi: Gdi,
    layout: Layout,
    /// Window top-left, physical pixels.
    pos: (i32, i32),
    hover: bool,
    hover_close: bool,
    pressed_close: bool,
    drag: Option<Drag>,
    surface: Option<(Surface, (i32, i32))>,
    mask: Vec<f32>,
    tooltip: Option<HWND>,
    tool_rects: Vec<Rect>,
    last: Option<FrameKey>,
}

fn icon_for(m: Metric) -> Icon {
    match m {
        Metric::Cpu => Icon::Cpu,
        Metric::Memory => Icon::Memory,
        Metric::Network => Icon::Network,
        Metric::Gpu => Icon::Gpu,
        Metric::GpuTemp => Icon::GpuTemp,
        Metric::Disk => Icon::Disk,
        Metric::DiskTemp => Icon::DiskTemp,
    }
}

fn create_tooltip(owner: HWND) -> Option<HWND> {
    let icc = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES,
    };
    // SAFETY: registers the common control classes (idempotent), then a
    // tooltip window owned by the bar; it is destroyed with its owner.
    unsafe {
        let _ = InitCommonControlsEx(&icc);
        let hinstance = GetModuleHandleW(None).ok()?;
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            TOOLTIPS_CLASSW,
            PCWSTR::null(),
            WINDOW_STYLE(WS_POPUP.0 | TTS_ALWAYSTIP | TTS_NOPREFIX),
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            Some(owner),
            None,
            Some(hinstance.into()),
            None,
        )
        .ok()
    }
}

impl Bar {
    fn new(hwnd: HWND, cfg: BarConfig, shared: Arc<Shared>) -> Self {
        let loc = Localizer::new(&cfg.language);
        let gdi = Gdi::new(96);
        let views = views(None, &cfg, &loc);
        let layout = layout(
            &views,
            cfg.labels,
            &loc.t("pb-nothing"),
            cfg.rtl(),
            96,
            &mut |f, t| gdi.measure(f, t),
        );
        Self {
            hwnd,
            shared,
            loc,
            sampler: None,
            sample: None,
            views,
            dark: system_uses_dark_theme(),
            gdi,
            layout,
            pos: (0, 0),
            hover: false,
            hover_close: false,
            pressed_close: false,
            drag: None,
            surface: None,
            mask: Vec::new(),
            tooltip: create_tooltip(hwnd),
            tool_rects: Vec::new(),
            last: None,
            cfg,
        }
    }

    /// Place, paint and show the window, then start sampling.
    fn start(&mut self) {
        let saved = load_position(&self.cfg.state_dir);
        let probe = saved.map_or_else(cursor, |(x, y)| POINT {
            x: x + 40,
            y: y + 10,
        });
        let (work, dpi) = work_area_at(probe);
        self.gdi = Gdi::new(dpi);
        self.relayout();
        let size = self.layout.size();
        self.pos = match saved {
            Some(p) => clamp_into(p, size, work),
            None => top_center(size, work, dpi),
        };
        self.render();
        // SAFETY: our own window; shown without activation.
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        self.sampler = self.new_sampler();
        if let Some(s) = self.sampler.as_mut() {
            // Memory is there at once; rates follow on the first tick.
            self.sample = Some(s.sample());
            self.refresh();
        }
        self.set_timer();
        tracing::info!(dpi, "performance bar shown");
    }

    fn new_sampler(&self) -> Option<Sampler> {
        match Sampler::with(self.cfg.counters()) {
            Ok(s) => Some(s),
            Err(e) => {
                tracing::error!("performance bar: counters unavailable: {e}");
                None
            }
        }
    }

    fn set_timer(&self) {
        let ms = self.cfg.refresh().as_millis() as u32;
        // SAFETY: a timer on our own window; the same id replaces it.
        unsafe {
            SetTimer(Some(self.hwnd), TIMER_ID, ms, None);
        }
    }

    fn tick(&mut self) {
        if let Some(s) = self.sampler.as_mut() {
            self.sample = Some(s.sample());
        }
        self.refresh();
    }

    /// Recompute the texts and the layout.
    fn relayout(&mut self) {
        self.views = views(self.sample.as_ref(), &self.cfg, &self.loc);
        let gdi = &self.gdi;
        self.layout = layout(
            &self.views,
            self.cfg.labels,
            &self.loc.t("pb-nothing"),
            self.cfg.rtl(),
            gdi.dpi,
            &mut |f, t| gdi.measure(f, t),
        );
    }

    /// New texts → layout → (size change: keep the inline-start edge and
    /// stay on screen) → paint.
    fn refresh(&mut self) {
        let old = self.layout.size();
        self.relayout();
        let new = self.layout.size();
        if new != old {
            if self.cfg.rtl() {
                self.pos.0 += old.0 - new.0;
            }
            self.pos = self.clamped(self.pos);
        }
        self.sync_tools();
        self.render();
    }

    fn clamped(&self, pos: (i32, i32)) -> (i32, i32) {
        let (w, h) = self.layout.size();
        let area = work_area_of(Rect {
            x: pos.0,
            y: pos.1,
            width: w,
            height: h,
        });
        clamp_into(pos, (w, h), area)
    }

    fn move_to(&mut self, pos: (i32, i32)) {
        self.pos = pos;
        // SAFETY: moving our own window without activating it.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                None,
                pos.0,
                pos.1,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    fn keep_on_screen(&mut self) {
        let p = self.clamped(self.pos);
        if p != self.pos {
            self.move_to(p);
        }
    }

    fn save_position(&self) {
        if let Err(e) = save_position(&self.cfg.state_dir, self.pos) {
            tracing::warn!("performance bar: cannot save the position: {e}");
        }
    }

    fn set_dpi(&mut self, dpi: u32) {
        if dpi != self.gdi.dpi && dpi > 0 {
            self.gdi = Gdi::new(dpi);
            self.refresh();
        }
    }

    fn reload_config(&mut self) {
        let new = lock(&self.shared.config).clone();
        if new == self.cfg {
            return;
        }
        let old = std::mem::replace(&mut self.cfg, new);
        if old.counters() != self.cfg.counters() {
            self.sampler = self.new_sampler();
        }
        if old.language != self.cfg.language {
            self.loc = Localizer::new(&self.cfg.language);
            // Tooltip reading direction changes with the language.
            self.tool_rects.clear();
        }
        if old.refresh() != self.cfg.refresh() {
            self.set_timer();
        }
        if old.click_through != self.cfg.click_through {
            self.set_click_through(self.cfg.click_through);
        }
        self.refresh();
    }

    fn set_click_through(&mut self, on: bool) {
        // SAFETY: reading and changing the extended style of our own window.
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let flag = WS_EX_TRANSPARENT.0 as isize;
            let ex = if on { ex | flag } else { ex & !flag };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
            let _ = SetWindowPos(
                self.hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        if on {
            self.hover = false;
            self.hover_close = false;
            self.pressed_close = false;
            self.drag = None;
        }
    }

    // ----- tooltips -----------------------------------------------------

    fn tool(&self, id: usize, r: Rect) -> TTTOOLINFOW {
        let mut flags = TTF_SUBCLASS;
        if self.cfg.rtl() {
            flags |= TTF_RTLREADING;
        }
        TTTOOLINFOW {
            // Without `lpReserved`: understood by every comctl32 version.
            cbSize: (size_of::<TTTOOLINFOW>() - size_of::<*mut core::ffi::c_void>()) as u32,
            uFlags: flags,
            hwnd: self.hwnd,
            uId: id,
            rect: rect(r),
            // LPSTR_TEXTCALLBACKW: the text is asked for when shown.
            lpszText: PWSTR(usize::MAX as *mut u16),
            ..Default::default()
        }
    }

    /// Re-register the tooltip areas when they moved.
    fn sync_tools(&mut self) {
        let Some(tt) = self.tooltip else { return };
        let mut want: Vec<Rect> = vec![self.layout.close];
        want.extend(self.layout.items.iter().map(|i| i.cell));
        if want == self.tool_rects {
            return;
        }
        let ids = |n: usize| (0..n).map(|i| if i == 0 { CLOSE_TOOL } else { i - 1 });
        for (id, r) in ids(self.tool_rects.len()).zip(self.tool_rects.clone()) {
            let ti = self.tool(id, r);
            // SAFETY: `ti` outlives the synchronous call.
            unsafe {
                SendMessageW(
                    tt,
                    TTM_DELTOOLW,
                    None,
                    Some(LPARAM(std::ptr::from_ref(&ti) as isize)),
                );
            }
        }
        // The close button first, so it wins where it overlaps a reading.
        for (id, &r) in ids(want.len()).zip(&want) {
            let ti = self.tool(id, r);
            // SAFETY: `ti` outlives the synchronous call.
            unsafe {
                SendMessageW(
                    tt,
                    TTM_ADDTOOLW,
                    None,
                    Some(LPARAM(std::ptr::from_ref(&ti) as isize)),
                );
            }
        }
        self.tool_rects = want;
    }

    fn tooltip_text(&self, id: usize) -> String {
        if id == CLOSE_TOOL {
            return self.loc.t("pb-close");
        }
        self.views
            .get(id)
            .map(|v| v.tip.clone())
            .unwrap_or_default()
    }

    // ----- mouse ----------------------------------------------------------

    fn mouse_move(&mut self, x: i32, y: i32) {
        if self.cfg.click_through {
            return;
        }
        if let Some(d) = self.drag.as_mut() {
            let c = cursor();
            let (dx, dy) = (c.x - d.cursor.x, c.y - d.cursor.y);
            if !d.moved && dx.abs() < DRAG_SLOP && dy.abs() < DRAG_SLOP {
                return;
            }
            d.moved = true;
            let to = (d.origin.0 + dx, d.origin.1 + dy);
            self.move_to(to);
            // WM_DPICHANGED is sent during the move, while the bar is busy.
            // SAFETY: plain query on our own window.
            let dpi = unsafe { GetDpiForWindow(self.hwnd) };
            self.set_dpi(dpi);
            return;
        }
        if !self.hover {
            self.hover = true;
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: `tme` is a local describing our own window.
            let _ = unsafe { TrackMouseEvent(&mut tme) };
        }
        self.hover_close = self.layout.on_close(x, y);
        self.render();
    }

    fn mouse_leave(&mut self) {
        self.hover = false;
        self.hover_close = false;
        self.render();
    }

    fn mouse_down(&mut self, x: i32, y: i32) {
        if self.cfg.click_through {
            return;
        }
        if self.hover && self.layout.on_close(x, y) {
            self.pressed_close = true;
        } else {
            self.drag = Some(Drag {
                cursor: cursor(),
                origin: self.pos,
                moved: false,
            });
        }
        // SAFETY: capturing the mouse for our own window.
        unsafe {
            SetCapture(self.hwnd);
        }
    }

    /// Returns whether the close button was clicked.
    fn mouse_up(&mut self, x: i32, y: i32) -> bool {
        let drag = self.drag.take();
        let pressed = std::mem::take(&mut self.pressed_close);
        // SAFETY: releasing our own capture.
        let _ = unsafe { ReleaseCapture() };
        if let Some(d) = drag
            && d.moved
        {
            self.end_drag();
        }
        pressed && self.layout.on_close(x, y)
    }

    fn end_drag(&mut self) {
        // SAFETY: plain query on our own window.
        let dpi = unsafe { GetDpiForWindow(self.hwnd) };
        self.set_dpi(dpi);
        self.keep_on_screen();
        self.save_position();
    }

    fn capture_lost(&mut self) {
        self.pressed_close = false;
        if let Some(d) = self.drag.take()
            && d.moved
        {
            self.end_drag();
        }
    }

    fn theme_changed(&mut self) {
        let dark = system_uses_dark_theme();
        if dark != self.dark {
            self.dark = dark;
            self.render();
        }
    }

    // ----- painting -------------------------------------------------------

    fn render(&mut self) {
        let show_close = self.hover && !self.cfg.click_through;
        let key = FrameKey {
            views: self.views.clone(),
            layout: self.layout.clone(),
            close: show_close.then_some(self.hover_close),
            dark: self.dark,
        };
        if self.last.as_ref() == Some(&key) {
            // Same picture; only the position may have changed.
            return;
        }
        if let Err(e) = self.paint(key.close) {
            tracing::warn!("performance bar: paint failed: {e}");
            return;
        }
        self.last = Some(key);
    }

    /// Draw the frame into the DIB (premultiplied BGRA).
    fn draw(&mut self, close: Option<bool>) -> Result<()> {
        let l = &self.layout;
        let (w, h) = l.size();
        if self.surface.as_ref().is_none_or(|(_, s)| *s != (w, h)) {
            self.surface = Some((Surface::new(w, h)?, (w, h)));
        }
        let Some((surface, _)) = self.surface.as_mut() else {
            return Ok(());
        };
        let n = (w * h) as usize;
        self.mask.resize(n, 0.0);
        let pal = palette(self.dark);
        let bar = RectF::from(l.bar);

        // Shapes and icons.
        {
            let Some(mut c) = Canvas::new(surface.pixels(), &mut self.mask, w, h) else {
                return Ok(());
            };
            c.clear(pal.bg);
            c.fill_rrect(bar, l.radius, pal.bg, Some(pal.bg_alpha));
            c.border_rrect(bar, l.radius, l.border, pal.border);
            for (item, view) in l.items.iter().zip(&self.views) {
                if let Some(s) = item.separator {
                    c.fill_rect(s, pal.border);
                }
                c.icon(icon_for(view.metric), item.icon, pal.icon);
            }
        }

        // Text, with GDI on the same pixels.
        let dc = surface.dc;
        let draw = |font: Font, text: &str, r: Rect, rgb: u32, flags: DRAW_TEXT_FORMAT| {
            if text.is_empty() {
                return;
            }
            let mut buf: Vec<u16> = text.encode_utf16().collect();
            let mut rc = rect(r);
            // SAFETY: our memory DC with the DIB selected; the previous font
            // is restored.
            unsafe {
                let old = SelectObject(dc, HGDIOBJ(self.gdi.font(font).0));
                SetTextColor(dc, colorref(rgb));
                DrawTextW(dc, &mut buf, &mut rc, flags);
                SelectObject(dc, old);
            }
        };
        let base = DT_SINGLELINE | DT_NOPREFIX | DT_VCENTER | DT_NOCLIP;
        let align = if l.rtl { DT_RIGHT } else { DT_LEFT };
        let reading = |text: &str| {
            if starts_rtl(text) {
                DT_RTLREADING
            } else {
                DRAW_TEXT_FORMAT(0)
            }
        };
        let empty_text = self.loc.t("pb-nothing");
        // SAFETY: plain DC state on our own memory DC.
        unsafe {
            SetBkMode(dc, TRANSPARENT);
        }
        for (item, view) in l.items.iter().zip(&self.views) {
            // Values are Latin digits and units: left-to-right.
            draw(
                Font::Value,
                &view.value,
                item.value,
                pal.value_color(view.level),
                base | align,
            );
            if let Some(r) = item.label {
                let flags = base | align | reading(&view.label);
                draw(Font::Label, &view.label, r, pal.muted, flags);
            }
        }
        if let Some(r) = l.empty {
            let flags = base | align | reading(&empty_text);
            draw(Font::Body, &empty_text, r, pal.muted, flags);
        }
        // SAFETY: finish GDI's drawing before touching the pixels again.
        unsafe {
            let _ = GdiFlush();
        }

        // Close button on top, then the alpha channel.
        {
            let Some(mut c) = Canvas::new(surface.pixels(), &mut self.mask, w, h) else {
                return Ok(());
            };
            if let Some(hot) = close {
                let r = RectF::from(l.close);
                let radius = r.w / 2.0;
                let (fill, alpha, edge, mark) = if hot {
                    (pal.high, 1.0, pal.high, 0xFF_FF_FF)
                } else {
                    (pal.bg, pal.bg_alpha, pal.border, pal.text)
                };
                c.fill_rrect(r, radius, fill, Some(alpha));
                c.border_rrect(r, radius, l.border, edge);
                let s = px(12.0, l.dpi);
                let cross = Rect {
                    x: l.close.x + (l.close.width - s) / 2,
                    y: l.close.y + (l.close.height - s) / 2,
                    width: s,
                    height: s,
                };
                c.icon(Icon::Close, cross, mark);
            }
            c.finish();
        }
        Ok(())
    }

    /// Draw the frame and put it on the screen.
    fn paint(&mut self, close: Option<bool>) -> Result<()> {
        self.draw(close)?;
        let Some((surface, (w, h))) = self.surface.as_ref() else {
            return Ok(());
        };
        let (dc, w, h) = (surface.dc, *w, *h);
        let dst = POINT {
            x: self.pos.0,
            y: self.pos.1,
        };
        let size = SIZE { cx: w, cy: h };
        let src = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: our own layered window and memory DC; all pointers refer
        // to locals that outlive the call.
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&dst),
                Some(&size),
                Some(dc),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .map_err(os_err)
        }
    }
}

fn xy(lparam: LPARAM) -> (i32, i32) {
    let v = lparam.0 as u32;
    (
        i32::from(v as u16 as i16),
        i32::from((v >> 16) as u16 as i16),
    )
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let handled = match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_TIMER if wparam.0 == TIMER_ID => with_bar(Bar::tick),
        WM_APP_CONFIG => with_bar(Bar::reload_config),
        WM_MOUSEMOVE => {
            let (x, y) = xy(lparam);
            with_bar(|b| b.mouse_move(x, y))
        }
        WM_MOUSELEAVE => with_bar(Bar::mouse_leave),
        WM_LBUTTONDOWN => {
            let (x, y) = xy(lparam);
            with_bar(|b| b.mouse_down(x, y))
        }
        WM_LBUTTONUP => {
            let (x, y) = xy(lparam);
            if with_bar(|b| b.mouse_up(x, y)) == Some(true) {
                // SAFETY: our own window, outside any borrow of the bar.
                let _ = unsafe { DestroyWindow(hwnd) };
            }
            Some(())
        }
        WM_CAPTURECHANGED => with_bar(Bar::capture_lost),
        WM_SETTINGCHANGE => {
            with_bar(Bar::theme_changed);
            None
        }
        WM_DPICHANGED => with_bar(|b| b.set_dpi(u32::from(wparam.0 as u16))),
        WM_DISPLAYCHANGE => {
            with_bar(Bar::keep_on_screen);
            None
        }
        WM_NOTIFY => {
            // SAFETY: WM_NOTIFY carries a pointer to an NMHDR.
            let code = unsafe { (*(lparam.0 as *const NMHDR)).code };
            if code == TTN_GETDISPINFOW {
                // SAFETY: TTN_GETDISPINFOW comes with an NMTTDISPINFOW that
                // the tooltip owns for the duration of the call.
                let info = unsafe { &mut *(lparam.0 as *mut NMTTDISPINFOW) };
                let text = with_bar(|b| b.tooltip_text(info.hdr.idFrom)).unwrap_or_default();
                copy_wide(&mut info.szText, &text);
                info.lpszText = PWSTR(info.szText.as_mut_ptr());
                return LRESULT(0);
            }
            None
        }
        WM_DESTROY => {
            let bar = BAR.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.take()));
            if let Some(bar) = bar {
                bar.save_position();
                bar.shared.alive.store(false, Ordering::SeqCst);
                bar.shared.hwnd.store(0, Ordering::SeqCst);
                // SAFETY: our own timer.
                let _ = unsafe { KillTimer(Some(hwnd), TIMER_ID) };
                tracing::info!("performance bar closed");
            }
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => None,
    };
    if handled.is_some() {
        return LRESULT(0);
    }
    // SAFETY: forwarding unhandled messages with the original arguments.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perf_bar::Metric;

    /// Shows the bar for a few seconds in both languages.
    /// `cargo test -p samtix-platform -- --ignored perf_bar_live --nocapture`
    #[test]
    #[ignore = "shows a window on the desktop"]
    fn perf_bar_live() {
        let dir = std::env::temp_dir();
        let cfg = BarConfig {
            metrics: Metric::ALL.to_vec(),
            state_dir: dir,
            ..BarConfig::default()
        };
        show(cfg.clone()).expect("show");
        assert!(is_shown());
        std::thread::sleep(std::time::Duration::from_secs(3));
        update(BarConfig {
            language: "ar".into(),
            ..cfg.clone()
        });
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert!(!toggle(cfg).expect("toggle"), "second toggle hides");
        assert!(!is_shown());
    }

    /// Draws the bar off screen (the window is never shown) and writes BMPs
    /// over a grey backdrop to `SAMTIX_SNAPSHOT_DIR` (or the temp folder).
    #[test]
    #[ignore = "writes image files"]
    fn perf_bar_snapshot() {
        let out = std::env::var_os("SAMTIX_SNAPSHOT_DIR")
            .map_or_else(std::env::temp_dir, std::path::PathBuf::from);
        let sample = Sample {
            cpu: Some(23.0),
            mem_used: 51 << 30,
            mem_total: 64 << 30,
            net_rx: Some(1_250_000.0),
            net_tx: Some(40_000.0),
            gpu: Some(94.0),
            disk: Some(3.0),
            gpu_temp: Some(51.0),
            disk_temp: Some(63.0),
        };
        for (lang, dark, dpi, labels, hot) in [
            ("en", false, 96, true, false),
            ("ar", true, 96, true, true),
            ("en", true, 144, false, false),
            ("ar", false, 144, true, false),
            ("ar", false, 120, true, true),
        ] {
            let cfg = BarConfig {
                metrics: if dpi == 120 {
                    Vec::new()
                } else {
                    Metric::ALL.to_vec()
                },
                language: lang.into(),
                labels,
                ..BarConfig::default()
            };
            let shared = Arc::new(Shared {
                config: Mutex::new(cfg.clone()),
                alive: AtomicBool::new(true),
                hwnd: AtomicIsize::new(0),
            });
            let hwnd = create_window(false).expect("window");
            let mut bar = Bar::new(hwnd, cfg, shared);
            bar.dark = dark;
            bar.gdi = Gdi::new(dpi);
            bar.sample = Some(sample);
            bar.relayout();
            bar.draw(Some(hot)).expect("draw");
            let (w, h) = bar.layout.size();
            let (surface, _) = bar.surface.as_mut().expect("surface");
            let px = surface.pixels().to_vec();
            let mut bmp = Vec::new();
            let row = (w * 3 + 3) & !3;
            let size = 54 + row * h;
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&(size as u32).to_le_bytes());
            bmp.extend_from_slice(&[0; 4]);
            bmp.extend_from_slice(&54u32.to_le_bytes());
            bmp.extend_from_slice(&40u32.to_le_bytes());
            bmp.extend_from_slice(&w.to_le_bytes());
            bmp.extend_from_slice(&(-h).to_le_bytes());
            bmp.extend_from_slice(&1u16.to_le_bytes());
            bmp.extend_from_slice(&24u16.to_le_bytes());
            bmp.extend_from_slice(&[0; 24]);
            let backdrop = if dark { 0x30u32 } else { 0x9Cu32 };
            for y in 0..h {
                for x in 0..w {
                    let p = px[(y * w + x) as usize];
                    let a = p >> 24;
                    for s in [0, 8, 16] {
                        let c = (p >> s) & 0xFF;
                        let v = c + backdrop * (255 - a) / 255;
                        bmp.push(v.min(255) as u8);
                    }
                }
                bmp.resize(bmp.len() + (row - w * 3) as usize, 0);
            }
            let path = out.join(format!("perfbar-{lang}-{dpi}-{dark}.bmp"));
            std::fs::write(&path, bmp).expect("write");
            println!("{}", path.display());
            drop(bar);
            // SAFETY: our own hidden test window.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    #[test]
    fn colorref_swaps_red_and_blue() {
        assert_eq!(colorref(0x11_22_33), COLORREF(0x33_22_11));
        assert_eq!(xy(LPARAM(0xFFFF_0010)), (16, -1));
    }
}
