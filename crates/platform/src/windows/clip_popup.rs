//! Clipboard history popup: a small native window near the caret with a
//! search box and a list. Plain Win32 + GDI, created when the hotkey fires
//! and destroyed when it closes, so it opens in milliseconds and costs
//! nothing in between (no WebView kept in memory).
//!
//! Keys: type to filter, Up/Down/PageUp/PageDown move, Enter pastes,
//! Shift+Enter pastes as plain text, Ctrl+P pins, Shift+Delete (or Delete
//! with an empty search box) deletes, the context-menu key or Shift+F10
//! opens the menu, Esc or clicking elsewhere closes.
//!
//! Right-to-left: the layout is mirrored by hand (search icon, thumbnails,
//! pin marks and text alignment move to the right), the search box reads
//! RTL, and every row gets the reading order of its own content.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use ::windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use ::windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use ::windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_RTLREADING, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, FillRect, GetDC, HALFTONE, HBRUSH, HDC, HFONT, HGDIOBJ, InvalidateRect,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, ReleaseDC, RoundRect, SRCCOPY, SelectObject,
    SetBkColor, SetBkMode, SetStretchBltMode, SetTextColor, StretchDIBits, TRANSPARENT,
    UpdateWindow,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_APPS, VK_CONTROL,
    VK_DELETE, VK_DOWN, VK_ESCAPE, VK_F10, VK_NEXT, VK_PRIOR, VK_RETURN, VK_SHIFT, VK_UP,
};
use ::windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use ::windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_DROPSHADOW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, ES_AUTOHSCROLL, ES_RIGHT, GetCursorPos, GetWindowTextLengthW, GetWindowTextW,
    HMENU, IDC_ARROW, IsWindow, LoadCursorW, MF_SEPARATOR, MF_STRING, PostMessageW, RegisterClassW,
    SW_SHOW, SendMessageW, SetForegroundWindow, ShowWindow, TPM_LAYOUTRTL, TPM_LEFTALIGN,
    TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, WA_INACTIVE, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_ACTIVATE, WM_APP, WM_CHAR, WM_COMMAND, WM_CTLCOLOREDIT, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_RBUTTONUP,
    WM_SETFONT, WM_SYSKEYDOWN, WNDCLASSW, WS_CHILD, WS_EX_RIGHT, WS_EX_RTLREADING,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use ::windows::core::{HSTRING, PCWSTR, w};
use samtix_core::brand::{self, Palette};

use super::clip_paste::work_area_at;
use super::os_err;
use crate::clipboard_tool::{
    ActionFn, PopupAction, PopupOptions, PopupRow, PopupText, PopupThumb, QueryFn, place_popup,
};
use crate::picker::scale;
use crate::{PlatformError, Result, WindowId};

const CLASS_NAME: PCWSTR = w!("SamtixClipboardPopup");

// Sizes in device-independent pixels.
const WIDTH: i32 = 400;
const HEIGHT: i32 = 470;
const PAD: i32 = 10;
const SEARCH_H: i32 = 38;
const ROW_H: i32 = 52;
const FOOTER_H: i32 = 30;
const THUMB: i32 = 36;
const PIN_W: i32 = 22;
const GAP: i32 = 6;

const WM_PASTE_SEL: u32 = WM_APP + 31;
const WM_CANCEL: u32 = WM_APP + 32;
const WM_PIN_SEL: u32 = WM_APP + 33;
const WM_DELETE_SEL: u32 = WM_APP + 34;
const WM_MENU_SEL: u32 = WM_APP + 35;
const WM_MOVE_SEL: u32 = WM_APP + 36;
const EN_CHANGE: u32 = 0x0300;
const WM_MOUSELEAVE: u32 = 0x02A3;

const MENU_PASTE: u32 = 1;
const MENU_PLAIN: u32 = 2;
const MENU_PIN: u32 = 3;
const MENU_DELETE: u32 = 4;
const MENU_CLEAR: u32 = 5;

