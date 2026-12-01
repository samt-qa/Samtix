//! Copying screen pixels with GDI.
//!
//! `BitBlt` from the screen DC with `CAPTUREBLT` (so layered windows such as
//! tooltips and menus are included), in physical pixels: the calling thread is
//! switched to per-monitor DPI awareness v2 for the duration.

use ::windows::Win32::Foundation::{HWND, POINT, RECT};
use ::windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use ::windows::Win32::Graphics::Gdi::{BitBlt, CAPTUREBLT, GdiFlush, GetDC, ReleaseDC, SRCCOPY};
use ::windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowRect, IsIconic,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

use super::super::os_err;
use super::gdi::{self, Dib};
use crate::screenshot::{Image, Scope, intersect};
use crate::{PlatformError, Rect, Result};

/// Switches the calling thread to per-monitor-v2 DPI awareness until dropped.
pub(super) struct PhysicalPixels(DPI_AWARENESS_CONTEXT);

impl PhysicalPixels {
    pub fn new() -> Self {
        // SAFETY: changes only this thread's awareness; restored in `Drop`.
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for PhysicalPixels {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: restoring the context returned by the earlier call.
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

/// The whole virtual desktop (all monitors), physical pixels.
pub(super) fn virtual_screen() -> Rect {
    // SAFETY: plain metric queries.
    unsafe {
        Rect {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            width: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            height: GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}

pub(super) fn cursor() -> POINT {
    let mut pt = POINT::default();
    // SAFETY: plain cursor query into a local.
    let _ = unsafe { GetCursorPos(&mut pt) };
    pt
}

/// Copy `r` (virtual-desktop coordinates) into a new DIB.
pub(super) fn grab_dib(r: Rect) -> Result<Dib> {
    let r = intersect(r, virtual_screen())
        .ok_or_else(|| PlatformError::Os("capture area is off screen".into()))?;
    let dib = Dib::new(r.width, r.height)?;
    // SAFETY: the screen DC is released right after the copy; the target is
    // our own memory DC with a DIB of exactly r.width×r.height pixels.
    // GdiFlush completes the blit before the bits are read.
    unsafe {
        let screen = GetDC(None);
        let res = BitBlt(
            dib.dc,
            0,
            0,
            r.width,
            r.height,
            Some(screen),
            r.x,
            r.y,
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(None, screen);
        res.map_err(os_err)?;
        let _ = GdiFlush();
    }
    Ok(dib)
}

pub fn capture_screen(scope: Scope) -> Result<Image> {
    let _px = PhysicalPixels::new();
    let area = match scope {
        Scope::AllMonitors => virtual_screen(),
        Scope::CursorMonitor => gdi::monitor_at(cursor()).0,
    };
    Ok(grab_dib(area)?.image())
}

/// Visible bounds of `hwnd` without the invisible resize borders.
pub(super) fn window_bounds(hwnd: HWND) -> Result<Rect> {
    let mut rc = RECT::default();
    // SAFETY: `rc` is a RECT of the size passed; a stale handle just fails.
    let dwm = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            std::ptr::from_mut(&mut rc).cast(),
            size_of::<RECT>() as u32,
        )
    };
    if dwm.is_err() {
        // SAFETY: plain query into a local.
        unsafe { GetWindowRect(hwnd, &mut rc) }.map_err(os_err)?;
    }
    Ok(gdi::from_rect(rc))
}

pub fn capture_active_window() -> Result<Image> {
    // SAFETY: plain query.
    let hwnd = unsafe { GetForegroundWindow() };
    capture_window(hwnd)
}

/// Capture `hwnd` as it appears on screen (its visible frame).
pub(super) fn capture_window(hwnd: HWND) -> Result<Image> {
    let _px = PhysicalPixels::new();
    // SAFETY: plain query; a null or stale handle yields false.
    if hwnd.is_invalid() || unsafe { IsIconic(hwnd) }.as_bool() {
        return Err(PlatformError::Os("no active window".into()));
    }
    let bounds = window_bounds(hwnd)?;
    Ok(grab_dib(bounds)?.image())
}
