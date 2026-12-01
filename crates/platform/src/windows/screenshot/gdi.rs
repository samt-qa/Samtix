//! Small GDI helpers shared by the overlay, the dialog and the toast.

use ::windows::Win32::Foundation::{COLORREF, ERROR_SUCCESS, POINT, RECT};
use ::windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DEFAULT_CHARSET,
    DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CALCRECT, DT_NOPREFIX, DT_SINGLELINE, DeleteDC,
    DeleteObject, DrawTextW, FillRect, GetMonitorInfoW, GetStockObject, HBITMAP, HDC, HFONT,
    HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, NULL_PEN, OUT_DEFAULT_PRECIS,
    RoundRect, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use ::windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use ::windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use ::windows::core::w;
use samtix_core::brand::{self, Palette};

use super::super::os_err;
use crate::screenshot::Image;
use crate::{PlatformError, Rect, Result};

/// A memory DC with a selected top-down 32-bpp DIB section.
pub(super) struct Dib {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub width: i32,
    pub height: i32,
}

impl Dib {
    pub fn new(width: i32, height: i32) -> Result<Self> {
        if width <= 0 || height <= 0 {
            return Err(PlatformError::Os("empty bitmap".into()));
        }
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
        // Everything created here is released in `Drop`, or right here when a
        // later step fails.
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

    /// A DIB holding `image`.
    pub fn from_image(image: &Image) -> Result<Self> {
        let mut d = Self::new(image.width as i32, image.height as i32)?;
        let px = d.bytes_mut();
        let n = px.len().min(image.bgra.len());
        px[..n].copy_from_slice(&image.bgra[..n]);
        Ok(d)
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: `bits` points to width*height*4 bytes owned by `bitmap`,
        // which lives as long as `self`; `&mut self` makes the slice
        // exclusive. Callers flush GDI (GdiFlush) before reading pixels GDI
        // has drawn.
        unsafe {
            std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize)
        }
    }

    /// Copy the pixels out as an [`Image`] (alpha forced to 255).
    pub fn image(&mut self) -> Image {
        let (width, height) = (self.width as u32, self.height as u32);
        let mut bgra = self.bytes_mut().to_vec();
        for px in bgra.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        Image {
            width,
            height,
            bgra,
        }
    }
}

impl Drop for Dib {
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

/// An owned GDI font.
pub(super) struct Font(pub HFONT);

impl Font {
    /// Segoe UI at `dip` device-independent pixels for `dpi`.
    pub fn new(dip: i32, weight: i32, dpi: u32) -> Self {
        // SAFETY: plain font creation with a static face name; the handle is
        // deleted in `Drop`.
        Self(unsafe {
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
                w!("Segoe UI"),
            )
        })
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: the font was created in `new`; every draw call restores the
        // previously selected font, so it is not selected anywhere.
        unsafe {
            let _ = DeleteObject(HGDIOBJ(self.0.0));
        }
    }
}

pub(super) fn scale(v: i32, dpi: u32) -> i32 {
    crate::picker::scale(v, dpi)
}

pub(super) fn colorref(rgb: u32) -> COLORREF {
    let (r, g, b) = brand::rgb_parts(rgb);
    COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
}

pub(super) fn rect(r: Rect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.x + r.width,
        bottom: r.y + r.height,
    }
}

pub(super) fn from_rect(r: RECT) -> Rect {
    Rect {
        x: r.left,
        y: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
    }
}