thread_local! {
    static SESSION: RefCell<Option<Popup>> = const { RefCell::new(None) };
    static POPUP_HWND: Cell<isize> = const { Cell::new(0) };
    static QUERY: RefCell<Option<QueryFn>> = const { RefCell::new(None) };
    static ACTION: RefCell<Option<ActionFn>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Popup) -> R) -> Option<R> {
    SESSION.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

fn post(msg: u32, wparam: usize) {
    let h = POPUP_HWND.with(Cell::get);
    if h != 0 {
        // SAFETY: posting to our own popup; a stale handle just fails.
        let _ = unsafe { PostMessageW(Some(HWND(h as *mut _)), msg, WPARAM(wparam), LPARAM(0)) };
    }
}

fn colorref(rgb: u32) -> COLORREF {
    let (r, g, b) = brand::rgb_parts(rgb);
    COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
}

/// Mix two `0xRRGGBB` colours (`t` = share of `a`).
fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (ar, ag, ab) = brand::rgb_parts(a);
    let (br, bg, bb) = brand::rgb_parts(b);
    let m = |x: u8, y: u8| (f32::from(x) * t + f32::from(y) * (1.0 - t)).round() as u32;
    (m(ar, br) << 16) | (m(ag, bg) << 8) | m(ab, bb)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn key_down(vk: u16) -> bool {
    // SAFETY: plain key state query for this thread.
    unsafe { GetKeyState(i32::from(vk)) < 0 }
}

struct Fonts {
    title: HFONT,
    detail: HFONT,
    icon: HFONT,
}

impl Fonts {
    fn new(dpi: u32) -> Self {
        let make = |dip: i32, weight: i32, face: PCWSTR| {
            // SAFETY: plain font creation with a static face name; deleted
            // in `Drop`.
            unsafe {
                CreateFontW(
                    -scale(dip, dpi),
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
            title: make(14, 400, w!("Segoe UI")),
            detail: make(12, 400, w!("Segoe UI")),
            icon: make(14, 400, w!("Segoe MDL2 Assets")),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        // SAFETY: fonts created in `new`; every draw restores the previous
        // font and the edit control is destroyed before the popup state.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.title.0));
            let _ = DeleteObject(HGDIOBJ(self.detail.0));
            let _ = DeleteObject(HGDIOBJ(self.icon.0));
        }
    }
}

struct Popup {
    hwnd: HWND,
    edit: HWND,
    dpi: u32,
    width: i32,
    height: i32,
    rtl: bool,
    pal: Palette,
    text: PopupText,
    rows: Vec<PopupRow>,
    query: String,
    sel: usize,
    hover: Option<usize>,
    scroll: usize,
    fonts: Fonts,
    search_brush: HBRUSH,
    target: Option<WindowId>,
    dwm_border: bool,
    tracking: bool,
}

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: the brush was created in `show_popup` and is no longer
        // returned to the (destroyed) edit control.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.search_brush.0));
        }
    }
}

impl Popup {
    fn px(&self, dip: i32) -> i32 {
        scale(dip, self.dpi)
    }

    /// Left edge of a span `[x, x + w)` given in reading order.
    fn mx(&self, x: i32, w: i32) -> i32 {
        if self.rtl { self.width - x - w } else { x }
    }

    fn search_rect(&self) -> RECT {
        let p = self.px(PAD);
        RECT {
            left: p,
            top: p,
            right: self.width - p,
            bottom: p + self.px(SEARCH_H),
        }
    }

    fn list_rect(&self) -> RECT {
        RECT {
            left: 0,
            top: self.px(PAD * 2 + SEARCH_H),
            right: self.width,
            bottom: self.height - self.px(FOOTER_H),
        }
    }

    fn visible_rows(&self) -> usize {
        let r = self.list_rect();
        ((r.bottom - r.top) / self.px(ROW_H)).max(1) as usize
    }

    fn row_at(&self, y: i32) -> Option<usize> {
        let r = self.list_rect();
        if y < r.top || y >= r.bottom {
            return None;
        }
        let i = self.scroll + ((y - r.top) / self.px(ROW_H)) as usize;
        (i < self.rows.len() && i < self.scroll + self.visible_rows()).then_some(i)
    }

    fn ensure_visible(&mut self) {
        let n = self.visible_rows();
        if self.sel < self.scroll {
            self.scroll = self.sel;
        } else if self.sel >= self.scroll + n {
            self.scroll = self.sel + 1 - n;
        }
        let max_scroll = self.rows.len().saturating_sub(n);
        self.scroll = self.scroll.min(max_scroll);
    }

    fn move_sel(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let last = self.rows.len() as isize - 1;
        self.sel = (self.sel as isize + delta).clamp(0, last) as usize;
        self.ensure_visible();
        self.invalidate();
    }

    fn set_rows(&mut self, rows: Vec<PopupRow>, keep_sel: bool) {
        let old = self.rows.get(self.sel).map(|r| r.id);
        self.rows = rows;
        self.sel = if keep_sel {
            old.and_then(|id| self.rows.iter().position(|r| r.id == id))
                .unwrap_or(self.sel)
                .min(self.rows.len().saturating_sub(1))
        } else {
            0
        };
        if !keep_sel {
            self.scroll = 0;
        }
        self.hover = None;
        self.ensure_visible();
        self.invalidate();
    }

    fn invalidate(&self) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    // ----- drawing ------------------------------------------------------

    fn fill(&self, dc: HDC, rc: RECT, color: u32) {
        // SAFETY: a temporary brush, deleted right after use.
        unsafe {
            let b = CreateSolidBrush(colorref(color));
            FillRect(dc, &rc, b);
            let _ = DeleteObject(HGDIOBJ(b.0));
        }
    }

