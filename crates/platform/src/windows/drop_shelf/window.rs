//! The shelf window: a small always-on-top GDI card on its own OLE thread.
//!
//! It never takes the focus (`WS_EX_NOACTIVATE`), so opening it in the
//! middle of a drag, or clicking its buttons, leaves the user's window
//! active. Header: the "drag all" handle with a count badge, the title and
//! item count, Clear and Close. Below: one row per item (thumbnail or icon,
//! name, × on hover), or a drop area while empty. Right-to-left languages
//! mirror the layout; colors follow the Windows light/dark app setting.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use ::windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmSetWindowAttribute,
};
use ::windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, AlphaBlend, BITMAP, BLENDFUNCTION, BeginPaint, BitBlt,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateFontW, DEFAULT_CHARSET,
    DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_RIGHT, DT_RTLREADING, DT_SINGLELINE, DT_VCENTER,
    DeleteDC, DeleteObject, EndPaint, GetObjectW, HBITMAP, HDC, HFONT, HGDIOBJ, InvalidateRect,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY, ScreenToClient, SelectObject,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::Ole::{
    DROPEFFECT_NONE, IDropTarget, OleInitialize, OleUninitialize, RegisterDragDrop, RevokeDragDrop,
};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use ::windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SHDoDragDrop, SIIGBF_RESIZETOFIT,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CS_DBLCLKS, CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
    GetCursorPos, GetMessageW, GetSystemMetrics, GetWindowRect, HTCAPTION, HTCLIENT, HWND_TOPMOST,
    IDC_ARROW, LoadCursorW, MA_NOACTIVATE, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
    SM_CXDRAG, SM_CYDRAG, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowPos, SetWindowTextW,
    TranslateMessage, WM_APP, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST,
    WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use ::windows::core::{HSTRING, PCWSTR, w};
use samtix_core::brand::Palette;

use super::super::screenshot::gdi::{self, Dib, Font};
use super::ole::{self, DropSink, DropTarget, OUT_EFFECTS};
use super::{Cmd, DRAGGING_OUT};
use crate::drop_shelf::{
    self as facade, Added, Hit, Layout, ShelfEvent, ShelfHandler, ShelfOptions, ShelfView,
};
use crate::{Point, Rect};

const CLASS_NAME: PCWSTR = w!("SamtixDropShelf");
/// Posted when commands are queued for the window.
pub(super) const WM_CMD: u32 = WM_APP + 72;
/// `WM_MOUSELEAVE` (declared in the common-controls headers).
const WM_MOUSELEAVE: u32 = 0x02A3;
const MK_LBUTTON: usize = 0x0001;

// Segoe MDL2 Assets glyphs (Windows 10 and 11).
const GLYPH_BOX: &str = "\u{E7B8}";
const GLYPH_CLEAR: &str = "\u{E74D}";
const GLYPH_CLOSE: &str = "\u{E711}";
const GLYPH_DROP: &str = "\u{E896}";
const GLYPH_FILE: &str = "\u{E8A5}";

fn point(lparam: LPARAM) -> Point {
    Point {
        x: i32::from((lparam.0 & 0xFFFF) as u16 as i16),
        y: i32::from(((lparam.0 >> 16) & 0xFFFF) as u16 as i16),
    }
}

/// A font of the icon set.
struct GlyphFont(HFONT);

impl GlyphFont {
    fn new(dip: i32, dpi: u32) -> Self {
        // SAFETY: plain font creation with a static face name; deleted in Drop.
        Self(unsafe {
            CreateFontW(
                -gdi::scale(dip, dpi),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe MDL2 Assets"),
            )
        })
    }

    /// As a `gdi::Font` view for the text helpers (not owned).
    fn draw(&self, dc: HDC, r: Rect, glyph: &str, rgb: u32) {
        let f = std::mem::ManuallyDrop::new(Font(self.0));
        gdi::text(
            dc,
            &f,
            r,
            glyph,
            rgb,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }
}

impl Drop for GlyphFont {
    fn drop(&mut self) {
        // SAFETY: created in `new`; the draw helpers restore the previous
        // font, so it is not selected anywhere.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.0.0));
        }
    }
}

