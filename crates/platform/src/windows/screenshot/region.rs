//! Region selection: the screen is copied once ("frozen"), shown dimmed in a
//! topmost window covering every monitor, and the dragged rectangle is shown
//! at full brightness with its size in pixels. The result is cut from the
//! frozen copy, so the overlay itself can never end up in the screenshot.
//!
//! Nothing exists between sessions: the window, both bitmaps and the fonts
//! are created when the hotkey fires and destroyed when the session ends.
//! Painting is limited to the parts that changed (selection, size badge,
//! magnifier, hint) through a back buffer the size of the update rectangle.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use ::windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, COLORONCOLOR, DT_CENTER, DT_SINGLELINE, DT_VCENTER, EndPaint,
    InvalidateRect, PAINTSTRUCT, SRCCOPY, SetStretchBltMode, StretchBlt, UpdateWindow,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, IDC_CROSS, LoadCursorW, PostMessageW,
    RegisterClassW, SW_SHOW, SetCursor, SetForegroundWindow, ShowWindow, WA_INACTIVE, WM_ACTIVATE,
    WM_APP, WM_CLOSE, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use ::windows::core::{PCWSTR, w};
use samtix_core::brand::Palette;

use super::super::os_err;
use super::capture::{PhysicalPixels, cursor, grab_dib, virtual_screen};
use super::gdi::{self, Dib, Font};
use crate::screenshot::{
    Image, RegionOptions, dim, inflate, intersect, magnifier_place, size_badge, span, union,
};
use crate::{Point, Rect, Result};

const CLASS_NAME: PCWSTR = w!("SamtixScreenshotRegion");
const WM_CANCEL: u32 = WM_APP + 40;
/// Brightness kept outside the selection (of 255).
const DIM: u8 = 115;
/// Screen pixels across the magnifier (odd: the cursor pixel is centred).
const MAG_PIXELS: i32 = 15;
/// Smallest selection accepted on release; smaller drags count as a click.
const MIN_SIZE: i32 = 3;

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
    static TARGET: Cell<isize> = const { Cell::new(0) };
}

struct Session {
    hwnd: HWND,
    frozen: Dib,
    dimmed: Dib,
    anchor: Option<Point>,
    cursor: Point,
    dragging: bool,
    magnifier: bool,
    rtl: bool,
    hint: String,
    font: Font,
    hint_font: Font,
    dpi: u32,
    palette: Palette,
    /// Client area covered by the overlay elements at the last paint.
    dirty: Rect,
    was_active: bool,
    on_finish: Option<Box<dyn FnOnce(Option<Image>)>>,
    started: Instant,
    painted: bool,
}

/// Overlay elements for one frame (client coordinates).
struct Layout {
    selection: Option<Rect>,
    badge: Option<(Rect, String)>,
    magnifier: Option<Rect>,
    hint: Option<Rect>,
}

pub fn region_active() -> bool {
    TARGET.with(Cell::get) != 0
}

pub fn cancel_region() {
    let hwnd = TARGET.with(Cell::get);
    if hwnd != 0 {
        // SAFETY: posting to our own overlay window; a stale handle just fails.
        let _ =
            unsafe { PostMessageW(Some(HWND(hwnd as *mut _)), WM_CANCEL, WPARAM(0), LPARAM(0)) };
    }
}

/// The open overlay window (tests drive it with synthetic mouse messages).
#[cfg(test)]
pub(super) fn tests_target() -> HWND {
    HWND(TARGET.with(Cell::get) as *mut _)
}

pub fn start_region(options: RegionOptions) -> Result<()> {
    start_region_in(options, None)
}

/// Start a session over `area` (the whole virtual desktop when `None`;
/// tests limit it to their own window).
pub(super) fn start_region_in(options: RegionOptions, area: Option<Rect>) -> Result<()> {
    if region_active() {
        return Ok(());
    }
    let started = Instant::now();
    let _px = PhysicalPixels::new();
    let area = area.unwrap_or_else(virtual_screen);
    let mut frozen = grab_dib(area)?;
    let mut dimmed = Dib::new(frozen.width, frozen.height)?;
    let src = frozen.bytes_mut();
    let dst = dimmed.bytes_mut();
    dst.copy_from_slice(src);
    dim(dst, DIM);
    let pt = cursor();
    let (_, _, dpi) = gdi::monitor_at(pt);

    // SAFETY: Win32 setup with 'static class/title strings and a valid
    // `extern "system"` procedure. The window is owned by the session and
    // destroyed in its `Drop`.
    let hwnd = unsafe {
        let hinstance = GetModuleHandleW(None).map_err(os_err)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        // Fails harmlessly when the class is already registered.
        RegisterClassW(&class);
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS_NAME,
            w!("Samtix screenshot"),
            WS_POPUP,
            area.x,
            area.y,
            area.width,
            area.height,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
        .map_err(os_err)?
    };
    let session = Session {
        hwnd,
        frozen,
        dimmed,
        anchor: None,
        cursor: Point {
            x: pt.x - area.x,
            y: pt.y - area.y,
        },
        dragging: false,
        magnifier: options.magnifier,
        rtl: options.rtl,
        hint: options.hint,
        font: Font::new(13, 600, dpi),
        hint_font: Font::new(14, 400, dpi),
        dpi,
        palette: gdi::palette(),
        dirty: Rect::default(),
        was_active: false,
        on_finish: Some(options.on_finish),
        started,
        painted: false,
    };
    TARGET.with(|t| t.set(hwnd.0 as isize));
    SESSION.with(|s| *s.borrow_mut() = Some(session));
    // SAFETY: our own freshly created window.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = UpdateWindow(hwnd);
    }
    Ok(())
}