    fn round(&self, dc: HDC, rc: RECT, fill: u32, line: u32, radius: i32) {
        // SAFETY: temporary pen and brush, selected and restored around
        // RoundRect, then deleted.
        unsafe {
            let pen = CreatePen(PS_SOLID, 1, colorref(line));
            let brush = CreateSolidBrush(colorref(fill));
            let op = SelectObject(dc, HGDIOBJ(pen.0));
            let ob = SelectObject(dc, HGDIOBJ(brush.0));
            let r = self.px(radius);
            let _ = RoundRect(dc, rc.left, rc.top, rc.right, rc.bottom, r, r);
            SelectObject(dc, op);
            SelectObject(dc, ob);
            let _ = DeleteObject(HGDIOBJ(pen.0));
            let _ = DeleteObject(HGDIOBJ(brush.0));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_text(
        &self,
        dc: HDC,
        font: HFONT,
        s: &str,
        mut rc: RECT,
        color: u32,
        rtl: bool,
        extra: u32,
    ) {
        if s.is_empty() {
            return;
        }
        let mut buf = wide(s);
        let mut flags = DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS | DT_VCENTER;
        flags |= if self.rtl { DT_RIGHT } else { DT_LEFT };
        if rtl {
            flags |= DT_RTLREADING;
        }
        flags.0 |= extra;
        // SAFETY: valid DC and font; the previous font is restored.
        unsafe {
            let old = SelectObject(dc, HGDIOBJ(font.0));
            SetTextColor(dc, colorref(color));
            DrawTextW(dc, &mut buf, &mut rc, flags);
            SelectObject(dc, old);
        }
    }

    fn draw_thumb(&self, dc: HDC, t: &PopupThumb, bx: RECT, bg: u32) {
        if t.width == 0 || t.height == 0 || t.pixels.len() != (t.width * t.height * 4) as usize {
            return;
        }
        // Blend onto the row colour (StretchDIBits ignores alpha).
        let (br, bgc, bb) = brand::rgb_parts(bg);
        let mut px = t.pixels.clone();
        for p in px.as_chunks_mut::<4>().0 {
            let a = u32::from(p[3]);
            let blend =
                |c: u8, back: u8| ((u32::from(c) * a + u32::from(back) * (255 - a)) / 255) as u8;
            p[0] = blend(p[0], bb);
            p[1] = blend(p[1], bgc);
            p[2] = blend(p[2], br);
            p[3] = 255;
        }
        let (bw, bh) = (bx.right - bx.left, bx.bottom - bx.top);
        let s = (bw as f32 / t.width as f32).min(bh as f32 / t.height as f32);
        let (dw, dh) = (
            ((t.width as f32 * s).round() as i32).max(1),
            ((t.height as f32 * s).round() as i32).max(1),
        );
        let (dx, dy) = (bx.left + (bw - dw) / 2, bx.top + (bh - dh) / 2);
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: t.width as i32,
                biHeight: -(t.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: `px` holds width*height*4 bytes described by `bmi` and
        // outlives the call.
        unsafe {
            SetStretchBltMode(dc, HALFTONE);
            StretchDIBits(
                dc,
                dx,
                dy,
                dw,
                dh,
                0,
                0,
                t.width as i32,
                t.height as i32,
                Some(px.as_ptr().cast()),
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }

    fn draw_row(&self, dc: HDC, i: usize, top: i32) {
        let row = &self.rows[i];
        let bg = self.pal.surface_2;
        let inset = self.px(GAP);
        let rc = RECT {
            left: inset,
            top: top + self.px(2),
            right: self.width - inset,
            bottom: top + self.px(ROW_H) - self.px(2),
        };
        let row_bg = if i == self.sel {
            let c = mix(self.pal.primary, bg, 0.14);
            self.round(dc, rc, c, c, 8);
            // Accent bar on the start side.
            let bar_w = self.px(3);
            let x = self.mx(inset, bar_w);
            self.fill(
                dc,
                RECT {
                    left: x,
                    top: rc.top + self.px(10),
                    right: x + bar_w,
                    bottom: rc.bottom - self.px(10),
                },
                self.pal.primary,
            );
            c
        } else if self.hover == Some(i) {
            let c = mix(self.pal.text, bg, 0.06);
            self.round(dc, rc, c, c, 8);
            c
        } else {
            bg
        };

        let pad = self.px(12);
        let mut start = inset + pad;
        if let Some(t) = &row.thumb {
            let size = self.px(THUMB);
            let x = self.mx(start, size);
            let y = top + (self.px(ROW_H) - size) / 2;
            let bx = RECT {
                left: x,
                top: y,
                right: x + size,
                bottom: y + size,
            };
            self.round(dc, bx, row_bg, self.pal.border, 4);
            self.draw_thumb(dc, t, bx, row_bg);
            start += size + self.px(10);
        }
        let end_reserve = inset + pad + if row.pinned { self.px(PIN_W) } else { 0 };
        let text_w = (self.width - start - end_reserve).max(1);
        let x = self.mx(start, text_w);
        let title = RECT {
            left: x,
            top: top + self.px(7),
            right: x + text_w,
            bottom: top + self.px(28),
        };
        let detail = RECT {
            top: top + self.px(28),
            bottom: top + self.px(45),
            ..title
        };
        self.draw_text(
            dc,
            self.fonts.title,
            &row.title,
            title,
            self.pal.text,
            row.rtl,
            0,
        );
        self.draw_text(
            dc,
            self.fonts.detail,
            &row.detail,
            detail,
            self.pal.text_muted,
            self.rtl,
            0,
        );
        if row.pinned {
            let w = self.px(PIN_W);
            let x = self.mx(self.width - inset - pad - w, w);
            let rc = RECT {
                left: x,
                top,
                right: x + w,
                bottom: top + self.px(ROW_H),
            };
            self.draw_text(
                dc,
                self.fonts.icon,
                "\u{E718}",
                rc,
                self.pal.accent,
                false,
                DT_CENTER.0,
            );
        }
    }

    fn paint(&self, dc: HDC) {
        let all = RECT {
            left: 0,
            top: 0,
            right: self.width,
            bottom: self.height,
        };
        self.fill(dc, all, self.pal.surface_2);
        if !self.dwm_border {
            self.round(dc, all, self.pal.surface_2, self.pal.border, 0);
        }
        // SAFETY: plain DC state change for the text calls below.
        unsafe { SetBkMode(dc, TRANSPARENT) };

        // Search box with a magnifier glyph at the start.
        let sb = self.search_rect();
        self.round(dc, sb, self.pal.surface, self.pal.primary, 6);
        let icon_w = self.px(30);
        let ix = self.mx(self.px(PAD), icon_w);
        let icon = RECT {
            left: ix,
            right: ix + icon_w,
            ..sb
        };
        self.draw_text(
            dc,
            self.fonts.icon,
            "\u{E721}",
            icon,
            self.pal.text_muted,
            false,
            DT_CENTER.0,
        );

        let list = self.list_rect();
        if self.rows.is_empty() {
            let msg = if self.query.trim().is_empty() {
                &self.text.empty
            } else {
                &self.text.no_match
            };
            let rc = RECT {
                left: self.px(PAD * 2),
                right: self.width - self.px(PAD * 2),
                ..list
            };
            self.draw_text(
                dc,
                self.fonts.title,
                msg,
                rc,
                self.pal.text_muted,
                self.rtl,
                DT_CENTER.0,
            );
        } else {
            let row_h = self.px(ROW_H);
            for (n, i) in (self.scroll..self.rows.len())
                .take(self.visible_rows())
                .enumerate()
            {
                self.draw_row(dc, i, list.top + n as i32 * row_h);
            }
        }

        // Footer: a hairline and the key hints.
        let ft = self.height - self.px(FOOTER_H);
        self.fill(
            dc,
            RECT {
                left: 0,
                top: ft,
                right: self.width,
                bottom: ft + 1,
            },
            self.pal.border,
        );
        let hint = RECT {
            left: self.px(PAD + 2),
            top: ft,
            right: self.width - self.px(PAD + 2),
            bottom: self.height,
        };
        self.draw_text(
            dc,
            self.fonts.detail,
            &self.text.hint,
            hint,
            self.pal.text_muted,
            self.rtl,
            0,
        );
    }

    fn paint_window(&self) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: standard WM_PAINT handling with a double buffer: the memory
        // DC and bitmap are created, used and released inside this block.
        unsafe {
            let dc = BeginPaint(self.hwnd, &mut ps);
            let mem = CreateCompatibleDC(Some(dc));
            let bmp = CreateCompatibleBitmap(dc, self.width, self.height);
            let old = SelectObject(mem, HGDIOBJ(bmp.0));
            self.paint(mem);
            let _ = BitBlt(dc, 0, 0, self.width, self.height, Some(mem), 0, 0, SRCCOPY);
            SelectObject(mem, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = DeleteDC(mem);
            let _ = EndPaint(self.hwnd, &ps);
        }
    }

    fn paint_placeholder(&self) {
        // SAFETY: the edit control's DC, released below; the font is restored.
        unsafe {
            if GetWindowTextLengthW(self.edit) > 0 {
                return;
            }
            let dc = GetDC(Some(self.edit));
            let mut rc = RECT::default();
            let _ = ::windows::Win32::UI::WindowsAndMessaging::GetClientRect(self.edit, &mut rc);
            rc.left += self.px(2);
            rc.right -= self.px(2);
            SetBkMode(dc, TRANSPARENT);
            self.draw_text(
                dc,
                self.fonts.title,
                &self.text.placeholder,
                rc,
                self.pal.text_muted,
                self.rtl,
                0,
            );
            ReleaseDC(Some(self.edit), dc);
        }
    }
}

// ---------------------------------------------------------------------------
// Callbacks (never called while SESSION is borrowed)
// ---------------------------------------------------------------------------

fn run_query(q: &str) -> Vec<PopupRow> {
    let cb = QUERY.with(|c| c.borrow_mut().take());
    let Some(mut cb) = cb else {
        return Vec::new();
    };
    let rows = cb(q);
    QUERY.with(|c| {
        let mut slot = c.borrow_mut();
        if slot.is_none() && popup_is_open() {
            *slot = Some(cb);
        }
    });
    rows
}

fn run_action(a: PopupAction) {
    let cb = ACTION.with(|c| c.borrow_mut().take());
    if let Some(mut cb) = cb {
        cb(a);
        ACTION.with(|c| {
            let mut slot = c.borrow_mut();
            if slot.is_none() && popup_is_open() {
                *slot = Some(cb);
            }
        });
    }
}

fn refresh(keep_sel: bool) {
    let Some(q) = with(|s| s.query.clone()) else {
        return;
    };
    let rows = run_query(&q);
    with(|s| s.set_rows(rows, keep_sel));
}

fn selected() -> Option<PopupRow> {
    with(|s| s.rows.get(s.sel).cloned()).flatten()
}

/// Close the popup, give focus back to the target window, then report the
/// action (a paste) to the caller.
fn finish(action: Option<PopupAction>) {
    let Some(popup) = SESSION.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take())) else {
        return;
    };
    POPUP_HWND.with(|c| c.set(0));
    // SAFETY: `target` is checked with IsWindow; Samtix still owns the
    // foreground, so it may hand it back. Then our own popup is destroyed.
    unsafe {
        if let Some(t) = popup.target {
            let h = HWND(t.0 as *mut _);
            if IsWindow(Some(h)).as_bool() {
                let _ = SetForegroundWindow(h);
            }
        }
        let _ = DestroyWindow(popup.hwnd);
    }
    drop(popup);
    QUERY.with(|c| drop(c.borrow_mut().take()));
    let cb = ACTION.with(|c| c.borrow_mut().take());
    if let (Some(mut cb), Some(a)) = (cb, action) {
        cb(a);
    }
}

fn show_menu(at: Option<POINT>) {
    let Some((row, rtl, text)) = with(|s| (s.rows.get(s.sel).cloned(), s.rtl, s.text.clone()))
    else {
        return;
    };
    let Some(row) = row else { return };
    let mut pt = at.unwrap_or_default();
    if at.is_none() {
        // SAFETY: plain cursor query.
        let _ = unsafe { GetCursorPos(&mut pt) };
    }
    let hwnd = HWND(POPUP_HWND.with(Cell::get) as *mut _);
    // SAFETY: the menu is created, shown modally on our popup and destroyed
    // here. No popup state is borrowed while it runs its own message loop.
    let cmd = unsafe {
        let Ok(menu): std::result::Result<HMENU, _> = CreatePopupMenu() else {
            return;
        };
        let add = |id: u32, label: &str| {
            let _ = AppendMenuW(menu, MF_STRING, id as usize, &HSTRING::from(label));
        };
        add(MENU_PASTE, &text.menu_paste);
        add(MENU_PLAIN, &text.menu_paste_plain);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        add(
            MENU_PIN,
            if row.pinned {
                &text.menu_unpin
            } else {
                &text.menu_pin
            },
        );
        add(MENU_DELETE, &text.menu_delete);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        add(MENU_CLEAR, &text.menu_clear);
        let mut flags = TPM_RETURNCMD | TPM_RIGHTBUTTON;
        flags |= if rtl {
            TPM_LAYOUTRTL | TPM_RIGHTALIGN
        } else {
            TPM_LEFTALIGN
        };
        let cmd = TrackPopupMenu(menu, flags, pt.x, pt.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        cmd.0 as u32
    };
    match cmd {
        MENU_PASTE => finish(Some(PopupAction::Paste {
            id: row.id,
            plain: false,
        })),
        MENU_PLAIN => finish(Some(PopupAction::Paste {
            id: row.id,
            plain: true,
        })),
        MENU_PIN => {
            run_action(PopupAction::SetPinned {
                id: row.id,
                pinned: !row.pinned,
            });
            refresh(true);
        }
        MENU_DELETE => {
            run_action(PopupAction::Delete { id: row.id });
            refresh(true);
        }
        MENU_CLEAR => {
            run_action(PopupAction::ClearUnpinned);
            refresh(false);
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Window procedures
// ---------------------------------------------------------------------------

fn lparam_point(lparam: LPARAM) -> (i32, i32) {
    (
        i32::from(lparam.0 as u16 as i16),
        i32::from((lparam.0 >> 16) as u16 as i16),
    )
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            if with(|s| s.paint_window()).is_some() {
                return LRESULT(0);
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut _);
            if let Some(b) = with(|s| {
                // SAFETY: the DC handed to us for the edit control.
                unsafe {
                    SetTextColor(hdc, colorref(s.pal.text));
                    SetBkColor(hdc, colorref(s.pal.surface));
                }
                s.search_brush.0 as isize
            }) {
                return LRESULT(b);
            }
        }
        WM_COMMAND if (wparam.0 >> 16) as u32 == EN_CHANGE => {
            let q = with(|s| {
                // SAFETY: reading our own edit control's text into a buffer
                // of the reported length.
                unsafe {
                    let n = GetWindowTextLengthW(s.edit).max(0) as usize;
                    let mut buf = vec![0u16; n + 1];
                    let got = GetWindowTextW(s.edit, &mut buf).max(0) as usize;
                    String::from_utf16_lossy(&buf[..got.min(n)])
                }
            });
            if let Some(q) = q {
                with(|s| s.query = q);
                refresh(false);
            }
            return LRESULT(0);
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                post(WM_CANCEL, 0);
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let (_, y) = lparam_point(lparam);
            with(|s| {
                if !s.tracking {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: s.hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: an initialised struct for our own window.
                    s.tracking = unsafe { TrackMouseEvent(&mut tme) }.is_ok();
                }
                let h = s.row_at(y);
                if h != s.hover {
                    s.hover = h;
                    s.invalidate();
                }
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with(|s| {
                s.tracking = false;
                if s.hover.take().is_some() {
                    s.invalidate();
                }
            });
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = (wparam.0 >> 16) as u16 as i16;
            with(|s| {
                let n = s.rows.len().saturating_sub(s.visible_rows());
                s.scroll = if delta > 0 {
                    s.scroll.saturating_sub(3)
                } else {
                    (s.scroll + 3).min(n)
                };
                s.invalidate();
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (_, y) = lparam_point(lparam);
            if let Some(Some(id)) = with(|s| s.row_at(y).map(|i| s.rows[i].id)) {
                let plain = key_down(VK_SHIFT.0);
                finish(Some(PopupAction::Paste { id, plain }));
            }
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            let (_, y) = lparam_point(lparam);
            let hit = with(|s| {
                let i = s.row_at(y)?;
                s.sel = i;
                s.invalidate();
                Some(())
            })
            .flatten();
            if hit.is_some() {
                show_menu(None);
            }
            return LRESULT(0);
        }
        WM_PASTE_SEL => {
            if let Some(row) = selected() {
                finish(Some(PopupAction::Paste {
                    id: row.id,
                    plain: wparam.0 != 0,
                }));
            }
            return LRESULT(0);
        }
        WM_CANCEL => {
            finish(None);
            return LRESULT(0);
        }
        WM_PIN_SEL => {
            if let Some(row) = selected() {
                run_action(PopupAction::SetPinned {
                    id: row.id,
                    pinned: !row.pinned,
                });
                refresh(true);
            }
            return LRESULT(0);
        }
        WM_DELETE_SEL => {
            if let Some(row) = selected() {
                run_action(PopupAction::Delete { id: row.id });
                refresh(true);
            }
            return LRESULT(0);
        }
        WM_MENU_SEL => {
            let at = with(|s| {
                let list = s.list_rect();
                let y = list.top
                    + (s.sel.saturating_sub(s.scroll) as i32) * s.px(ROW_H)
                    + s.px(ROW_H) / 2;
                let x = s.mx(s.px(40), 0);
                let mut pt = POINT { x, y };
                // SAFETY: converting a point of our own window.
                let _ = unsafe { ::windows::Win32::Graphics::Gdi::ClientToScreen(s.hwnd, &mut pt) };
                pt
            });
            show_menu(at);
            return LRESULT(0);
        }
        WM_MOVE_SEL => {
            let delta = wparam.0 as isize;
            with(|s| {
                let d = match delta {
                    2 => s.visible_rows() as isize,
                    -2 => -(s.visible_rows() as isize),
                    d => d,
                };
                s.move_sel(d);
            });
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: forwarding unhandled messages with the original arguments.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let shift = key_down(VK_SHIFT.0);
            let ctrl = key_down(VK_CONTROL.0);
            // SAFETY: plain length query on this control.
            let empty = unsafe { GetWindowTextLengthW(hwnd) } == 0;
            let handled = match vk {
                v if v == VK_DOWN.0 => {
                    post(WM_MOVE_SEL, 1);
                    true
                }
                v if v == VK_UP.0 => {
                    post(WM_MOVE_SEL, (-1isize) as usize);
                    true
                }
                v if v == VK_NEXT.0 => {
                    post(WM_MOVE_SEL, 2);
                    true
                }
                v if v == VK_PRIOR.0 => {
                    post(WM_MOVE_SEL, (-2isize) as usize);
                    true
                }
                v if v == VK_RETURN.0 => {
                    post(WM_PASTE_SEL, usize::from(shift));
                    true
                }
                v if v == VK_ESCAPE.0 => {
                    post(WM_CANCEL, 0);
                    true
                }
                v if v == VK_DELETE.0 && (shift || empty) => {
                    post(WM_DELETE_SEL, 0);
                    true
                }
                v if v == u16::from(b'P') && ctrl => {
                    post(WM_PIN_SEL, 0);
                    true
                }
                v if v == VK_APPS.0 => {
                    post(WM_MENU_SEL, 0);
                    true
                }
                _ => false,
            };
            if handled {
                return LRESULT(0);
            }
        }
        WM_SYSKEYDOWN if wparam.0 as u16 == VK_F10.0 && key_down(VK_SHIFT.0) => {
            post(WM_MENU_SEL, 0);
            return LRESULT(0);
        }
        // Enter, Esc and Ctrl+P would otherwise beep in a single-line edit.
        WM_CHAR if matches!(wparam.0, 0x0D | 0x0A | 0x1B | 0x10) => return LRESULT(0),
        WM_MOUSEWHEEL => {
            let parent = POPUP_HWND.with(Cell::get);
            if parent != 0 {
                // SAFETY: forwarding to our own popup window.
                unsafe {
                    SendMessageW(HWND(parent as *mut _), msg, Some(wparam), Some(lparam));
                }
            }
            return LRESULT(0);
        }
        WM_PAINT => {
            // SAFETY: default painting first, then the placeholder on top.
            let r = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
            with(|s| s.paint_placeholder());
            return r;
        }
        WM_NCDESTROY => {
            // SAFETY: removing our own subclass as the documentation asks.
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(edit_proc), 1);
            }
        }
        _ => {}
    }
    // SAFETY: forwarding to the next procedure in the subclass chain.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

// ---------------------------------------------------------------------------
// Public API (see `crate::clipboard_tool`)
// ---------------------------------------------------------------------------

pub fn popup_is_open() -> bool {
    POPUP_HWND.with(Cell::get) != 0
}

pub fn close_popup() {
    post(WM_CANCEL, 0);
}

pub fn show_popup(options: PopupOptions) -> Result<()> {
    let started = Instant::now();
    if popup_is_open() {
        finish(None);
    }
    let PopupOptions {
        rtl,
        dark,
        text,
        target,
        anchor,
        query,
        on_action,
    } = options;
    let pal = if dark { brand::DARK } else { brand::LIGHT };
    let (work, dpi) = work_area_at(anchor);
    let (width, height) = (scale(WIDTH, dpi), scale(HEIGHT, dpi));
    let at = place_popup(anchor, (width, height), work, rtl, scale(8, dpi));

    // SAFETY: class registration and window creation with static names and
    // valid procedures; every handle created here is owned by the `Popup`
    // stored below and released in `finish` / `Drop`.
    let (hwnd, edit, dwm_border) = unsafe {
        let hinstance = GetModuleHandleW(None).map_err(os_err)?;
        let class = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            lpszClassName: CLASS_NAME,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS_NAME,
            w!("Samtix"),
            WS_POPUP,
            at.x,
            at.y,
            width,
            height,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .map_err(os_err)?;
        // Windows 11: rounded corners and a themed border.
        let pref = DWMWCP_ROUND;
        let rounded = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&pref).cast(),
            size_of_val(&pref) as u32,
        )
        .is_ok();
        let border = colorref(pal.border);
        let dwm_border = rounded
            && DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                std::ptr::from_ref(&border).cast(),
                size_of::<COLORREF>() as u32,
            )
            .is_ok();

        let mut style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        let mut ex = WINDOW_EX_STYLE(0);
        if rtl {
            style |= WINDOW_STYLE(ES_RIGHT as u32);
            ex |= WS_EX_RTLREADING | WS_EX_RIGHT;
        }
        let edit = match CreateWindowExW(
            ex,
            w!("EDIT"),
            PCWSTR::null(),
            style,
            0,
            0,
            1,
            1,
            Some(hwnd),
            None,
            Some(hinstance.into()),
            None,
        ) {
            Ok(e) => e,
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                return Err(os_err(e));
            }
        };
        let _ = SetWindowSubclass(edit, Some(edit_proc), 1, 0);
        (hwnd, edit, dwm_border)
    };

    let fonts = Fonts::new(dpi);
    // SAFETY: a brush owned by the popup state (deleted in its Drop); the
    // font handle stays valid for the lifetime of the edit control.
    let search_brush = unsafe {
        SendMessageW(
            edit,
            WM_SETFONT,
            Some(WPARAM(fonts.title.0 as usize)),
            Some(LPARAM(0)),
        );
        CreateSolidBrush(colorref(pal.surface))
    };
    let popup = Popup {
        hwnd,
        edit,
        dpi,
        width,
        height,
        rtl,
        pal,
        text,
        rows: Vec::new(),
        query: String::new(),
        sel: 0,
        hover: None,
        scroll: 0,
        fonts,
        search_brush,
        target,
        dwm_border,
        tracking: false,
    };
    // Edit box inside the search field, after the magnifier glyph.
    let sb = popup.search_rect();
    let inset_start = popup.px(34);
    let inset_end = popup.px(10);
    let edit_h = popup.px(22);
    let edit_w = (sb.right - sb.left - inset_start - inset_end).max(1);
    let ex = popup.mx(popup.px(PAD) + inset_start, edit_w);
    let ey = sb.top + (sb.bottom - sb.top - edit_h) / 2;
    // SAFETY: positioning our own child control.
    unsafe {
        let _ = ::windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
            edit,
            None,
            ex,
            ey,
            edit_w,
            edit_h,
            ::windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
                | ::windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
        );
    }

    QUERY.with(|c| *c.borrow_mut() = Some(query));
    ACTION.with(|c| *c.borrow_mut() = Some(on_action));
    POPUP_HWND.with(|c| c.set(hwnd.0 as isize));
    SESSION.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            *s = Some(popup);
        }
    });
    if !popup_is_open() || with(|_| ()).is_none() {
        finish(None);
        return Err(PlatformError::Os("popup state busy".into()));
    }
    refresh(false);

