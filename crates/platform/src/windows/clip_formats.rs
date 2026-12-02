//! Reading and writing clipboard formats for the Clipboard tool.
//!
//! Privacy formats follow the Windows documentation for clipboard monitors
//! ("Cloud Clipboard and Clipboard History Formats"):
//! `ExcludeClipboardContentFromMonitorProcessing` (present = do not look),
//! `CanIncludeInClipboardHistory` and `CanUploadToCloudClipboard` (DWORD 0 =
//! do not keep / do not upload). KeePass-style `Clipboard Viewer Ignore` is
//! honoured too. [`clipboard_meta`] checks them before any content is read.

use std::time::Duration;

use ::windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use ::windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use ::windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use ::windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
use ::windows::core::{PCWSTR, w};

use super::os_err;
use crate::clipboard_tool::{ClipData, ClipMeta, ReadRequest};
use crate::{PlatformError, Result};

const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const CF_DIB: u32 = 8;
const OPEN_ATTEMPTS: u32 = 10;
const RETRY_DELAY: Duration = Duration::from_millis(15);

/// Marker format Samtix adds to everything it puts on the clipboard, so its
/// own writes are not recorded again (or pushed onto the paste stack).
const MARKER: PCWSTR = w!("Samtix.Clipboard.Internal");

fn format(name: PCWSTR) -> u32 {
    // SAFETY: `name` is a static NUL-terminated string. Registering an
    // existing name returns the same id.
    unsafe { RegisterClipboardFormatW(name) }
}

fn available(fmt: u32) -> bool {
    // SAFETY: plain query on the open clipboard.
    fmt != 0 && unsafe { IsClipboardFormatAvailable(fmt) }.is_ok()
}

/// Closes the clipboard when dropped.
struct Opened;

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: only constructed after OpenClipboard succeeded on this thread.
        let _ = unsafe { CloseClipboard() };
    }
}

