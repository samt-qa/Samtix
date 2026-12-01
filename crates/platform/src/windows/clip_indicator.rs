//! Paste-stack indicator: a small pill near the bottom of the screen that
//! shows the stack count. It never takes focus and lets clicks through; it
//! exists only while the paste stack is collecting or pasting.

use std::cell::{Cell, RefCell};

use ::windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use ::windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use ::windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, CreateSolidBrush,
    DEFAULT_CHARSET, DT_CALCRECT, DT_CENTER, DT_NOPREFIX, DT_RTLREADING, DT_SINGLELINE, DT_VCENTER,
    DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, HFONT, HGDIOBJ, InvalidateRect,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, ReleaseDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, LWA_ALPHA, RegisterClassW,
    SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetLayeredWindowAttributes, SetWindowPos,
    ShowWindow, WM_ERASEBKGND, WM_NCHITTEST, WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use ::windows::core::{PCWSTR, w};
use samtix_core::brand;

use super::clip_paste::work_area_at;
use super::os_err;
use crate::picker::scale;
use crate::{Point, Result};

const CLASS_NAME: PCWSTR = w!("SamtixPasteStackIndicator");
const HTTRANSPARENT: isize = -1;

struct Indicator {
    hwnd: HWND,
    text: String,
    rtl: bool,
    dark: bool,
    font: HFONT,
}

impl Drop for Indicator {
    fn drop(&mut self) {
        // SAFETY: our own window and font, created in `show_indicator`.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            let _ = DeleteObject(HGDIOBJ(self.font.0));
        }
    }
}

thread_local! {
    static STATE: RefCell<Option<Indicator>> = const { RefCell::new(None) };
    static DPI: Cell<u32> = const { Cell::new(96) };
}

fn colorref(rgb: u32) -> COLORREF {
    let (r, g, b) = brand::rgb_parts(rgb);
    COLORREF(u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
}

fn flags(rtl: bool) -> ::windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT {
    let f = DT_SINGLELINE | DT_NOPREFIX | DT_CENTER | DT_VCENTER;
    if rtl { f | DT_RTLREADING } else { f }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => return LRESULT(HTTRANSPARENT),
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let painted = STATE.with(|s| {
                let s = s.try_borrow().ok()?;
                let s = s.as_ref()?;
                let pal = if s.dark { brand::DARK } else { brand::LIGHT };
                let mut ps = PAINTSTRUCT::default();
                // SAFETY: standard WM_PAINT; brush and font are restored or
                // deleted before returning.
                unsafe {
                    let dc = BeginPaint(hwnd, &mut ps);
                    let mut rc = RECT::default();
                    let _ = ::windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
                    let b = CreateSolidBrush(colorref(pal.primary));
                    FillRect(dc, &rc, b);
                    let _ = DeleteObject(HGDIOBJ(b.0));
                    SetBkMode(dc, TRANSPARENT);
                    SetTextColor(dc, colorref(0xFFFFFF));
                    let old = SelectObject(dc, HGDIOBJ(s.font.0));
                    let mut buf: Vec<u16> = s.text.encode_utf16().collect();
                    DrawTextW(dc, &mut buf, &mut rc, flags(s.rtl));
                    SelectObject(dc, old);
                    let _ = EndPaint(hwnd, &ps);
                }
                Some(())
            });
            if painted.is_some() {
                return LRESULT(0);
            }
        }
        _ => {}
    }
    // SAFETY: forwarding unhandled messages with the original arguments.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn create(dpi: u32) -> Result<(HWND, HFONT)> {
    // SAFETY: class registration and creation of our own popup window with a
    // static class name; the handles are owned by `Indicator`.
    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(os_err)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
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
        .map_err(os_err)?;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 235, LWA_ALPHA);
        let pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            std::ptr::from_ref(&pref).cast(),
            size_of_val(&pref) as u32,
        );
        let font = CreateFontW(
            -scale(14, dpi),
            0,
            0,
            0,
            600,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        Ok((hwnd, font))
    }
}

/// Show (or update) the indicator with `text`, centred near the bottom of
/// the monitor under the mouse.
pub fn show_indicator(text: &str, rtl: bool, dark: bool) -> Result<()> {
    let mut pt = POINT::default();
    // SAFETY: plain cursor query.
    let _ = unsafe { GetCursorPos(&mut pt) };
    let (work, dpi) = work_area_at(Point { x: pt.x, y: pt.y });
    let recreate = STATE.with(|s| s.borrow().is_none()) || DPI.with(Cell::get) != dpi;
    if recreate {
        STATE.with(|s| drop(s.borrow_mut().take()));
        let (hwnd, font) = create(dpi)?;
        DPI.with(|d| d.set(dpi));
        STATE.with(|s| {
            *s.borrow_mut() = Some(Indicator {
                hwnd,
                text: String::new(),
                rtl,
                dark,
                font,
            });
        });
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        let Some(ind) = s.as_mut() else {
            return Ok(());
        };
        ind.text = text.to_owned();
        ind.rtl = rtl;
        ind.dark = dark;
        // Measure the text and size the pill around it.
        let mut buf: Vec<u16> = text.encode_utf16().collect();
        let mut rc = RECT::default();
        // SAFETY: a screen DC used for measuring only, released below; the
        // font is restored. Then positioning and showing our own window.
        unsafe {
            let dc = GetDC(None);
            let old = SelectObject(dc, HGDIOBJ(ind.font.0));
            DrawTextW(dc, &mut buf, &mut rc, flags(rtl) | DT_CALCRECT);
            SelectObject(dc, old);
            ReleaseDC(None, dc);
            let w = (rc.right - rc.left) + scale(36, dpi);
            let h = scale(36, dpi);
            let x = work.x + (work.width - w) / 2;
            let y = work.y + work.height - h - scale(48, dpi);
            let _ = SetWindowPos(ind.hwnd, None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
            let _ = ShowWindow(ind.hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(Some(ind.hwnd), None, false);
        }
        Ok(())
    })
}

pub fn hide_indicator() {
    STATE.with(|s| drop(s.borrow_mut().take()));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shows the pill for a moment (no clipboard access).
    #[test]
    #[ignore = "shows a window on the desktop"]
    fn indicator_live() {
        show_indicator("Paste stack: 3", false, false).expect("show");
        show_indicator("حافظة اللصق: ٤", true, true).expect("update");
        assert!(STATE.with(|s| s.borrow().is_some()));
        hide_indicator();
        assert!(STATE.with(|s| s.borrow().is_none()));
    }
}