fn with_session<R>(f: impl FnOnce(&mut Session) -> R) -> Option<R> {
    SESSION.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

/// End the session: the window and bitmaps go first, then the caller hears
/// the outcome.
fn finish(selection: Option<Rect>) {
    let Some(mut session) = SESSION.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.take()))
    else {
        return;
    };
    let image = selection.and_then(|r| crop(&mut session.frozen, r));
    let on_finish = session.on_finish.take();
    drop(session);
    if let Some(f) = on_finish {
        f(image);
    }
}

fn crop(dib: &mut Dib, r: Rect) -> Option<Image> {
    let (w, h) = (dib.width, dib.height);
    let r = intersect(
        r,
        Rect {
            x: 0,
            y: 0,
            width: w,
            height: h,
        },
    )?;
    let src = dib.bytes_mut();
    let stride = w as usize * 4;
    let mut bgra = Vec::with_capacity(r.width as usize * r.height as usize * 4);
    for y in r.y as usize..(r.y + r.height) as usize {
        let start = y * stride + r.x as usize * 4;
        bgra.extend_from_slice(src.get(start..start + r.width as usize * 4)?);
    }
    for px in bgra.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    Some(Image {
        width: r.width as u32,
        height: r.height as u32,
        bgra,
    })
}

fn point(lparam: LPARAM) -> Point {
    Point {
        x: i32::from((lparam.0 & 0xFFFF) as u16 as i16),
        y: i32::from(((lparam.0 >> 16) & 0xFFFF) as u16 as i16),
    }
}

impl Session {
    fn s(&self, v: i32) -> i32 {
        gdi::scale(v, self.dpi)
    }

    fn bounds(&self) -> Rect {
        Rect {
            x: 0,
            y: 0,
            width: self.frozen.width,
            height: self.frozen.height,
        }
    }

    fn layout(&self) -> Layout {
        let bounds = self.bounds();
        let selection = self.anchor.map(|a| span(a, self.cursor));
        let badge = selection.map(|sel| {
            let label = format!("{} × {}", sel.width, sel.height);
            let (tw, th) = gdi::measure(self.frozen.dc, &self.font, &label);
            let size = (tw + self.s(16), th + self.s(8));
            (size_badge(sel, size, bounds, self.s(6), self.rtl), label)
        });
        let magnifier = self.magnifier.then(|| {
            let cell = (self.s(120) / MAG_PIXELS).max(2);
            let size = cell * MAG_PIXELS + 2 * self.s(2).max(1);
            magnifier_place(self.cursor, size, bounds, self.s(22), self.rtl)
        });
        let hint = (self.anchor.is_none() && !self.hint.is_empty()).then(|| {
            // Top centre of the monitor under the cursor.
            let origin = self.origin();
            let (mon, _, _) = gdi::monitor_at(POINT {
                x: self.cursor.x + origin.x,
                y: self.cursor.y + origin.y,
            });
            let (tw, th) = gdi::measure(self.frozen.dc, &self.hint_font, &self.hint);
            let (w, h) = (tw + self.s(32), th + self.s(18));
            let r = Rect {
                x: mon.x - origin.x + (mon.width - w) / 2,
                y: mon.y - origin.y + self.s(28),
                width: w,
                height: h,
            };
            crate::screenshot::clamp_into(r, bounds)
        });
        Layout {
            selection,
            badge,
            magnifier,
            hint,
        }
    }

    /// Screen position of the client origin.
    fn origin(&self) -> Point {
        let mut rc = ::windows::Win32::Foundation::RECT::default();
        // SAFETY: plain query into a local.
        let _ =
            unsafe { ::windows::Win32::UI::WindowsAndMessaging::GetWindowRect(self.hwnd, &mut rc) };
        Point {
            x: rc.left,
            y: rc.top,
        }
    }