struct Fonts {
    title: Font,
    body: Font,
    small: Font,
    badge: Font,
    glyph: GlyphFont,
    glyph_big: GlyphFont,
}

impl Fonts {
    fn new(dpi: u32) -> Self {
        Self {
            title: Font::new(13, 600, dpi),
            body: Font::new(12, 400, dpi),
            small: Font::new(11, 400, dpi),
            badge: Font::new(9, 700, dpi),
            glyph: GlyphFont::new(14, dpi),
            glyph_big: GlyphFont::new(26, dpi),
        }
    }
}

/// A thumbnail or icon of an item, selected into its own memory DC.
struct Thumb {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    width: i32,
    height: i32,
    alpha: bool,
}

impl Drop for Thumb {
    fn drop(&mut self) {
        // SAFETY: restoring the DC's original bitmap, then deleting what
        // `load_thumb` created.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
        }
    }
}

/// The shell's thumbnail (pictures, videos, documents) or icon of `path`.
fn load_thumb(path: &std::path::Path, size: i32) -> Option<Thumb> {
    // SAFETY: COM is initialized on this thread (OleInitialize). The bitmap
    // returned by GetImage is ours; it is either kept in `Thumb` (deleted in
    // its Drop) or deleted here. Pixel access stays inside the DIB section
    // described by GetObjectW.
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).ok()?;
        let bitmap = factory
            .GetImage(SIZE { cx: size, cy: size }, SIIGBF_RESIZETOFIT)
            .ok()?;
        let mut bm = BITMAP::default();
        let got = GetObjectW(
            HGDIOBJ(bitmap.0),
            size_of::<BITMAP>() as i32,
            Some(std::ptr::from_mut(&mut bm).cast()),
        );
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight == 0 {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            return None;
        }
        let (width, height) = (bm.bmWidth, bm.bmHeight.abs());
        // Thumbnails of photos come without alpha (all zero): draw them
        // opaque. Icons carry premultiplied alpha.
        let mut alpha = false;
        if bm.bmBitsPixel == 32 && !bm.bmBits.is_null() {
            let n = (width * height) as usize * 4;
            let px = std::slice::from_raw_parts(bm.bmBits.cast::<u8>(), n);
            alpha = px.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
        }
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            return None;
        }
        let old = SelectObject(dc, HGDIOBJ(bitmap.0));
        Some(Thumb {
            dc,
            bitmap,
            old,
            width,
            height,
            alpha,
        })
    }
}

struct Win {
    hwnd: HWND,
    options: ShelfOptions,
    view: ShelfView,
    handler: ShelfHandler,
    pal: Palette,
    dpi: u32,
    fonts: Fonts,
    layout: Layout,
    first: usize,
    hover: Hit,
    drop_hover: bool,
    tracking: bool,
    /// Left button pressed on something draggable: start point and items.
    press: Option<(Point, Vec<u64>)>,
    thumbs: HashMap<PathBuf, Option<Thumb>>,
}

thread_local! {
    static WIN: RefCell<Option<Win>> = const { RefCell::new(None) };
}

fn with_win<R>(f: impl FnOnce(&mut Win) -> R) -> Option<R> {
    WIN.with(|w| w.try_borrow_mut().ok()?.as_mut().map(f))
}

