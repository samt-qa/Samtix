//! Plain-text clipboard (`CF_UNICODETEXT`).
//!
//! Derived from PowerToys `ColorPickerUI/Helpers/ClipboardHelper.cs`: the
//! clipboard may be held by another program for a moment, so opening it is
//! retried a few times before giving up.

use std::time::Duration;

use ::windows::Win32::Foundation::{GlobalFree, HANDLE};
use ::windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use ::windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};

use super::os_err;
use crate::{Clipboard, NativePlatform, PlatformError, Result};

const CF_UNICODETEXT: u32 = 13;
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

impl Clipboard for NativePlatform {
    fn set_clipboard_text(&mut self, text: &str) -> Result<()> {
        set_text(text)
    }
}
