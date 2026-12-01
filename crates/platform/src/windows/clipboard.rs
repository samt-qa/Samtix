//! Clipboard: plain text (`CF_UNICODETEXT`) both ways, the file list File
//! Explorer puts there on copy/cut (`CF_HDROP`, read only), and saving and
//! restoring the user's whole clipboard around a temporary paste.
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
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use ::windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use ::windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use ::windows::core::w;

use super::os_err;
use crate::{Clipboard, NativePlatform, PlatformError, Result};

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const OPEN_ATTEMPTS: u32 = 10;
const RETRY_DELAY: Duration = Duration::from_millis(15);
/// A backup larger than this (all formats together) is not kept.
const BACKUP_LIMIT: usize = 64 * 1024 * 1024;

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

/// Copy `bytes` into a new movable global block. The caller owns the block.
fn alloc_global(bytes: &[u8]) -> Result<HGLOBAL> {
    // SAFETY: the block is allocated with at least `bytes.len()` bytes (one
    // byte for an empty payload), filled while locked and unlocked again. On
    // failure it is freed before returning.
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).map_err(os_err)?;
        let dst = GlobalLock(mem).cast::<u8>();
        if dst.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err(PlatformError::Os("GlobalLock failed".into()));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
        // Returns an "error" with code 0 when the block is now unlocked.
        let _ = GlobalUnlock(mem);
        Ok(mem)
    }
}

/// Hand `bytes` to the open clipboard as `format`.
///
/// # Safety
/// The clipboard must be open on this thread.
unsafe fn put(format: u32, bytes: &[u8]) -> Result<()> {
    let mem = alloc_global(bytes)?;
    // SAFETY: the clipboard is open (caller contract). On success the system
    // owns `mem`; on failure we still own it and free it.
    unsafe {
        if let Err(e) = SetClipboardData(format, Some(HANDLE(mem.0))) {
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

fn utf16_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_ne_bytes)
        .collect()
}

pub fn set_text(text: &str) -> Result<()> {
    let _guard = open()?;
    // SAFETY: the clipboard is open on this thread (`_guard`).
    unsafe {
        EmptyClipboard().map_err(os_err)?;
        put(CF_UNICODETEXT, &utf16_bytes(text))
    }
}

/// Put `text` on the clipboard for a moment (to paste it), marked so that
/// Windows clipboard history, cloud clipboard and clipboard managers skip
/// it. Returns the clipboard sequence number after the change.
pub fn set_text_transient(text: &str) -> Result<u32> {
    let guard = open()?;
    // SAFETY: the clipboard is open on this thread (`_guard`). The format
    // names are static wide strings.
    unsafe {
        EmptyClipboard().map_err(os_err)?;
        put(CF_UNICODETEXT, &utf16_bytes(text))?;
        let zero = 0u32.to_ne_bytes();
        for name in [
            w!("ExcludeClipboardContentFromMonitorProcessing"),
            w!("CanIncludeInClipboardHistory"),
            w!("CanUploadToCloudClipboard"),
        ] {
            let format = RegisterClipboardFormatW(name);
            if format != 0 {
                // Best effort: the text itself is what matters.
                let _ = put(format, &zero);
            }
        }
    }
    drop(guard);
    Ok(sequence_number())
}

/// Read `CF_UNICODETEXT`, if the clipboard holds text.
pub fn get_text() -> Result<Option<String>> {
    let _guard = open()?;
    // SAFETY: the clipboard is open on this thread. The handle of
    // CF_UNICODETEXT is a global memory block owned by the system; it is only
    // read while locked, never past its GlobalSize, and unlocked again.
    unsafe {
        let Ok(handle) = GetClipboardData(CF_UNICODETEXT) else {
            return Ok(None);
        };
        let mem = HGLOBAL(handle.0);
        let size = GlobalSize(mem) / size_of::<u16>();
        let src = GlobalLock(mem).cast::<u16>();
        if src.is_null() {
            return Ok(None);
        }
        let units = std::slice::from_raw_parts(src, size);
        let len = units.iter().position(|&u| u == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..len]);
        let _ = GlobalUnlock(mem);
        Ok(Some(text))
    }
}

/// Changes every time any program writes to the clipboard.
pub fn sequence_number() -> u32 {
    // SAFETY: plain query.
    unsafe { GetClipboardSequenceNumber() }
}