fn open(owner: Option<HWND>) -> Result<Opened> {
    let mut last = None;
    for _ in 0..OPEN_ATTEMPTS {
        // SAFETY: `owner` is our own window or none; closed by `Opened`.
        match unsafe { OpenClipboard(owner) } {
            Ok(()) => return Ok(Opened),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(RETRY_DELAY);
    }
    Err(last.map_or_else(|| PlatformError::Os("clipboard busy".into()), os_err))
}

/// Copy a clipboard block of at most `max` bytes (the clipboard is open).
fn read_block(fmt: u32, max: usize) -> Option<Vec<u8>> {
    with_block(fmt, max, <[u8]>::to_vec)
}

/// Run `f` on a locked clipboard block of at most `max` bytes. A larger
/// block is skipped before anything is copied: its size comes from
/// `GlobalSize` on the handle. Windows has no way to learn a format's size
/// without `GetClipboardData` (which renders a delayed format), so callers
/// avoid asking for formats they do not need at all.
fn with_block<R>(fmt: u32, max: usize, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
    if !available(fmt) {
        return None;
    }
    // SAFETY: the clipboard is open on this thread. The handle belongs to
    // the clipboard; it is only locked for reading, its size is checked
    // before the slice is formed, and it is unlocked before returning.
    unsafe {
        let h = GetClipboardData(fmt).ok()?;
        let g = HGLOBAL(h.0);
        let size = GlobalSize(g);
        if size == 0 || size > max {
            return None;
        }
        let p = GlobalLock(g).cast::<u8>();
        if p.is_null() {
            return None;
        }
        let r = f(std::slice::from_raw_parts(p, size));
        let _ = GlobalUnlock(g);
        Some(r)
    }
}

fn dword_is_zero(fmt: u32) -> bool {
    with_block(fmt, 64, |b| b.get(..4).is_some_and(|d| d == [0, 0, 0, 0])).unwrap_or(false)
}

fn owner_path() -> String {
    // SAFETY: plain queries.
    let owner = unsafe { GetClipboardOwner() }
        .ok()
        .filter(|h| !h.is_invalid())
        .or_else(|| {
            let fg = unsafe { GetForegroundWindow() };
            (!fg.is_invalid()).then_some(fg)
        });
    owner
        .and_then(super::always_on_top::process_path)
        .unwrap_or_default()
}

pub fn clipboard_meta() -> Result<ClipMeta> {
    let _open = open(super::clip_window::clipboard_owner())?;
    let png = format(w!("PNG"));
    let has_text = available(CF_UNICODETEXT);
    let has_html = available(format(w!("HTML Format")));
    let has_files = available(CF_HDROP);
    // The picture's size is only needed when the copy is just a picture:
    // a text or file copy is never stored as an image. Asking for it makes
    // the source app render the image (Excel and Word offer one with every
    // copy), so it is skipped otherwise.
    let image_only = !(has_text || has_html || has_files);
    let mut meta = ClipMeta {
        // SAFETY: plain query.
        sequence: unsafe { GetClipboardSequenceNumber() },
        owner_path: owner_path(),
        exclude_monitor: available(format(w!("ExcludeClipboardContentFromMonitorProcessing")))
            || available(format(w!("Clipboard Viewer Ignore"))),
        no_history: dword_is_zero(format(w!("CanIncludeInClipboardHistory"))),
        no_cloud: dword_is_zero(format(w!("CanUploadToCloudClipboard"))),
        ours: available(format(MARKER)),
        has_text,
        has_html,
        has_rtf: available(format(w!("Rich Text Format"))),
        has_image: available(png) || available(CF_DIB),
        has_files,
        image_size: None,
    };
    // Private or Samtix's own copies are never read, not even a header.
    meta.image_size = if image_only && meta.has_image && !meta.ours && !meta.is_private() {
        with_block(png, usize::MAX, png_dims).flatten().or_else(|| {
            with_block(CF_DIB, usize::MAX, |b| {
                let w = i32::from_le_bytes(b.get(4..8)?.try_into().ok()?);
                let h = i32::from_le_bytes(b.get(8..12)?.try_into().ok()?);
                (w > 0 && h != 0).then(|| (w as u32, h.unsigned_abs()))
            })
            .flatten()
        })
    } else {
        None
    };
    Ok(meta)
}

/// Width and height from a PNG header.
fn png_dims(b: &[u8]) -> Option<(u32, u32)> {
    if b.get(..8)? != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let w = u32::from_be_bytes(b.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(b.get(20..24)?.try_into().ok()?);
    Some((w, h))
}

pub fn read_clipboard(req: &ReadRequest) -> Result<ClipData> {
    let _open = open(super::clip_window::clipboard_owner())?;
    let max = req.max_bytes.max(1);
    let mut d = ClipData::default();
    if req.text {
        d.text = with_block(CF_UNICODETEXT, max, |b| {
            let units: Vec<u16> = b
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c))
                .take_while(|u| *u != 0)
                .collect();
            String::from_utf16_lossy(&units)
        });
        if d.text.is_none() && available(CF_UNICODETEXT) {
            // The text is over the limit: the copy is not kept, so its
            // other formats are not rendered or copied either.
            return Ok(ClipData::default());
        }
    }
    if req.html {
        d.html = read_block(format(w!("HTML Format")), max);
    }
    if req.rtf {
        d.rtf = read_block(format(w!("Rich Text Format")), max);
    }
    if req.image {
        d.png = read_block(format(w!("PNG")), max);
        if d.png.is_none() {
            d.dib = read_block(CF_DIB, max);
        }
    }
    if req.files {
        d.hdrop = read_block(CF_HDROP, max);
    }
    Ok(d)
}

