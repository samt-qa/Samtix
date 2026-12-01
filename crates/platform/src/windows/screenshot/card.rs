//! Two small native windows drawn with GDI in the Samtix palette:
//!
//! - the "PNG or JPEG?" dialog shown when the screenshot is pasted into an
//!   Explorer folder or on the desktop (modal: it runs its own message loop
//!   while the paste waits for the file);
//! - the toast shown after a capture, with an "Open folder" button.
//!
//! Both exist only while on screen. Plain GDI windows avoid a dependency on
//! common controls v6 (the runner has no manifest), and keep the look the
//! same as the Color Picker badge.

use std::cell::RefCell;
use std::path::PathBuf;

use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use ::windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use ::windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreatePen, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_CENTER, DT_END_ELLIPSIS,
    DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_RTLREADING, DT_SINGLELINE, DT_TOP, DT_VCENTER, DT_WORDBREAK,
    DeleteObject, DrawTextW, EndPaint, HALFTONE, HDC, HGDIOBJ, InvalidateRect, LineTo, MoveToEx,
    PAINTSTRUCT, PS_SOLID, SRCCOPY, SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    HWND_TOPMOST, IDC_ARROW, IDC_HAND, KillTimer, LoadCursorW, MA_NOACTIVATE, MSG, PostQuitMessage,
    RegisterClassW, SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SetCursor, SetForegroundWindow,
    SetTimer, SetWindowPos, ShowWindow, TranslateMessage, WM_CHAR, WM_CLOSE, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT,
    WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use ::windows::core::{PCWSTR, w};
use samtix_core::brand::Palette;

use super::super::os_err;
use super::capture::{PhysicalPixels, cursor};
use super::gdi::{self, Dib, Font};
use crate::screenshot::{AskText, Image, ImageFormat, Toast};
use crate::{Point, Rect, Result};

const DIALOG_CLASS: PCWSTR = w!("SamtixScreenshotAsk");
const TOAST_CLASS: PCWSTR = w!("SamtixScreenshotToast");
const DIALOG_TIMEOUT_MS: u32 = 120_000;
const TOAST_MS: u32 = 6_000;
const TOAST_AFTER_HOVER_MS: u32 = 2_500;
const TIMER: usize = 1;
/// `WM_MOUSELEAVE` (declared in the common-controls headers).
const WM_MOUSELEAVE: u32 = 0x02A3;

fn point(lparam: LPARAM) -> Point {
    Point {
        x: i32::from((lparam.0 & 0xFFFF) as u16 as i16),
        y: i32::from(((lparam.0 >> 16) & 0xFFFF) as u16 as i16),
    }
}

fn contains(r: Rect, p: Point) -> bool {
    p.x >= r.x && p.y >= r.y && p.x < r.x + r.width && p.y < r.y + r.height
}

/// Mirror `r` horizontally inside a box of `width` (RTL layout).
fn mirror(r: Rect, width: i32, rtl: bool) -> Rect {
    if rtl {
        Rect {
            x: width - r.x - r.width,
            ..r
        }
    } else {
        r
    }
}