    fn covered(&self, l: &Layout) -> Rect {
        let border = self.s(2).max(1) + 1;
        let mut r = Rect::default();
        if let Some(sel) = l.selection {
            r = union(r, inflate(sel, border));
        }
        if let Some((b, _)) = &l.badge {
            r = union(r, *b);
        }
        if let Some(m) = l.magnifier {
            r = union(r, inflate(m, 1));
        }
        if let Some(h) = l.hint {
            r = union(r, inflate(h, 1));
        }
        r
    }

    /// Repaint what changed since the last frame.
    fn refresh(&mut self) {
        let now = self.covered(&self.layout());
        let area = union(self.dirty, now);
        self.dirty = now;
        if area.width > 0 && area.height > 0 {
            let rc = gdi::rect(area);
            // SAFETY: our own window; the rect is a local.
            let _ = unsafe { InvalidateRect(Some(self.hwnd), Some(&rc), false) };
        }
    }

    fn paint(&mut self) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: BeginPaint/EndPaint pair on our own window during WM_PAINT.
        let hdc = unsafe { BeginPaint(self.hwnd, &mut ps) };
        let pr = gdi::from_rect(ps.rcPaint);
        if pr.width > 0
            && pr.height > 0
            && let Err(e) = self.paint_into(hdc, pr)
        {
            tracing::error!("screenshot overlay paint failed: {e}");
        }
        // SAFETY: matches the BeginPaint above.
        let _ = unsafe { EndPaint(self.hwnd, &ps) };
        if !self.painted {
            self.painted = true;
            tracing::info!(
                latency_us = self.started.elapsed().as_micros() as u64,
                "screenshot overlay visible"
            );
        }
    }

    fn paint_into(&mut self, hdc: ::windows::Win32::Graphics::Gdi::HDC, pr: Rect) -> Result<()> {
        let layout = self.layout();
        self.dirty = union(self.dirty, self.covered(&layout));
        let bb = Dib::new(pr.width, pr.height)?;
        let off = |r: Rect| Rect {
            x: r.x - pr.x,
            y: r.y - pr.y,
            ..r
        };
        let pal = self.palette;
        // SAFETY: copies between our own memory DCs; the bitmaps outlive the
        // calls and GDI clips anything outside them.
        unsafe {
            BitBlt(
                bb.dc,
                0,
                0,
                pr.width,
                pr.height,
                Some(self.dimmed.dc),
                pr.x,
                pr.y,
                SRCCOPY,
            )
            .map_err(os_err)?;
        }
        if let Some(sel) = layout.selection {
            if let Some(i) = intersect(sel, pr) {
                // SAFETY: as above.
                unsafe {
                    BitBlt(
                        bb.dc,
                        i.x - pr.x,
                        i.y - pr.y,
                        i.width,
                        i.height,
                        Some(self.frozen.dc),
                        i.x,
                        i.y,
                        SRCCOPY,
                    )
                    .map_err(os_err)?;
                }
            }
            let t = self.s(2).max(1);
            let o = inflate(sel, t);
            for strip in [
                Rect { height: t, ..o },
                Rect {
                    y: o.y + o.height - t,
                    height: t,
                    ..o
                },
                Rect { width: t, ..o },
                Rect {
                    x: o.x + o.width - t,
                    width: t,
                    ..o
                },
            ] {
                gdi::fill(bb.dc, off(strip), pal.primary);
            }
        }
        if let Some((b, label)) = &layout.badge {
            gdi::fill_round(bb.dc, off(*b), self.s(6), 0x1E1E22);
            gdi::text(
                bb.dc,
                &self.font,
                off(*b),
                label,
                0xFFFFFF,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
        if let Some(h) = layout.hint {
            gdi::card(bb.dc, off(h), self.s(10), 1, pal.border, pal.surface_2);
            let flags = DT_CENTER | DT_VCENTER | DT_SINGLELINE;
            let flags = if self.rtl {
                flags | ::windows::Win32::Graphics::Gdi::DT_RTLREADING
            } else {
                flags
            };
            gdi::text(bb.dc, &self.hint_font, off(h), &self.hint, pal.text, flags);
        }
        if let Some(m) = layout.magnifier {
            self.paint_magnifier(&bb, off(m), pal);
        }
        // SAFETY: copying the finished back buffer to the window DC from
        // BeginPaint.
        unsafe {
            BitBlt(
                hdc,
                pr.x,
                pr.y,
                pr.width,
                pr.height,
                Some(bb.dc),
                0,
                0,
                SRCCOPY,
            )
            .map_err(os_err)?;
        }
        Ok(())
    }

    fn paint_magnifier(&self, bb: &Dib, m: Rect, pal: Palette) {
        let border = self.s(2).max(1);
        gdi::fill(bb.dc, m, pal.primary);
        let inner = m.width - 2 * border;
        let cell = inner / MAG_PIXELS;
        let half = MAG_PIXELS / 2;
        // SAFETY: stretching from our frozen memory DC into the back buffer;
        // source pixels outside the bitmap come out black.
        unsafe {
            SetStretchBltMode(bb.dc, COLORONCOLOR);
            let _ = StretchBlt(
                bb.dc,
                m.x + border,
                m.y + border,
                cell * MAG_PIXELS,
                cell * MAG_PIXELS,
                Some(self.frozen.dc),
                self.cursor.x - half,
                self.cursor.y - half,
                MAG_PIXELS,
                MAG_PIXELS,
                SRCCOPY,
            );
        }
        // Frame the cursor pixel (white with a dark outline, visible on any
        // background).
        let c = Rect {
            x: m.x + border + half * cell,
            y: m.y + border + half * cell,
            width: cell,
            height: cell,
        };
        for (r, color) in [(inflate(c, 2), 0x000000), (inflate(c, 1), 0xFFFFFF)] {
            for strip in [
                Rect { height: 1, ..r },
                Rect {
                    y: r.y + r.height - 1,
                    height: 1,
                    ..r
                },
                Rect { width: 1, ..r },
                Rect {
                    x: r.x + r.width - 1,
                    width: 1,
                    ..r
                },
            ] {
                gdi::fill(bb.dc, strip, color);
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        TARGET.with(|t| t.set(0));
        // SAFETY: releasing mouse capture (harmless if not held) and
        // destroying the window this session created, on its thread.
        unsafe {
            let _ = ReleaseCapture();
            let _ = DestroyWindow(self.hwnd);
        }
        tracing::debug!("screenshot overlay closed");
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            if with_session(Session::paint).is_none() {
                // SAFETY: default handling validates the update region.
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_SETCURSOR => {
            // SAFETY: a shared system cursor.
            unsafe {
                if let Ok(c) = LoadCursorW(None, IDC_CROSS) {
                    SetCursor(Some(c));
                }
            }
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            let pt = point(lparam);
            with_session(|s| {
                s.anchor = Some(pt);
                s.cursor = pt;
                s.dragging = true;
                // SAFETY: capturing the mouse for our own window.
                unsafe { SetCapture(hwnd) };
                s.refresh();
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let pt = point(lparam);
            with_session(|s| {
                if s.cursor != pt {
                    s.cursor = pt;
                    s.refresh();
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let pt = point(lparam);
            let done = with_session(|s| {
                if !s.dragging {
                    return None;
                }
                s.dragging = false;
                // SAFETY: releasing our own capture.
                let _ = unsafe { ReleaseCapture() };
                s.cursor = pt;
                let sel = s.anchor.map(|a| span(a, pt));
                match sel {
                    Some(r) if r.width >= MIN_SIZE && r.height >= MIN_SIZE => Some(r),
                    _ => {
                        s.anchor = None;
                        s.refresh();
                        None
                    }
                }
            })
            .flatten();
            if let Some(r) = done {
                finish(Some(r));
            }
            LRESULT(0)
        }
        WM_RBUTTONUP | WM_CANCEL | WM_CLOSE => {
            finish(None);
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 as u16 == VK_ESCAPE.0 => {
            finish(None);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let inactive = (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE;
            let lost = with_session(|s| {
                if inactive {
                    s.was_active
                } else {
                    s.was_active = true;
                    false
                }
            })
            .unwrap_or(false);
            if lost {
                // Switched away (Alt+Tab, Win key): close instead of leaving a
                // frozen screen behind.
                cancel_region();
            }
            LRESULT(0)
        }
        // The overlay spans every monitor; it never resizes for DPI.
        WM_DPICHANGED => LRESULT(0),
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    #[test]
    fn crop_from_dib() {
        let mut d = Dib::new(4, 4).expect("dib");
        for (i, b) in d.bytes_mut().iter_mut().enumerate() {
            *b = (i / 4) as u8; // pixel index in every channel
        }
        let img = crop(
            &mut d,
            Rect {
                x: 1,
                y: 2,
                width: 2,
                height: 1,
            },
        )
        .expect("crop");
        assert_eq!((img.width, img.height), (2, 1));
        assert_eq!(img.bgra, vec![9, 9, 9, 255, 10, 10, 10, 255]);
    }

    #[test]
    fn lparam_points_are_signed() {
        let lp = LPARAM(((-5i16 as u16 as isize) << 16) | (-7i16 as u16 as isize));
        assert_eq!(point(lp), Point { x: -7, y: -5 });
    }
}