/// Hand `bytes` (plus `extra` zero bytes) to the clipboard as `fmt`.
fn set_block(fmt: u32, bytes: &[u8], extra: usize) -> Result<()> {
    let len = bytes.len() + extra;
    // SAFETY: the clipboard is open and emptied by the caller. The block is
    // allocated with the exact size, filled while locked, and either owned by
    // the system after SetClipboardData or freed here on failure.
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, len.max(1)).map_err(os_err)?;
        let dst = GlobalLock(mem).cast::<u8>();
        if dst.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err(PlatformError::Os("GlobalLock failed".into()));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
        std::ptr::write_bytes(dst.add(bytes.len()), 0, len.max(1) - bytes.len());
        let _ = GlobalUnlock(mem);
        if let Err(e) = SetClipboardData(fmt, Some(HANDLE(mem.0))) {
            let _ = GlobalFree(Some(mem));
            return Err(os_err(e));
        }
    }
    Ok(())
}

/// Replace the clipboard with `data` (every format present), marked as
/// Samtix's own so the listener ignores it.
pub fn write_clipboard(data: &ClipData) -> Result<()> {
    let _open = open(super::clip_window::clipboard_owner())?;
    // SAFETY: the clipboard is open on this thread.
    unsafe { EmptyClipboard() }.map_err(os_err)?;
    if let Some(t) = &data.text {
        let bytes: Vec<u8> = t.encode_utf16().flat_map(u16::to_le_bytes).collect();
        set_block(CF_UNICODETEXT, &bytes, 2)?;
    }
    if let Some(h) = &data.html {
        set_block(format(w!("HTML Format")), h, 1)?;
    }
    if let Some(r) = &data.rtf {
        set_block(format(w!("Rich Text Format")), r, 1)?;
    }
    if let Some(p) = &data.png {
        set_block(format(w!("PNG")), p, 0)?;
    }
    if let Some(d) = &data.dib {
        set_block(CF_DIB, d, 0)?;
    }
    if let Some(f) = &data.hdrop {
        set_block(CF_HDROP, f, 0)?;
    }
    if data.private {
        set_block(
            format(w!("ExcludeClipboardContentFromMonitorProcessing")),
            &[0],
            0,
        )?;
    }
    if data.unmarked {
        return Ok(());
    }
    set_block(format(MARKER), &[1], 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_header_size() {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend_from_slice(&640u32.to_be_bytes());
        b.extend_from_slice(&480u32.to_be_bytes());
        assert_eq!(png_dims(&b), Some((640, 480)));
        assert_eq!(png_dims(b"nope"), None);
    }

    /// Puts its own test data on the clipboard and restores the previous
    /// text afterwards. Run with `--ignored` on a desktop session only:
    /// `cargo test -p samtix-platform clip_formats_live -- --ignored`.
    #[test]
    #[ignore = "uses the real clipboard"]
    fn clip_formats_live() {
        let before = read_clipboard(&ReadRequest {
            text: true,
            max_bytes: 1 << 20,
            ..Default::default()
        })
        .ok()
        .and_then(|d| d.text);
        let data = ClipData {
            text: Some("Samtix test سمت".into()),
            html: Some(b"<b>Samtix</b>".to_vec()),
            ..Default::default()
        };
        write_clipboard(&data).expect("write");
        let meta = clipboard_meta().expect("meta");
        assert!(meta.ours && meta.has_text && meta.has_html && !meta.is_private());
        let back = read_clipboard(&ReadRequest {
            text: true,
            html: true,
            max_bytes: 1 << 20,
            ..Default::default()
        })
        .expect("read");
        assert_eq!(back.text.as_deref(), Some("Samtix test سمت"));
        assert_eq!(
            back.html.as_deref().map(|h| &h[..13]),
            Some(&b"<b>Samtix</b>"[..])
        );
        // Restore (as text only; richer formats of the user's copy are lost).
        let restore = ClipData {
            text: before,
            ..Default::default()
        };
        if restore.text.is_some() {
            let _ = write_clipboard(&restore);
        }
    }
}