    // SAFETY: showing and focusing our own window; the hotkey press gave
    // Samtix the right to take the foreground.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(edit));
        let _ = UpdateWindow(hwnd);
    }
    let rows = with(|s| s.rows.len()).unwrap_or(0);
    tracing::info!(
        latency_us = started.elapsed().as_micros() as u64,
        rows,
        "clipboard popup visible"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Point;

    #[test]
    fn colour_mix() {
        assert_eq!(mix(0xFFFFFF, 0x000000, 1.0), 0xFFFFFF);
        assert_eq!(mix(0xFFFFFF, 0x000000, 0.0), 0x000000);
        assert_eq!(mix(0xFF0000, 0x0000FF, 0.5), 0x800080);
    }

    fn rows(n: usize) -> Vec<PopupRow> {
        (0..n)
            .map(|i| PopupRow {
                id: i as u64 + 1,
                title: format!("Samtix test item {i}"),
                detail: "Text · now".into(),
                pinned: i == 1,
                rtl: false,
                thumb: (i == 2).then(|| PopupThumb {
                    width: 2,
                    height: 2,
                    pixels: [0, 0, 255, 255].repeat(4),
                }),
            })
            .collect()
    }

    /// Opens the real popup with test rows (no clipboard access), measures
    /// the time to the first painted frame, checks filtering and closes it.
    /// `cargo test -p samtix-platform --release popup_live -- --ignored --nocapture`
    #[test]
    #[ignore = "opens a window on the desktop"]
    fn popup_live() {
        for rtl in [false, true] {
            let all = rows(30);
            let shown = std::rc::Rc::new(RefCell::new(Vec::<String>::new()));
            let log = std::rc::Rc::clone(&shown);
            let t = Instant::now();
            show_popup(PopupOptions {
                rtl,
                dark: rtl,
                text: PopupText {
                    placeholder: "Search".into(),
                    hint: "Enter paste".into(),
                    ..Default::default()
                },
                target: None,
                anchor: Point { x: 300, y: 300 },
                query: Box::new(move |q| {
                    log.borrow_mut().push(q.to_owned());
                    all.iter()
                        .filter(|r| r.title.contains(q))
                        .cloned()
                        .collect()
                }),
                on_action: Box::new(|_| {}),
            })
            .expect("show");
            let elapsed = t.elapsed();
            println!("popup (rtl={rtl}) first frame after {elapsed:?}");
            assert!(popup_is_open());
            assert_eq!(with(|s| s.rows.len()), Some(30));
            with(|s| s.query = "item 2".into());
            refresh(false);
            assert_eq!(with(|s| s.rows.len()), Some(11), "2 and 20..29");
            with(|s| s.move_sel(5));
            assert_eq!(with(|s| s.sel), Some(5));
            finish(None);
            assert!(!popup_is_open());
            assert!(elapsed.as_millis() < 150, "popup took {elapsed:?}");
            assert_eq!(shown.borrow().len(), 2);
        }
    }
}