fn register(class: PCWSTR, proc_: extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT) {
    // SAFETY: registering a class with a 'static name and a valid window
    // procedure; fails harmlessly when it already exists.
    unsafe {
        if let Ok(hinstance) = GetModuleHandleW(None) {
            let wc = WNDCLASSW {
                style: CS_DROPSHADOW,
                lpfnWndProc: Some(proc_),
                hInstance: hinstance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
    }
}

fn create(
    class: PCWSTR,
    ex: ::windows::Win32::UI::WindowsAndMessaging::WINDOW_EX_STYLE,
    r: Rect,
) -> Result<HWND> {
    // SAFETY: creating a popup of a registered class with 'static strings;
    // the caller owns and destroys it.
    let hwnd = unsafe {
        let hinstance = GetModuleHandleW(None).map_err(os_err)?;
        CreateWindowExW(
            ex,
            class,
            w!("Samtix"),
            WS_POPUP,
            r.x,
            r.y,
            r.width,
            r.height,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .map_err(os_err)?
    };
    let pref = DWMWCP_ROUND;
    // SAFETY: the attribute value is a DWM_WINDOW_CORNER_PREFERENCE of the
    // size passed; unsupported on Windows 10, where it simply fails.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&pref).cast(),
            size_of_val(&pref) as u32,
        )
    };
    Ok(hwnd)
}

fn invalidate(hwnd: HWND) {
    // SAFETY: our own window.
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

fn track_leave(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: the struct is fully initialized with its own size.
    let _ = unsafe { TrackMouseEvent(&mut tme) };
}

fn set_cursor(hand: bool) {
    // SAFETY: shared system cursors.
    unsafe {
        if let Ok(c) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) {
            SetCursor(Some(c));
        }
    }
}

/// Paint through a back buffer the size of the client area.
fn paint_window(hwnd: HWND, size: (i32, i32), draw: impl FnOnce(HDC)) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: BeginPaint/EndPaint pair on our own window during WM_PAINT; the
    // back buffer is a memory DC that outlives the final copy.
    unsafe {
        let hdc = BeginPaint(hwnd, &mut ps);
        if let Ok(bb) = Dib::new(size.0, size.1) {
            draw(bb.dc);
            let _ = BitBlt(hdc, 0, 0, size.0, size.1, Some(bb.dc), 0, 0, SRCCOPY);
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

fn text_flags(rtl: bool) -> DRAW_TEXT_FORMAT {
    if rtl {
        DT_RIGHT | DT_RTLREADING
    } else {
        DT_LEFT
    }
}

/// Height of word-wrapped `s` in `width`.
fn wrapped_height(dc: HDC, font: &Font, s: &str, width: i32) -> i32 {
    let mut buf: Vec<u16> = s.encode_utf16().collect();
    if buf.is_empty() {
        return 0;
    }
    let mut rc = ::windows::Win32::Foundation::RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: 0,
    };
    // SAFETY: valid DC and font; the previous font is restored.
    unsafe {
        let old = SelectObject(dc, HGDIOBJ(font.0.0));
        DrawTextW(
            dc,
            &mut buf,
            &mut rc,
            DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX,
        );
        SelectObject(dc, old);
    }
    rc.bottom - rc.top
}

#[allow(clippy::too_many_arguments)]
fn button(
    dc: HDC,
    font: &Font,
    r: Rect,
    label: &str,
    primary: bool,
    hover: bool,
    pal: Palette,
    radius: i32,
) {
    if primary {
        let bg = if hover {
            pal.primary_hover
        } else {
            pal.primary
        };
        gdi::fill_round(dc, r, radius, bg);
        gdi::text(
            dc,
            font,
            r,
            label,
            0xFFFFFF,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    } else {
        let bg = if hover {
            gdi::mix(pal.surface_2, pal.text, 0.08)
        } else {
            pal.surface_2
        };
        gdi::card(dc, r, radius, 1, pal.border, bg);
        gdi::text(
            dc,
            font,
            r,
            label,
            pal.text,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
}

fn focus_ring(dc: HDC, r: Rect, radius: i32, color: u32, bg: u32, t: i32) {
    let outer = crate::screenshot::inflate(r, t + 1);
    gdi::card(dc, outer, radius + t + 1, t, color, bg);
}

// ---------------------------------------------------------------------------
// "PNG or JPEG?" dialog
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Item {
    Remember,
    Png,
    Jpeg,
}

struct Dialog {
    hwnd: HWND,
    text: AskText,
    rtl: bool,
    pal: Palette,
    dpi: u32,
    size: (i32, i32),
    title_font: Font,
    body_font: Font,
    title: Rect,
    body: Rect,
    remember_box: Rect,
    remember_hit: Rect,
    png: Rect,
    jpeg: Rect,
    primary: ImageFormat,
    remember: bool,
    focus: Item,
    hover: Option<Item>,
    pressed: Option<Item>,
    result: Option<Option<ImageFormat>>,
}

thread_local! {
    static DIALOG: RefCell<Option<Dialog>> = const { RefCell::new(None) };
    static TOAST: RefCell<Option<ToastWin>> = const { RefCell::new(None) };
}

fn with_dialog<R>(f: impl FnOnce(&mut Dialog) -> R) -> Option<R> {
    DIALOG.with(|d| d.try_borrow_mut().ok()?.as_mut().map(f))
}

impl Dialog {
    fn s(&self, v: i32) -> i32 {
        gdi::scale(v, self.dpi)
    }

    fn layout(&mut self, dc: HDC) {
        let s = |v| gdi::scale(v, self.dpi);
        let width = s(400);
        let pad = s(24);
        let inner = width - 2 * pad;
        let (_, th) = gdi::measure(dc, &self.title_font, &self.text.title);
        self.title = Rect {
            x: pad,
            y: pad,
            width: inner,
            height: th,
        };
        let bh = wrapped_height(dc, &self.body_font, &self.text.body, inner);
        self.body = Rect {
            x: pad,
            y: self.title.y + th + s(8),
            width: inner,
            height: bh,
        };
        let box_size = s(18);
        let (rw, rh) = gdi::measure(dc, &self.body_font, &self.text.remember);
        let row_y = self.body.y + bh + s(18);
        let row_h = box_size.max(rh);
        self.remember_box = mirror(
            Rect {
                x: pad,
                y: row_y + (row_h - box_size) / 2,
                width: box_size,
                height: box_size,
            },
            width,
            self.rtl,
        );
        self.remember_hit = mirror(
            Rect {
                x: pad,
                y: row_y,
                width: (box_size + s(10) + rw).min(inner),
                height: row_h,
            },
            width,
            self.rtl,
        );
        let btn_h = s(34);
        let btn_w = |label: &str| {
            let (w, _) = gdi::measure(dc, &self.body_font, label);
            (w + s(36)).max(s(96))
        };
        let (pw, jw) = (btn_w(&self.text.png), btn_w(&self.text.jpeg));
        let btn_y = row_y + row_h + s(24);
        // End-aligned: [JPEG] [PNG] in LTR, mirrored in RTL.
        let png = Rect {
            x: width - pad - pw,
            y: btn_y,
            width: pw,
            height: btn_h,
        };
        let jpeg = Rect {
            x: png.x - s(10) - jw,
            y: btn_y,
            width: jw,
            height: btn_h,
        };
        self.png = mirror(png, width, self.rtl);
        self.jpeg = mirror(jpeg, width, self.rtl);
        self.size = (width, btn_y + btn_h + pad);
    }

    fn hit(&self, p: Point) -> Option<Item> {
        if contains(self.png, p) {
            Some(Item::Png)
        } else if contains(self.jpeg, p) {
            Some(Item::Jpeg)
        } else if contains(self.remember_hit, p) {
            Some(Item::Remember)
        } else {
            None
        }
    }

    fn activate(&mut self, item: Item) {
        match item {
            Item::Remember => self.remember = !self.remember,
            Item::Png => self.result = Some(Some(ImageFormat::Png)),
            Item::Jpeg => self.result = Some(Some(ImageFormat::Jpeg)),
        }
        invalidate(self.hwnd);
    }

    fn cycle(&mut self, back: bool) {
        // Visual order: checkbox, then the buttons from the start side.
        let order = [Item::Remember, Item::Jpeg, Item::Png];
        let i = order.iter().position(|x| *x == self.focus).unwrap_or(0);
        let n = order.len();
        self.focus = order[if back { (i + n - 1) % n } else { (i + 1) % n }];
        invalidate(self.hwnd);
    }

    fn paint(&self, dc: HDC) {
        let pal = self.pal;
        let (w, h) = self.size;
        let all = Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        };
        gdi::fill(dc, all, pal.border);
        gdi::fill(dc, crate::screenshot::inflate(all, -1), pal.surface_2);
        let flags = text_flags(self.rtl);
        gdi::text(
            dc,
            &self.title_font,
            self.title,
            &self.text.title,
            pal.text,
            flags | DT_TOP | DT_SINGLELINE,
        );
        gdi::text(
            dc,
            &self.body_font,
            self.body,
            &self.text.body,
            pal.text_muted,
            flags | DT_TOP | DT_WORDBREAK,
        );

        // Checkbox.
        let r = self.remember_box;
        let radius = self.s(4);
        if self.remember {
            gdi::fill_round(dc, r, radius, pal.primary);
            self.check_mark(dc, r);
        } else {
            let edge = if self.hover == Some(Item::Remember) {
                pal.text_muted
            } else {
                pal.border
            };
            gdi::card(dc, r, radius, self.s(1).max(1) + 1, edge, pal.surface_2);
        }
        let gap = self.s(10);
        let label = if self.rtl {
            Rect {
                x: self.remember_hit.x,
                width: self.remember_hit.width - r.width - gap,
                ..self.remember_hit
            }
        } else {
            Rect {
                x: r.x + r.width + gap,
                width: self.remember_hit.width - r.width - gap,
                ..self.remember_hit
            }
        };
        gdi::text(
            dc,
            &self.body_font,
            label,
            &self.text.remember,
            pal.text,
            flags | DT_VCENTER | DT_SINGLELINE,
        );

        // Buttons.
        let br = self.s(6);
        for (item, rect, label, fmt) in [
            (Item::Png, self.png, &self.text.png, ImageFormat::Png),
            (Item::Jpeg, self.jpeg, &self.text.jpeg, ImageFormat::Jpeg),
        ] {
            if self.focus == item {
                focus_ring(dc, rect, br, pal.text, pal.surface_2, self.s(2).max(1));
            }
            button(
                dc,
                &self.body_font,
                rect,
                label,
                fmt == self.primary,
                self.hover == Some(item),
                pal,
                br,
            );
        }
        if self.focus == Item::Remember {
            focus_ring(
                dc,
                self.remember_box,
                radius,
                pal.text,
                pal.surface_2,
                self.s(2).max(1),
            );
            if self.remember {
                gdi::fill_round(dc, self.remember_box, radius, pal.primary);
                self.check_mark(dc, self.remember_box);
            } else {
                gdi::card(
                    dc,
                    self.remember_box,
                    radius,
                    self.s(1).max(1) + 1,
                    pal.border,
                    pal.surface_2,
                );
            }
        }
    }

    fn check_mark(&self, dc: HDC, r: Rect) {
        let t = self.s(2).max(2);
        // SAFETY: a pen created, selected, restored and deleted here.
        unsafe {
            let pen = CreatePen(PS_SOLID, t, gdi::colorref(0xFFFFFF));
            let old = SelectObject(dc, HGDIOBJ(pen.0));
            let x = |f: f32| r.x + (r.width as f32 * f).round() as i32;
            let y = |f: f32| r.y + (r.height as f32 * f).round() as i32;
            let _ = MoveToEx(dc, x(0.24), y(0.52), None);
            let _ = LineTo(dc, x(0.43), y(0.70));
            let _ = LineTo(dc, x(0.78), y(0.32));
            SelectObject(dc, old);
            let _ = DeleteObject(HGDIOBJ(pen.0));
        }
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        // SAFETY: destroying the window this dialog created, on its thread.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Ask which format the pasted file should have. Blocks in a nested message
/// loop until the user answers (or two minutes pass). Returns the format and
/// whether "remember my choice" was ticked; `None` when cancelled.
pub(super) fn ask(text: &AskText, primary: ImageFormat, rtl: bool) -> Option<(ImageFormat, bool)> {
    if DIALOG.with(|d| d.try_borrow().map(|d| d.is_some()).unwrap_or(true)) {
        return None;
    }
    let _px = PhysicalPixels::new();
    register(DIALOG_CLASS, dialog_proc);
    let pt = cursor();
    let (mon, work, dpi) = gdi::monitor_at(pt);
    let _ = mon;
    let hwnd = create(
        DIALOG_CLASS,
        WS_EX_TOPMOST,
        Rect {
            x: work.x,
            y: work.y,
            width: 10,
            height: 10,
        },
    )
    .ok()?;
    let mut dialog = Dialog {
        hwnd,
        text: text.clone(),
        rtl,
        pal: gdi::palette(),
        dpi,
        size: (10, 10),
        title_font: Font::new(16, 600, dpi),
        body_font: Font::new(13, 400, dpi),
        title: Rect::default(),
        body: Rect::default(),
        remember_box: Rect::default(),
        remember_hit: Rect::default(),
        png: Rect::default(),
        jpeg: Rect::default(),
        primary,
        remember: false,
        focus: if primary == ImageFormat::Png {
            Item::Png
        } else {
            Item::Jpeg
        },
        hover: None,
        pressed: None,
        result: None,
    };
    if let Ok(measure) = Dib::new(1, 1) {
        dialog.layout(measure.dc);
    }
    let (w, h) = dialog.size;
    let x = work.x + (work.width - w) / 2;
    let y = work.y + (work.height - h) / 2;
    DIALOG.with(|d| *d.borrow_mut() = Some(dialog));
    // SAFETY: our own window; standard show / foreground / timer calls.
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, Default::default());
        let _ = ShowWindow(hwnd, SW_SHOW);
        if !SetForegroundWindow(hwnd).as_bool() {
            tracing::debug!("screenshot dialog could not take the foreground");
        }
        let _ = SetTimer(Some(hwnd), TIMER, DIALOG_TIMEOUT_MS, None);
    }
    // Nested loop: other windows of this thread keep working meanwhile.
    let mut quit = None;
    loop {
        let done = DIALOG.with(|d| {
            d.try_borrow()
                .ok()
                .and_then(|d| d.as_ref().and_then(|d| d.result))
        });
        if done.is_some() {
            break;
        }
        let mut msg = MSG::default();
        // SAFETY: standard message pump on this thread.
        let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if r.0 == 0 || r.0 == -1 {
            quit = Some(msg.wParam.0 as i32);
            break;
        }
        // SAFETY: dispatching a message we just received.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    let dialog = DIALOG.with(|d| d.try_borrow_mut().ok().and_then(|mut d| d.take()));
    if let Some(code) = quit {
        // Give WM_QUIT back to the outer loop.
        // SAFETY: plain call.
        unsafe { PostQuitMessage(code) };
    }
    let dialog = dialog?;
    let remember = dialog.remember;
    dialog.result.flatten().map(|f| (f, remember))
}

extern "system" fn dialog_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let size = with_dialog(|d| d.size);
            match size {
                Some(size) => {
                    paint_window(hwnd, size, |dc| {
                        with_dialog(|d| d.paint(dc));
                    });
                    LRESULT(0)
                }
                // SAFETY: default handling validates the update region.
                None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
            }
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => {
            let hand = with_dialog(|d| d.hover.is_some()).unwrap_or(false);
            set_cursor(hand);
            LRESULT(1)
        }
        WM_MOUSEMOVE => {
            let p = point(lparam);
            with_dialog(|d| {
                let h = d.hit(p);
                if h != d.hover {
                    d.hover = h;
                    invalidate(hwnd);
                }
            });
            track_leave(hwnd);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_dialog(|d| {
                d.hover = None;
                invalidate(hwnd);
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let p = point(lparam);
            with_dialog(|d| d.pressed = d.hit(p));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let p = point(lparam);
            with_dialog(|d| {
                if let Some(item) = d.hit(p).filter(|i| Some(*i) == d.pressed) {
                    d.focus = item;
                    d.activate(item);
                }
                d.pressed = None;
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            with_dialog(|d| match vk {
                v if v == VK_ESCAPE.0 => d.result = Some(None),
                v if v == VK_RETURN.0 || v == VK_SPACE.0 => d.activate(d.focus),
                v if v == VK_TAB.0 => {
                    // SAFETY: plain key state query.
                    let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                    d.cycle(shift);
                }
                v if v == VK_LEFT.0 || v == VK_UP.0 => d.cycle(!d.rtl),
                v if v == VK_RIGHT.0 || v == VK_DOWN.0 => d.cycle(d.rtl),
                _ => {}
            });
            LRESULT(0)
        }
        WM_CHAR => {
            // Letter shortcuts: P for PNG, J for JPEG (Latin layouts).
            let c = char::from_u32(wparam.0 as u32).map(|c| c.to_ascii_lowercase());
            with_dialog(|d| match c {
                Some('p') => d.activate(Item::Png),
                Some('j') => d.activate(Item::Jpeg),
                _ => {}
            });
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER => {
            with_dialog(|d| d.result = Some(None));
            LRESULT(0)
        }
        WM_CLOSE => {
            with_dialog(|d| d.result = Some(None));
            LRESULT(0)
        }
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ---------------------------------------------------------------------------
// Toast
// ---------------------------------------------------------------------------

struct ToastWin {
    hwnd: HWND,
    toast: Toast,
    pal: Palette,
    size: (i32, i32),
    title_font: Font,
    body_font: Font,
    thumb: Option<(Dib, Rect)>,
    title: Rect,
    body: Rect,
    button: Option<Rect>,
    hover: bool,
    dpi: u32,
}

fn with_toast<R>(f: impl FnOnce(&mut ToastWin) -> R) -> Option<R> {
    TOAST.with(|t| t.try_borrow_mut().ok()?.as_mut().map(f))
}

impl Drop for ToastWin {
    fn drop(&mut self) {
        // SAFETY: destroying the window this toast created, on its thread.
        unsafe {
            let _ = KillTimer(Some(self.hwnd), TIMER);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Scale `image` to fit `max` (keeping its aspect ratio) with HALFTONE.
fn thumbnail(image: &Image, max: (i32, i32)) -> Option<Dib> {
    let (iw, ih) = (image.width as i32, image.height as i32);
    if iw <= 0 || ih <= 0 {
        return None;
    }
    let f = (max.0 as f32 / iw as f32)
        .min(max.1 as f32 / ih as f32)
        .min(1.0);
    let (w, h) = (
        ((iw as f32 * f).round() as i32).max(1),
        ((ih as f32 * f).round() as i32).max(1),
    );
    let src = Dib::from_image(image).ok()?;
    let dst = Dib::new(w, h).ok()?;
    // SAFETY: stretching between our own memory DCs of the given sizes.
    unsafe {
        SetStretchBltMode(dst.dc, HALFTONE);
        let _ = SetBrushOrgEx(dst.dc, 0, 0, None);
        let _ = StretchBlt(dst.dc, 0, 0, w, h, Some(src.dc), 0, 0, iw, ih, SRCCOPY);
    }
    Some(dst)
}

impl ToastWin {
    fn s(&self, v: i32) -> i32 {
        gdi::scale(v, self.dpi)
    }

    fn layout(&mut self, dc: HDC) {
        let s = |v| gdi::scale(v, self.dpi);
        let width = s(360);
        let pad = s(14);
        let thumb_box = (s(84), s(64));
        let mut x = pad;
        if let Some((d, r)) = &mut self.thumb {
            *r = Rect {
                x: pad + (thumb_box.0 - d.width) / 2,
                y: pad + (thumb_box.1 - d.height) / 2,
                width: d.width,
                height: d.height,
            };
            x = pad + thumb_box.0 + s(12);
        }
        let text_w = width - x - pad;
        let (_, th) = gdi::measure(dc, &self.title_font, &self.toast.title);
        let (_, bh) = gdi::measure(dc, &self.body_font, &self.toast.body);
        self.title = Rect {
            x,
            y: pad,
            width: text_w,
            height: th,
        };
        self.body = Rect {
            x,
            y: pad + th + s(2),
            width: text_w,
            height: bh,
        };
        let mut bottom = self.body.y + bh;
        self.button = self.toast.open_folder.as_ref().map(|(label, _)| {
            let (lw, _) = gdi::measure(dc, &self.body_font, label);
            let r = Rect {
                x,
                y: bottom + s(10),
                width: lw + s(28),
                height: s(30),
            };
            bottom = r.y + r.height;
            r
        });
        let height = (bottom + pad).max(pad * 2 + thumb_box.1);
        if self.toast.rtl {
            let m = |r: Rect| mirror(r, width, true);
            self.title = m(self.title);
            self.body = m(self.body);
            self.button = self.button.map(m);
            if let Some((_, r)) = &mut self.thumb {
                *r = m(*r);
            }
        }
        self.size = (width, height);
    }

    fn paint(&self, dc: HDC) {
        let pal = self.pal;
        let all = Rect {
            x: 0,
            y: 0,
            width: self.size.0,
            height: self.size.1,
        };
        gdi::fill(dc, all, pal.border);
        gdi::fill(dc, crate::screenshot::inflate(all, -1), pal.surface_2);
        if let Some((d, r)) = &self.thumb {
            gdi::fill(dc, crate::screenshot::inflate(*r, 1), pal.border);
            // SAFETY: copying from our own thumbnail DC.
            unsafe {
                let _ = BitBlt(dc, r.x, r.y, r.width, r.height, Some(d.dc), 0, 0, SRCCOPY);
            }
        }
        let flags = text_flags(self.toast.rtl);
        gdi::text(
            dc,
            &self.title_font,
            self.title,
            &self.toast.title,
            pal.text,
            flags | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        // File names are always read left to right.
        let body_flags = match (self.toast.body_ltr, self.toast.rtl) {
            (true, true) => DT_RIGHT,
            (true, false) => DT_LEFT,
            (false, rtl) => text_flags(rtl),
        };
        gdi::text(
            dc,
            &self.body_font,
            self.body,
            &self.toast.body,
            pal.text_muted,
            body_flags | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
        if let (Some(r), Some((label, _))) = (self.button, &self.toast.open_folder) {
            button(
                dc,
                &self.body_font,
                r,
                label,
                true,
                self.hover,
                pal,
                self.s(6),
            );
        }
    }
}

pub fn show_toast(toast: Toast) -> Result<()> {
    close_toast();
    let _px = PhysicalPixels::new();
    register(TOAST_CLASS, toast_proc);
    let pt = cursor();
    let (_, work, dpi) = gdi::monitor_at(pt);
    let hwnd = create(
        TOAST_CLASS,
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        Rect {
            x: work.x,
            y: work.y,
            width: 10,
            height: 10,
        },
    )?;
    let s = |v| gdi::scale(v, dpi);
    let thumb = toast
        .thumbnail
        .as_ref()
        .and_then(|i| thumbnail(i, (s(84), s(64))))
        .map(|d| (d, Rect::default()));
    let mut win = ToastWin {
        hwnd,
        toast: Toast {
            thumbnail: None,
            ..toast
        },
        pal: gdi::palette(),
        size: (10, 10),
        title_font: Font::new(14, 600, dpi),
        body_font: Font::new(12, 400, dpi),
        thumb,
        title: Rect::default(),
        body: Rect::default(),
        button: None,
        hover: false,
        dpi,
    };
    if let Ok(measure) = Dib::new(1, 1) {
        win.layout(measure.dc);
    }
    let (w, h) = win.size;
    let margin = s(16);
    let x = if win.toast.rtl {
        work.x + margin
    } else {
        work.x + work.width - w - margin
    };
    let y = work.y + work.height - h - margin;
    TOAST.with(|t| *t.borrow_mut() = Some(win));
    // SAFETY: our own window; shown without taking the focus.
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetTimer(Some(hwnd), TIMER, TOAST_MS, None);
    }
    Ok(())
}

pub fn close_toast() {
    let old = TOAST.with(|t| t.try_borrow_mut().ok().and_then(|mut t| t.take()));
    drop(old);
}

fn reveal_from_toast() {
    let path: Option<PathBuf> =
        with_toast(|t| t.toast.open_folder.as_ref().map(|(_, p)| p.clone())).flatten();
    if let Some(p) = path
        && let Err(e) = super::reveal(&p)
    {
        tracing::warn!("cannot open the screenshot folder: {e}");
    }
}

extern "system" fn toast_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => match with_toast(|t| t.size) {
            Some(size) => {
                paint_window(hwnd, size, |dc| {
                    with_toast(|t| t.paint(dc));
                });
                LRESULT(0)
            }
            // SAFETY: default handling validates the update region.
            None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        },
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            let hand = with_toast(|t| t.hover).unwrap_or(false);
            set_cursor(hand);
            LRESULT(1)
        }
        WM_MOUSEMOVE => {
            let p = point(lparam);
            with_toast(|t| {
                // SAFETY: our own timer; it restarts when the mouse leaves.
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER);
                }
                let hover = t.button.is_some_and(|b| contains(b, p));
                if hover != t.hover {
                    t.hover = hover;
                    invalidate(hwnd);
                }
            });
            track_leave(hwnd);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_toast(|t| {
                t.hover = false;
                invalidate(hwnd);
                // SAFETY: restarting our own timer.
                unsafe {
                    let _ = SetTimer(Some(hwnd), TIMER, TOAST_AFTER_HOVER_MS, None);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let p = point(lparam);
            let on_button =
                with_toast(|t| t.button.is_some_and(|b| contains(b, p))).unwrap_or(false);
            if on_button {
                reveal_from_toast();
            }
            close_toast();
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER => {
            close_toast();
            LRESULT(0)
        }
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mirroring() {
        let r = Rect {
            x: 10,
            y: 5,
            width: 30,
            height: 8,
        };
        assert_eq!(mirror(r, 100, true).x, 60);
        assert_eq!(mirror(r, 100, false), r);
    }

    #[test]
    fn hit_testing() {
        let r = Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        };
        assert!(contains(r, Point { x: 0, y: 9 }));
        assert!(!contains(r, Point { x: 10, y: 0 }));
    }
}