/// Fill `r` with a solid color.
pub(super) fn fill(dc: HDC, r: Rect, rgb: u32) {
    // SAFETY: valid DC; the brush is created and deleted here.
    unsafe {
        let brush = CreateSolidBrush(colorref(rgb));
        FillRect(dc, &rect(r), brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

/// Fill a rounded rectangle (no outline).
pub(super) fn fill_round(dc: HDC, r: Rect, radius: i32, rgb: u32) {
    // SAFETY: valid DC; the brush is created here and both previous objects
    // are restored before it is deleted.
    unsafe {
        let brush = CreateSolidBrush(colorref(rgb));
        let old_brush = SelectObject(dc, HGDIOBJ(brush.0));
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        // With NULL_PEN the filled area is one pixel smaller on the right and
        // bottom, so extend by one.
        let _ = RoundRect(
            dc,
            r.x,
            r.y,
            r.x + r.width + 1,
            r.y + r.height + 1,
            radius * 2,
            radius * 2,
        );
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

/// A rounded rectangle with a 1-px-ish border: border color behind, fill
/// inset by `border`.
pub(super) fn card(dc: HDC, r: Rect, radius: i32, border: i32, edge: u32, inside: u32) {
    fill_round(dc, r, radius, edge);
    let inner = Rect {
        x: r.x + border,
        y: r.y + border,
        width: r.width - 2 * border,
        height: r.height - 2 * border,
    };
    fill_round(dc, inner, (radius - border).max(0), inside);
}

/// Draw `text` inside `r`.
pub(super) fn text(dc: HDC, font: &Font, r: Rect, s: &str, rgb: u32, flags: DRAW_TEXT_FORMAT) {
    if s.is_empty() {
        return;
    }
    let mut buf: Vec<u16> = s.encode_utf16().collect();
    let mut rc = rect(r);
    // SAFETY: valid DC and font; the previous font is restored.
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, colorref(rgb));
        let old = SelectObject(dc, HGDIOBJ(font.0.0));
        DrawTextW(dc, &mut buf, &mut rc, flags | DT_NOPREFIX);
        SelectObject(dc, old);
    }
}

/// Extent of single-line `s` in `font`.
pub(super) fn measure(dc: HDC, font: &Font, s: &str) -> (i32, i32) {
    let mut buf: Vec<u16> = if s.is_empty() {
        vec![u16::from(b' ')]
    } else {
        s.encode_utf16().collect()
    };
    let mut rc = RECT::default();
    // SAFETY: valid DC and font; the previous font is restored.
    unsafe {
        let old = SelectObject(dc, HGDIOBJ(font.0.0));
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

pub(super) fn palette() -> Palette {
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
    if r == ERROR_SUCCESS && value == 0 {
        brand::DARK
    } else {
        brand::LIGHT
    }
}

/// Monitor rectangle, work area and DPI at `pt` (physical pixels).
pub(super) fn monitor_at(pt: POINT) -> (Rect, Rect, u32) {
    // SAFETY: MonitorFromPoint with DEFAULTTONEAREST always returns a monitor;
    // the info struct carries its size as the API requires.
    unsafe {
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (full, work) = if GetMonitorInfoW(mon, &mut info).as_bool() {
            (from_rect(info.rcMonitor), from_rect(info.rcWork))
        } else {
            let r = Rect {
                x: pt.x - 400,
                y: pt.y - 300,
                width: 800,
                height: 600,
            };
            (r, r)
        };
        let (mut dx, mut dy) = (96u32, 96u32);
        let dpi = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() {
            dx
        } else {
            96
        };
        (full, work, dpi)
    }
}

/// Blend two `0xRRGGBB` colors (`t` = 0 → `a`, 1 → `b`).
pub(super) fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (ar, ag, ab) = brand::rgb_parts(a);
    let (br, bg, bb) = brand::rgb_parts(b);
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u32;
    m(ar, br) << 16 | m(ag, bg) << 8 | m(ab, bb)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixing() {
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.0), 0x000000);
        assert_eq!(mix(0x000000, 0xFFFFFF, 1.0), 0xFFFFFF);
        assert_eq!(mix(0x000000, 0x0000FF, 0.5), 0x000080);
    }

    #[test]
    fn dib_round_trip() {
        let img = Image {
            width: 2,
            height: 1,
            bgra: vec![1, 2, 3, 0, 4, 5, 6, 0],
        };
        let mut d = Dib::from_image(&img).expect("dib");
        let back = d.image();
        assert_eq!(back.bgra, vec![1, 2, 3, 255, 4, 5, 6, 255]);
    }
}