fn invalidate(hwnd: HWND) {
    // SAFETY: our own window.
    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

/// Hand an event to the module, outside any borrow of the window state.
fn emit(ev: ShelfEvent) {
    if let Some(h) = with_win(|w| w.handler.clone()) {
        h(ev);
    }
}

fn cursor() -> POINT {
    let mut p = POINT::default();
    // SAFETY: plain query into a local.
    let _ = unsafe { GetCursorPos(&mut p) };
    p
}

impl Win {
    fn s(&self, v: i32) -> i32 {
        gdi::scale(v, self.dpi)
    }

    fn relayout(&mut self) {
        self.layout = Layout::new(
            self.dpi,
            self.options.rtl,
            self.view.entries.len(),
            self.first,
        );
        self.first = self.layout.first;
    }

    fn set_dpi(&mut self, dpi: u32) {
        if dpi != self.dpi {
            self.dpi = dpi;
            self.fonts = Fonts::new(dpi);
            self.thumbs.clear();
        }
    }

    /// Resize to the layout, keeping the top-left corner (moved up when the
    /// shelf would leave the work area).
    fn fit(&mut self, at: Option<POINT>) {
        let mut r = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetWindowRect(self.hwnd, &mut r) };
        let (w, h) = (self.layout.width, self.layout.height);
        let pos = match at {
            Some(c) => {
                let (_, work, _) = gdi::monitor_at(c);
                facade::place(Point { x: c.x, y: c.y }, (w, h), work, self.s(18))
            }
            None => {
                let (_, work, _) = gdi::monitor_at(POINT {
                    x: r.left,
                    y: r.top,
                });
                let y = r.top.min(work.y + work.height - h).max(work.y);
                Point { x: r.left, y }
            }
        };
        // SAFETY: our own window; shown without activation.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                pos.x,
                pos.y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        invalidate(self.hwnd);
    }

    fn show(
        &mut self,
        options: ShelfOptions,
        view: ShelfView,
        at: Option<Point>,
        handler: ShelfHandler,
    ) {
        if options.texts.title != self.options.texts.title {
            // SAFETY: our own window; the title is for screen readers.
            let _ =
                unsafe { SetWindowTextW(self.hwnd, &HSTRING::from(options.texts.title.as_str())) };
        }
        self.options = options;
        self.handler = handler;
        self.pal = gdi::palette();
        let c = at.map_or_else(cursor, |p| POINT { x: p.x, y: p.y });
        let (_, _, dpi) = gdi::monitor_at(c);
        self.set_dpi(dpi);
        self.set_view(view);
        self.relayout();
        self.fit(Some(c));
    }

    fn set_view(&mut self, view: ShelfView) {
        let keep: std::collections::HashSet<&PathBuf> =
            view.entries.iter().map(|e| &e.path).collect();
        self.thumbs.retain(|p, _| keep.contains(p));
        self.view = view;
        if !self.view.entries.iter().any(|e| {
            self.press
                .as_ref()
                .is_some_and(|(_, ids)| ids.contains(&e.id))
        }) {
            self.press = None;
        }
    }

    fn thumb(&mut self, path: &std::path::Path) -> Option<&Thumb> {
        let size = self.s(32);
        self.thumbs
            .entry(path.to_path_buf())
            .or_insert_with(|| load_thumb(path, size))
            .as_ref()
    }

    fn button_bg(&self, hit: Hit) -> u32 {
        if self.hover == hit {
            gdi::mix(self.pal.surface_2, self.pal.text, 0.10)
        } else {
            self.pal.surface_2
        }
    }

    fn paint(&mut self, dc: HDC) {
        let pal = self.pal;
        let l = self.layout.clone();
        let all = Rect {
            x: 0,
            y: 0,
            width: l.width,
            height: l.height,
        };
        let edge = if self.drop_hover {
            pal.primary
        } else {
            pal.border
        };
        let t = if self.drop_hover { self.s(2) } else { 1 };
        gdi::fill(dc, all, edge);
        gdi::fill(dc, crate::screenshot::inflate(all, -t), pal.surface_2);

        let rtl = self.options.rtl;
        let text_flags = if rtl {
            DT_RIGHT | DT_RTLREADING
        } else {
            DT_LEFT
        };
        let n = self.view.entries.len();

        // Handle with the count badge.
        let handle_bg = if n == 0 {
            pal.surface
        } else if self.hover == Hit::Handle {
            gdi::mix(pal.surface, pal.primary, 0.18)
        } else {
            gdi::mix(pal.surface, pal.primary, 0.08)
        };
        gdi::fill_round(dc, l.handle, self.s(8), handle_bg);
        let handle_fg = if n == 0 { pal.text_muted } else { pal.primary };
        self.fonts.glyph.draw(dc, l.handle, GLYPH_BOX, handle_fg);
        if n > 0 {
            let label = if n > 99 {
                "99+".to_owned()
            } else {
                n.to_string()
            };
            let (tw, _) = gdi::measure(dc, &self.fonts.badge, &label);
            let bh = self.s(16);
            let bw = (tw + self.s(8)).max(bh);
            let badge = Rect {
                x: if rtl {
                    l.handle.x - self.s(4)
                } else {
                    l.handle.x + l.handle.width - bw + self.s(4)
                },
                y: l.handle.y - self.s(4),
                width: bw,
                height: bh,
            };
            gdi::fill_round(dc, badge, bh / 2, pal.primary);
            gdi::text(
                dc,
                &self.fonts.badge,
                badge,
                &label,
                0xFFFFFF,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }

        // Title and count (or the drop hint while dragging over).
        gdi::text(
            dc,
            &self.fonts.title,
            l.title,
            &self.options.texts.title,
            pal.text,
            text_flags | DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER,
        );
        let (sub, sub_color) = if self.drop_hover && n > 0 {
            (&self.options.texts.drop_here, pal.primary)
        } else {
            (&self.view.count_text, pal.text_muted)
        };
        gdi::text(
            dc,
            &self.fonts.small,
            l.count,
            sub,
            sub_color,
            text_flags | DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER,
        );

        // Buttons.
        if n > 0 {
            gdi::fill_round(dc, l.clear, self.s(6), self.button_bg(Hit::Clear));
            self.fonts.glyph.draw(dc, l.clear, GLYPH_CLEAR, pal.text);
        }
        gdi::fill_round(dc, l.close, self.s(6), self.button_bg(Hit::Close));
        self.fonts.glyph.draw(dc, l.close, GLYPH_CLOSE, pal.text);

        if n == 0 {
            let area_bg = if self.drop_hover {
                gdi::mix(pal.surface_2, pal.primary, 0.10)
            } else {
                pal.surface
            };
            let area_edge = if self.drop_hover {
                pal.primary
            } else {
                pal.border
            };
            gdi::card(dc, l.list, self.s(8), 1, area_edge, area_bg);
            let glyph_r = Rect {
                height: l.list.height / 2 + self.s(6),
                ..l.list
            };
            self.fonts.glyph_big.draw(
                dc,
                glyph_r,
                GLYPH_DROP,
                if self.drop_hover {
                    pal.primary
                } else {
                    pal.text_muted
                },
            );
            let text_r = Rect {
                x: l.list.x + self.s(8),
                y: l.list.y + l.list.height / 2 + self.s(4),
                width: l.list.width - self.s(16),
                height: self.s(20),
            };
            let msg = if self.drop_hover {
                &self.options.texts.drop_here
            } else {
                &self.options.texts.empty
            };
            let flags = DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_VCENTER;
            gdi::text(
                dc,
                &self.fonts.body,
                text_r,
                msg,
                pal.text_muted,
                if rtl { flags | DT_RTLREADING } else { flags },
            );
            return;
        }

        for r in &l.rows {
            let Some(entry) = self.view.entries.get(r.index).cloned() else {
                continue;
            };
            let hovered = matches!(self.hover, Hit::Row(i) | Hit::RowRemove(i) if i == r.index);
            if hovered {
                gdi::fill_round(
                    dc,
                    r.row,
                    self.s(6),
                    gdi::mix(pal.surface_2, pal.text, 0.06),
                );
            }
            let icon = r.icon;
            let glyph = self.fonts.glyph.0;
            match self.thumb(&entry.path) {
                Some(t) => {
                    let f = (icon.width as f32 / t.width.max(1) as f32)
                        .min(icon.height as f32 / t.height.max(1) as f32)
                        .min(1.0);
                    let (w, h) = (
                        ((t.width as f32 * f).round() as i32).max(1),
                        ((t.height as f32 * f).round() as i32).max(1),
                    );
                    let (x, y) = (
                        icon.x + (icon.width - w) / 2,
                        icon.y + (icon.height - h) / 2,
                    );
                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: 255,
                        AlphaFormat: if t.alpha { AC_SRC_ALPHA as u8 } else { 0 },
                    };
                    // SAFETY: blending from the thumbnail's own memory DC
                    // into the back buffer, inside both bitmaps.
                    unsafe {
                        let _ = AlphaBlend(dc, x, y, w, h, t.dc, 0, 0, t.width, t.height, blend);
                    }
                }
                None => {
                    let g = std::mem::ManuallyDrop::new(GlyphFont(glyph));
                    g.draw(dc, icon, GLYPH_FILE, pal.text_muted);
                }
            }
            let name = facade::display_name(&entry.path);
            // File names read left to right; aligned to the layout's side.
            gdi::text(
                dc,
                &self.fonts.body,
                r.name,
                &name,
                pal.text,
                (if rtl { DT_RIGHT } else { DT_LEFT })
                    | DT_SINGLELINE
                    | DT_END_ELLIPSIS
                    | DT_VCENTER,
            );
            if hovered {
                if self.hover == Hit::RowRemove(r.index) {
                    gdi::fill_round(
                        dc,
                        r.remove,
                        self.s(5),
                        gdi::mix(pal.surface_2, pal.text, 0.14),
                    );
                }
                self.fonts
                    .glyph
                    .draw(dc, r.remove, GLYPH_CLOSE, pal.text_muted);
            }
        }
    }
}

fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: BeginPaint/EndPaint pair on our own window during WM_PAINT;
    // the back buffer outlives the final copy.
    unsafe {
        let hdc = BeginPaint(hwnd, &mut ps);
        if let Some((w, h)) = with_win(|win| (win.layout.width, win.layout.height))
            && let Ok(bb) = Dib::new(w, h)
        {
            with_win(|win| win.paint(bb.dc));
            let _ = BitBlt(hdc, 0, 0, w, h, Some(bb.dc), 0, 0, SRCCOPY);
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

fn set_hover(hit: Hit) {
    let changed = with_win(|w| {
        let changed = w.hover != hit;
        w.hover = hit;
        if !w.tracking {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: w.hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: the struct is fully initialized with its own size.
            w.tracking = unsafe { TrackMouseEvent(&mut tme) }.is_ok();
        }
        changed.then_some(w.hwnd)
    })
    .flatten();
    if let Some(h) = changed {
        invalidate(h);
    }
}

/// Drag `ids` out of the shelf (copy or link only).
fn drag_out(hwnd: HWND, ids: Vec<u64>) {
    let paths: Vec<PathBuf> = with_win(|w| {
        w.view
            .entries
            .iter()
            .filter(|e| ids.contains(&e.id))
            .map(|e| e.path.clone())
            .collect()
    })
    .unwrap_or_default();
    let Some(data) = ole::data_object(&paths) else {
        tracing::warn!("drop shelf: nothing to drag (files missing?)");
        return;
    };
    DRAGGING_OUT.store(true, Ordering::SeqCst);
    // SAFETY: modal OLE drag loop on this (OLE-initialized) thread, started
    // while the left button is down; the shell supplies the drop source.
    let result = unsafe { SHDoDragDrop(Some(hwnd), &data, None, OUT_EFFECTS) };
    DRAGGING_OUT.store(false, Ordering::SeqCst);
    match result {
        Ok(effect) if effect != DROPEFFECT_NONE => emit(ShelfEvent::DraggedOut(ids)),
        Ok(_) => {}
        Err(e) => tracing::warn!("drop shelf: drag failed: {e}"),
    }
}

fn on_button_down(hwnd: HWND, p: Point) {
    let Some((hit, ids_all, l)) = with_win(|w| {
        (
            w.layout.hit(p),
            w.view.entries.iter().map(|e| e.id).collect::<Vec<_>>(),
            w.view.entries.clone(),
        )
    }) else {
        return;
    };
    match hit {
        Hit::Close => {
            // SAFETY: our own window, on its thread.
            let _ = unsafe { DestroyWindow(hwnd) };
        }
        Hit::Clear => emit(ShelfEvent::Clear),
        Hit::RowRemove(i) => {
            if let Some(e) = l.get(i) {
                emit(ShelfEvent::Remove(vec![e.id]));
            }
        }
        Hit::Handle | Hit::Row(_) => {
            let ids = match hit {
                Hit::Row(i) => l.get(i).map(|e| vec![e.id]).unwrap_or_default(),
                _ => ids_all,
            };
            if !ids.is_empty() {
                with_win(|w| w.press = Some((p, ids)));
                // SAFETY: capturing the mouse for our own window until the
                // button is released or the drag starts.
                unsafe {
                    SetCapture(hwnd);
                }
            }
        }
        _ => {}
    }
}

fn on_mouse_move(hwnd: HWND, p: Point, buttons: usize) {
    let hit = with_win(|w| w.layout.hit(p)).unwrap_or(Hit::None);
    set_hover(hit);
    let start = with_win(|w| {
        let (p0, _) = w.press.as_ref()?;
        if buttons & MK_LBUTTON == 0 {
            w.press = None;
            return None;
        }
        // SAFETY: plain metrics queries.
        let (dx, dy) = unsafe { (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG)) };
        if (p.x - p0.x).abs() < dx.max(1) && (p.y - p0.y).abs() < dy.max(1) {
            return None;
        }
        w.press.take().map(|(_, ids)| ids)
    })
    .flatten();
    if let Some(ids) = start {
        // SAFETY: releasing our own capture before the OLE loop takes over.
        let _ = unsafe { ReleaseCapture() };
        drag_out(hwnd, ids);
    }
}

fn handle_cmds(hwnd: HWND) {
    for cmd in super::take_cmds() {
        match cmd {
            Cmd::Show {
                options,
                view,
                at,
                handler,
            } => {
                with_win(|w| w.show(*options, view, at, handler));
            }
            Cmd::View(view) => {
                with_win(|w| {
                    w.set_view(view);
                    w.relayout();
                    w.fit(None);
                });
            }
            Cmd::Close => {
                // SAFETY: our own window, on its thread.
                let _ = unsafe { DestroyWindow(hwnd) };
                return;
            }
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => {
            let mut pt = point(lparam);
            let mut p = POINT { x: pt.x, y: pt.y };
            // SAFETY: converting a screen point for our own window.
            let _ = unsafe { ScreenToClient(hwnd, &mut p) };
            pt = Point { x: p.x, y: p.y };
            match with_win(|w| w.layout.hit(pt)) {
                Some(Hit::Caption) => LRESULT(HTCAPTION as isize),
                Some(_) => LRESULT(HTCLIENT as isize),
                // SAFETY: default handling.
                None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
            }
        }
        WM_MOUSEMOVE => {
            on_mouse_move(hwnd, point(lparam), wparam.0);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_win(|w| {
                w.tracking = false;
                w.hover = Hit::None;
            });
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            on_button_down(hwnd, point(lparam));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if with_win(|w| w.press.take()).flatten().is_some() {
                // SAFETY: releasing the capture taken on button down.
                let _ = unsafe { ReleaseCapture() };
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let p = point(lparam);
            let path = with_win(|w| match w.layout.hit(p) {
                Hit::Row(i) => w.view.entries.get(i).map(|e| e.path.clone()),
                _ => None,
            })
            .flatten();
            if let Some(p) = path
                && let Err(e) = super::super::open_path(&p)
            {
                tracing::warn!("drop shelf: cannot open {}: {e}", p.display());
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = i32::from((wparam.0 >> 16) as u16 as i16);
            let rows = -(delta / 120).clamp(-5, 5);
            let rows = if rows == 0 { -delta.signum() } else { rows };
            with_win(|w| {
                w.first = w.layout.scrolled(rows);
                w.relayout();
            });
            invalidate(hwnd);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xFFFF) as u32;
            with_win(|w| {
                w.set_dpi(dpi);
                w.relayout();
                w.fit(None);
            });
            LRESULT(0)
        }
        WM_CMD => {
            handle_cmds(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: the drop target was registered on this window.
            let _ = unsafe { RevokeDragDrop(hwnd) };
            let old = WIN.with(|w| w.try_borrow_mut().ok().and_then(|mut w| w.take()));
            drop(old);
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Drop target callbacks into the window state.
struct Sink;

impl DropSink for Sink {
    fn hover(&self, on: bool) {
        if let Some(h) = with_win(|w| {
            w.drop_hover = on;
            w.hwnd
        }) {
            invalidate(h);
        }
    }

    fn busy(&self) -> bool {
        DRAGGING_OUT.load(Ordering::SeqCst)
    }

    fn store(&self) -> Option<(PathBuf, crate::drop_shelf::ShelfTexts)> {
        with_win(|w| (w.options.store_dir.clone(), w.options.texts.clone()))
    }

    fn dropped(&self, added: Vec<Added>) {
        emit(ShelfEvent::Added(added));
    }
}

fn create() -> Option<HWND> {
    // SAFETY: registering a class with a 'static name and a valid window
    // procedure (fails harmlessly when it exists), then creating a hidden
    // popup owned by this thread; it is destroyed through WM_DESTROY.
    let hwnd = unsafe {
        let hinstance = GetModuleHandleW(None).ok()?;
        let wc = WNDCLASSW {
            style: CS_DROPSHADOW | CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS_NAME,
            w!("Samtix"),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .ok()?
    };
    let pref: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    // SAFETY: the value is a DWM_WINDOW_CORNER_PREFERENCE of the size
    // passed; unsupported on Windows 10, where it simply fails.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&pref).cast(),
            size_of_val(&pref) as u32,
        )
    };
    Some(hwnd)
}

/// One window's life: create it, show the first queued command, run its
/// message loop until it is destroyed.
fn run_window() {
    let Some(hwnd) = create() else {
        tracing::error!("drop shelf: cannot create the window");
        return;
    };
    let target: IDropTarget = DropTarget::new(hwnd, Box::new(Sink)).into();
    // SAFETY: our own window on this OLE-initialized thread; revoked in
    // WM_DESTROY.
    if let Err(e) = unsafe { RegisterDragDrop(hwnd, &target) } {
        tracing::error!("drop shelf: cannot accept drops: {e}");
    }
    let dpi = 96;
    WIN.with(|w| {
        *w.borrow_mut() = Some(Win {
            hwnd,
            options: ShelfOptions::default(),
            view: ShelfView::default(),
            handler: std::sync::Arc::new(|_| {}),
            pal: gdi::palette(),
            dpi,
            fonts: Fonts::new(dpi),
            layout: Layout::new(dpi, false, 0, 0),
            first: 0,
            hover: Hit::None,
            drop_hover: false,
            tracking: false,
            press: None,
            thumbs: HashMap::new(),
        });
    });
    super::set_hwnd(hwnd.0 as isize);
    handle_cmds(hwnd);
    let mut msg = MSG::default();
    loop {
        // SAFETY: standard message loop on this thread.
        let r = unsafe { GetMessageW(&mut msg, None, 0, 0) };
        if r.0 <= 0 {
            break;
        }
        // SAFETY: dispatching this thread's messages.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(target);
}

/// Body of the shelf thread.
pub(super) fn thread_main() {
    // SAFETY: OLE (single-threaded apartment) for this new thread, balanced
    // by OleUninitialize below.
    let ole = unsafe { OleInitialize(None) };
    if let Err(e) = &ole {
        tracing::error!("drop shelf: OleInitialize failed: {e}");
        super::finished();
        return;
    }
    loop {
        run_window();
        if !super::finished() {
            break;
        }
    }
    // SAFETY: balances the successful OleInitialize above.
    unsafe { OleUninitialize() };
}

/// Ask the window (if any) to process queued commands.
pub(super) fn wake(hwnd: isize) -> bool {
    // SAFETY: PostMessageW is thread-safe; a stale handle just fails.
    unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_CMD, WPARAM(0), LPARAM(0)) }.is_ok()
}
