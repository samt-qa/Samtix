//! Clipboard: plain text (`CF_UNICODETEXT`) both ways, and the file list
//! File Explorer puts there on copy/cut (`CF_HDROP`), read only.
//!
//! Derived from PowerToys `ColorPickerUI/Helpers/ClipboardHelper.cs`: the
//! clipboard may be held by another program for a moment, so opening it is
//! retried a few times before giving up.

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::time::Duration;

use ::windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use ::windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use ::windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use ::windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

use super::os_err;
use crate::{Clipboard, NativePlatform, PlatformError, Result};

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const OPEN_ATTEMPTS: u32 = 10;
const RETRY_DELAY: Duration = Duration::from_millis(15);

/// Closes the clipboard when dropped.
struct Opened;

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: only constructed after OpenClipboard succeeded on this thread.
        let _ = unsafe { CloseClipboard() };
    }
}

fn open() -> Result<Opened> {
    let mut last = None;
    for _ in 0..OPEN_ATTEMPTS {
        // SAFETY: no owner window; the clipboard is closed again by `Opened`.
        match unsafe { OpenClipboard(None) } {
            Ok(()) => return Ok(Opened),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(RETRY_DELAY);
    }
    Err(last.map_or_else(|| PlatformError::Os("clipboard busy".into()), os_err))
}

pub fn set_text(text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * size_of::<u16>();
    let _guard = open()?;
    // SAFETY: the clipboard is open on this thread (`_guard`). The global
    // block is allocated with the exact byte size, filled while locked, and
    // either handed to the system by SetClipboardData (which then owns it) or
    // freed by us if that call fails.
    unsafe {
        EmptyClipboard().map_err(os_err)?;
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(os_err)?;
        let dst = GlobalLock(mem).cast::<u16>();
        if dst.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err(PlatformError::Os("GlobalLock failed".into()));
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        // Returns an "error" with code 0 when the block is now unlocked.
        let _ = GlobalUnlock(mem);
        if let Err(e) = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(mem.0))) {
            let _ = GlobalFree(Some(mem));
            return Err(os_err(e));
        }
    }
    Ok(())
}

/// Whether the clipboard currently offers `format` (no need to open it).
fn has_format(format: u32) -> bool {
    // SAFETY: a plain query with a predefined format id; no pointers involved.
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

/// Files and folders copied or cut in File Explorer.
pub fn file_list() -> Vec<PathBuf> {
    if !has_format(CF_HDROP) {
        return Vec::new();
    }
    let Ok(_guard) = open() else {
        return Vec::new();
    };
    // SAFETY: the clipboard is open on this thread (`_guard`) and stays open
    // while the handle is used. The handle belongs to the clipboard: it is
    // only read here, never freed.
    let Ok(handle) = (unsafe { GetClipboardData(CF_HDROP) }) else {
        return Vec::new();
    };
    let hdrop = HDROP(handle.0);
    // SAFETY: index 0xFFFFFFFF asks for the number of files; no buffer.
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
    let mut out = Vec::new();
    for i in 0..count {
        // SAFETY: `i` < count; a `None` buffer returns the length in UTF-16
        // units without the terminating NUL.
        let len = unsafe { DragQueryFileW(hdrop, i, None) } as usize;
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len + 1];
        // SAFETY: `buf` has room for `len` units plus the NUL; the call
        // writes at most `buf.len()` units and returns how many it copied.
        let copied = unsafe { DragQueryFileW(hdrop, i, Some(&mut buf)) } as usize;
        buf.truncate(copied.min(len));
        out.push(PathBuf::from(OsString::from_wide(&buf)));
    }
    out
}

/// Plain text on the clipboard.
pub fn text() -> Option<String> {
    if !has_format(CF_UNICODETEXT) {
        return None;
    }
    let _guard = open().ok()?;
    // SAFETY: the clipboard is open on this thread (`_guard`). The handle is
    // owned by the clipboard; it is locked only to copy the text out and
    // unlocked before `_guard` closes the clipboard. The read never goes past
    // the block size reported by GlobalSize.
    unsafe {
        let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
        let mem = HGLOBAL(handle.0);
        let units = GlobalSize(mem) / size_of::<u16>();
        let src = GlobalLock(mem).cast::<u16>().cast_const();
        if src.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(src, units);
        let end = all.iter().position(|&c| c == 0).unwrap_or(all.len());
        let text = String::from_utf16_lossy(&all[..end]);
        let _ = GlobalUnlock(mem);
        Some(text)
    }
}

impl Clipboard for NativePlatform {
    fn set_clipboard_text(&mut self, text: &str) -> Result<()> {
        set_text(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Touches the real clipboard of the desktop session (and replaces its
    /// content), so it does not run by default:
    /// `cargo test -p samtix-platform -- --ignored clipboard_text_round_trip`
    #[test]
    #[ignore = "uses the real clipboard"]
    fn clipboard_text_round_trip() {
        set_text("C:\\Windows\r\nسمت.txt").expect("set");
        assert_eq!(text().as_deref(), Some("C:\\Windows\r\nسمت.txt"));
        assert!(file_list().is_empty());
    }
}