/// Formats whose handle is not a global memory block (bitmaps, palettes,
/// metafiles, owner-display and private/GDI ranges). They cannot be copied
/// byte for byte; Windows synthesizes the bitmap formats from `CF_DIB` again.
fn is_memory_format(format: u32) -> bool {
    !matches!(
        format,
        2 // CF_BITMAP
        | 3 // CF_METAFILEPICT
        | 9 // CF_PALETTE
        | 14 // CF_ENHMETAFILE
        | 0x80 // CF_OWNERDISPLAY
        | 0x82 // CF_DSPBITMAP
        | 0x83 // CF_DSPMETAFILEPICT
        | 0x8E // CF_DSPENHMETAFILE
        | 0x200..=0x3FF // CF_PRIVATEFIRST..CF_GDIOBJLAST
    )
}

/// The user's clipboard contents, saved before Samtix borrows the clipboard
/// to copy or paste, and put back afterwards (best effort: every format
/// stored as global memory, which covers text, rich text, HTML, `CF_DIB`
/// images and `CF_HDROP` file lists).
#[derive(Debug)]
pub struct ClipboardBackup {
    /// `None` when the contents were too large to keep.
    formats: Option<Vec<(u32, Vec<u8>)>>,
}

impl ClipboardBackup {
    pub fn save() -> Result<Self> {
        let _guard = open()?;
        let mut formats = Vec::new();
        let mut total = 0usize;
        // SAFETY: the clipboard is open on this thread. Each handle is checked
        // to be a memory format and read only while locked, within its
        // GlobalSize, then unlocked.
        unsafe {
            let mut format = EnumClipboardFormats(0);
            while format != 0 {
                if is_memory_format(format)
                    && let Ok(handle) = GetClipboardData(format)
                {
                    let mem = HGLOBAL(handle.0);
                    let size = GlobalSize(mem);
                    let src = GlobalLock(mem).cast::<u8>();
                    if !src.is_null() {
                        total += size;
                        if total > BACKUP_LIMIT {
                            let _ = GlobalUnlock(mem);
                            tracing::debug!("clipboard too large to back up");
                            return Ok(Self { formats: None });
                        }
                        formats.push((format, std::slice::from_raw_parts(src, size).to_vec()));
                        let _ = GlobalUnlock(mem);
                    }
                }
                format = EnumClipboardFormats(format);
            }
        }
        Ok(Self {
            formats: Some(formats),
        })
    }

    /// Put the saved contents back. With `ours` (the sequence number returned
    /// by [`set_text_transient`]), nothing is restored when someone else has
    /// written to the clipboard since: the user copied something new.
    pub fn restore(self, ours: Option<u32>) -> Result<()> {
        let Some(formats) = self.formats else {
            return Ok(());
        };
        if ours.is_some_and(|s| s != sequence_number()) {
            tracing::debug!("clipboard changed meanwhile; not restoring");
            return Ok(());
        }
        let _guard = open()?;
        // SAFETY: the clipboard is open on this thread (`_guard`).
        unsafe {
            EmptyClipboard().map_err(os_err)?;
            for (format, bytes) in &formats {
                if let Err(e) = put(*format, bytes) {
                    tracing::debug!("cannot restore clipboard format {format}: {e}");
                }
            }
        }
        Ok(())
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

    #[test]
    fn memory_formats() {
        assert!(is_memory_format(CF_UNICODETEXT));
        assert!(is_memory_format(8)); // CF_DIB
        assert!(is_memory_format(15)); // CF_HDROP
        assert!(is_memory_format(0xC123)); // registered (HTML Format...)
        assert!(!is_memory_format(2));
        assert!(!is_memory_format(14));
        assert!(!is_memory_format(0x250));
    }

    #[test]
    fn utf16_payload_is_nul_terminated() {
        assert_eq!(utf16_bytes("a"), [b'a', 0, 0, 0]);
    }

    /// Touches the real clipboard: `cargo test -p samtix-platform -- --ignored clipboard_round_trip`.
    #[test]
    #[ignore = "uses the real clipboard"]
    fn clipboard_round_trip() {
        let backup = ClipboardBackup::save().expect("save");
        let seq = set_text_transient("Samtix سمتكس 😀").expect("set");
        assert_eq!(get_text().expect("get").as_deref(), Some("Samtix سمتكس 😀"));
        backup.restore(Some(seq)).expect("restore");
    }
}
