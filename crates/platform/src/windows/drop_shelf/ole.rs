//! OLE side of the shelf: the drop target that receives files and data, and
//! the shell data object used to drag items back out.
//!
//! Dropped files (`CF_HDROP`) are kept as references: nothing is copied and
//! the source is told "copy", so it never deletes its originals. Other data
//! is written into the shelf folder, in this order of preference: virtual
//! files (`FileGroupDescriptorW` + `FileContents`, e.g. mail attachments or
//! images dragged from a browser), a PNG image, a DIB image (saved as BMP),
//! a link (`UniformResourceLocatorW`), and finally plain text.

use std::cell::RefCell;
use std::ffi::OsString;
use std::io::Write;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use ::windows::Win32::Foundation::{HGLOBAL, HWND, POINT, POINTL};
use ::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, DVASPECT_CONTENT, FORMATETC,
    IDataObject, IStream, STGMEDIUM, STREAM_SEEK_SET, TYMED, TYMED_HGLOBAL, TYMED_ISTREAM,
};
use ::windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use ::windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use ::windows::Win32::System::Ole::{
    CF_DIB, CF_HDROP, CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK,
    DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, ReleaseStgMedium,
};
use ::windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use ::windows::Win32::UI::Shell::Common::ITEMIDLIST;
use ::windows::Win32::UI::Shell::{
    BHID_DataObject, CLSID_DragDropHelper, DragQueryFileW, FD_ATTRIBUTES, FD_FILESIZE,
    FILEDESCRIPTORW, FILEGROUPDESCRIPTORW, HDROP, IDropTargetHelper, IShellItemArray,
    SHCreateDataObject, SHCreateShellItemArrayFromIDLists, SHParseDisplayName,
};
use ::windows::core::{HSTRING, PCWSTR, Ref, implement, w};

use crate::drop_shelf::{self as facade, Added, ShelfTexts};

/// Effects the shelf offers when items are dragged out. Never "move": a move
/// would take the user's original away from where it was.
pub(super) const OUT_EFFECTS: DROPEFFECT = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0);

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

struct Formats {
    group: u16,
    contents: u16,
    png: u16,
    url: u16,
}

fn formats() -> Formats {
    let reg = |name: PCWSTR| {
        // SAFETY: a static NUL-terminated name; registering an existing
        // format returns its id.
        unsafe { RegisterClipboardFormatW(name) as u16 }
    };
    Formats {
        group: reg(w!("FileGroupDescriptorW")),
        contents: reg(w!("FileContents")),
        png: reg(w!("PNG")),
        url: reg(w!("UniformResourceLocatorW")),
    }
}

fn fmt(cf: u16, lindex: i32, tymed: TYMED) -> FORMATETC {
    FORMATETC {
        cfFormat: cf,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex,
        tymed: tymed.0 as u32,
    }
}

fn has(data: &IDataObject, cf: u16, tymed: TYMED) -> bool {
    let f = fmt(cf, -1, tymed);
    // SAFETY: `f` is a fully initialized FORMATETC that outlives the call.
    unsafe { data.QueryGetData(&f) }.is_ok()
}

/// Whether the shelf can take anything from `data`.
pub(super) fn can_accept(data: &IDataObject) -> bool {
    let f = formats();
    has(data, CF_HDROP.0, TYMED_HGLOBAL)
        || has(data, f.group, TYMED_HGLOBAL)
        || has(data, f.png, TYMED(TYMED_HGLOBAL.0 | TYMED_ISTREAM.0))
        || has(data, CF_DIB.0, TYMED_HGLOBAL)
        || has(data, f.url, TYMED_HGLOBAL)
        || has(data, CF_UNICODETEXT.0, TYMED_HGLOBAL)
}

/// The effect to report for a drop the source allows `allowed` for.
pub(super) fn choose_effect(allowed: DROPEFFECT) -> DROPEFFECT {
    if allowed.0 & DROPEFFECT_COPY.0 != 0 {
        DROPEFFECT_COPY
    } else if allowed.0 & DROPEFFECT_LINK.0 != 0 {
        DROPEFFECT_LINK
    } else {
        DROPEFFECT_NONE
    }
}

/// A storage medium released when dropped.
struct Medium(STGMEDIUM);

impl Drop for Medium {
    fn drop(&mut self) {
        // SAFETY: the medium came from IDataObject::GetData and is released
        // exactly once, here.
        unsafe { ReleaseStgMedium(&mut self.0) };
    }
}

fn get(data: &IDataObject, cf: u16, lindex: i32, tymed: TYMED) -> Option<Medium> {
    let f = fmt(cf, lindex, tymed);
    // SAFETY: `f` is valid for the call; on success we own the medium.
    unsafe { data.GetData(&f) }.ok().map(Medium)
}

impl Medium {
    fn hglobal(&self) -> Option<HGLOBAL> {
        // SAFETY: reading the union member that `tymed` says is valid.
        (self.0.tymed == TYMED_HGLOBAL.0 as u32).then_some(unsafe { self.0.u.hGlobal })
    }

    fn stream(&self) -> Option<IStream> {
        if self.0.tymed != TYMED_ISTREAM.0 as u32 {
            return None;
        }
        // SAFETY: `tymed` says the stream member is valid; it is cloned
        // (AddRef), the medium keeps its own reference until released.
        unsafe { (*self.0.u.pstm).clone() }
    }

    /// Bytes of an HGLOBAL medium.
    fn bytes(&self) -> Option<Vec<u8>> {
        let h = self.hglobal()?;
        // SAFETY: the block belongs to the medium, which outlives this
        // function; it is locked only to copy GlobalSize bytes out and
        // unlocked right after.
        unsafe {
            let size = GlobalSize(h);
            let p = GlobalLock(h).cast::<u8>().cast_const();
            if p.is_null() {
                return None;
            }
            let out = std::slice::from_raw_parts(p, size).to_vec();
            let _ = GlobalUnlock(h);
            Some(out)
        }
    }
}

fn utf16_until_nul(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn hdrop_paths(m: &Medium) -> Vec<PathBuf> {
    let Some(h) = m.hglobal() else {
        return Vec::new();
    };
    let hdrop = HDROP(h.0);
    // SAFETY: the HGLOBAL of a CF_HDROP medium is a DROPFILES block, valid
    // while the medium lives. 0xFFFFFFFF asks for the count.
    let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
    let mut out = Vec::new();
    for i in 0..count {
        // SAFETY: `i` < count; a `None` buffer returns the length.
        let len = unsafe { DragQueryFileW(hdrop, i, None) } as usize;
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len + 1];
        // SAFETY: `buf` has room for `len` units plus the NUL.
        let copied = unsafe { DragQueryFileW(hdrop, i, Some(&mut buf)) } as usize;
        buf.truncate(copied.min(len));
        out.push(PathBuf::from(OsString::from_wide(&buf)));
    }
    out
}

/// Copy a stream into `file`.
fn copy_stream(stream: &IStream, file: &mut std::fs::File) -> std::io::Result<()> {
    // SAFETY: rewinding a stream we hold a reference to; a stream that
    // cannot seek is read from where it is.
    let _ = unsafe { stream.Seek(0, STREAM_SEEK_SET, None) };
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let mut read = 0u32;
        // SAFETY: `buf` is writable for its full length; `read` receives
        // the number of bytes written into it.
        let hr = unsafe { stream.Read(buf.as_mut_ptr().cast(), buf.len() as u32, Some(&mut read)) };
        if hr.is_err() {
            return Err(std::io::Error::other(hr.message()));
        }
        if read == 0 {
            return Ok(());
        }
        file.write_all(&buf[..read as usize])?;
    }
}

fn virtual_files(data: &IDataObject, f: &Formats, store: &Path, texts: &ShelfTexts) -> Vec<Added> {
    let Some(group) = get(data, f.group, -1, TYMED_HGLOBAL) else {
        return Vec::new();
    };
    let Some(bytes) = group.bytes() else {
        return Vec::new();
    };
    let head = size_of::<u32>();
    let one = size_of::<FILEDESCRIPTORW>();
    let Some(count) = bytes
        .get(..head)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    else {
        return Vec::new();
    };
    let offset = std::mem::offset_of!(FILEGROUPDESCRIPTORW, fgd);
    let mut out = Vec::new();
    for i in 0..count as usize {
        let start = offset + i * one;
        let Some(raw) = bytes.get(start..start + one) else {
            break;
        };
        // SAFETY: `raw` holds exactly one FILEDESCRIPTORW (plain data, any
        // bit pattern valid); read unaligned from the copied bytes.
        let d: FILEDESCRIPTORW = unsafe { std::ptr::read_unaligned(raw.as_ptr().cast()) };
        // Fields are copied out by value: the struct is packed.
        let flags = d.dwFlags;
        let attributes = d.dwFileAttributes;
        if flags & FD_ATTRIBUTES.0 as u32 != 0 && attributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            continue;
        }
        let name_buf = d.cFileName;
        let name_len = name_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(name_buf.len());
        let name = String::from_utf16_lossy(&name_buf[..name_len]);
        let (high, low) = (d.nFileSizeHigh, d.nFileSizeLow);
        let size =
            (flags & FD_FILESIZE.0 as u32 != 0).then(|| (u64::from(high) << 32) | u64::from(low));
        let Some(m) = get(
            data,
            f.contents,
            i as i32,
            TYMED(TYMED_HGLOBAL.0 | TYMED_ISTREAM.0),
        ) else {
            tracing::warn!("drop shelf: no contents for virtual file {i}");
            continue;
        };
        let clean = samtix_drop_shelf_core::naming::sanitize_file_name(&name, &texts.file_name);
        let written = (|| -> std::io::Result<PathBuf> {
            let path = facade::new_entry_file(store, &clean)?;
            let mut file = std::fs::File::create(&path)?;
            if let Some(s) = m.stream() {
                copy_stream(&s, &mut file)?;
            } else if let Some(mut b) = m.bytes() {
                if let Some(n) = size {
                    b.truncate(usize::try_from(n).unwrap_or(usize::MAX));
                }
                file.write_all(&b)?;
            } else {
                return Err(std::io::Error::other("unsupported medium"));
            }
            Ok(path)
        })();
        match written {
            Ok(path) => out.push(Added { path, stored: true }),
            Err(e) => tracing::warn!("drop shelf: cannot store {clean}: {e}"),
        }
    }
    out
}

fn png(data: &IDataObject, f: &Formats, store: &Path, texts: &ShelfTexts) -> Option<Added> {
    let m = get(data, f.png, -1, TYMED(TYMED_HGLOBAL.0 | TYMED_ISTREAM.0))?;
    let name = format!("{}.png", texts.image_name);
    let clean = samtix_drop_shelf_core::naming::sanitize_file_name(&name, "Image.png");
    let path = facade::new_entry_file(store, &clean).ok()?;
    let mut file = std::fs::File::create(&path).ok()?;
    if let Some(s) = m.stream() {
        copy_stream(&s, &mut file).ok()?;
    } else {
        file.write_all(&m.bytes()?).ok()?;
    }
    Some(Added { path, stored: true })
}

/// A CF_DIB block as a BMP file.
fn bmp_from_dib(dib: &[u8]) -> Option<Vec<u8>> {
    let header = dib.get(..40)?;
    let rd =
        |o: usize| u32::from_le_bytes([header[o], header[o + 1], header[o + 2], header[o + 3]]);
    let hsize = rd(0) as usize;
    let bits = u16::from_le_bytes([header[14], header[15]]);
    let compression = rd(16);
    let used = rd(32) as usize;
    let colors = if used > 0 {
        used
    } else if bits <= 8 {
        1usize << bits
    } else {
        0
    };
    // BI_BITFIELDS with a plain 40-byte header carries three masks.
    let masks = if compression == 3 && hsize == 40 {
        12
    } else {
        0
    };
    let offset = 14 + hsize + masks + colors * 4;
    let total = 14 + dib.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&u32::try_from(total).ok()?.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&u32::try_from(offset).ok()?.to_le_bytes());
    out.extend_from_slice(dib);
    Some(out)
}

fn dib(data: &IDataObject, store: &Path, texts: &ShelfTexts) -> Option<Added> {
    let m = get(data, CF_DIB.0, -1, TYMED_HGLOBAL)?;
    let bmp = bmp_from_dib(&m.bytes()?)?;
    let name = format!("{}.bmp", texts.image_name);
    let path = facade::store_bytes(store, &name, "Image.bmp", &bmp).ok()?;
    Some(Added { path, stored: true })
}

/// Read everything usable out of a dropped data object.
pub(super) fn extract(data: &IDataObject, store: &Path, texts: &ShelfTexts) -> Vec<Added> {
    let f = formats();
    if let Some(m) = get(data, CF_HDROP.0, -1, TYMED_HGLOBAL) {
        let paths = hdrop_paths(&m);
        if !paths.is_empty() {
            return paths
                .into_iter()
                .map(|path| Added {
                    path,
                    stored: false,
                })
                .collect();
        }
    }
    let virt = virtual_files(data, &f, store, texts);
    if !virt.is_empty() {
        return virt;
    }
    if let Some(a) = png(data, &f, store, texts).or_else(|| dib(data, store, texts)) {
        return vec![a];
    }
    if let Some(url) = get(data, f.url, -1, TYMED_HGLOBAL)
        .and_then(|m| m.bytes())
        .map(|b| utf16_until_nul(&b))
        .filter(|u| !u.trim().is_empty())
    {
        return facade::store_url(store, &url, texts)
            .map(|path| vec![Added { path, stored: true }])
            .unwrap_or_default();
    }
    if let Some(text) = get(data, CF_UNICODETEXT.0, -1, TYMED_HGLOBAL)
        .and_then(|m| m.bytes())
        .map(|b| utf16_until_nul(&b))
        .filter(|t| !t.trim().is_empty())
    {
        return facade::store_text(store, &text, texts)
            .map(|path| vec![Added { path, stored: true }])
            .unwrap_or_default();
    }
    Vec::new()
}

// ---------------------------------------------------------------------------
// Dragging out
// ---------------------------------------------------------------------------

/// Absolute item id lists, freed on drop.
struct Pidls(Vec<*mut ITEMIDLIST>);

impl Drop for Pidls {
    fn drop(&mut self) {
        for p in self.0.drain(..) {
            // SAFETY: each pointer came from SHParseDisplayName and is freed
            // once, with the allocator it was made with.
            unsafe { CoTaskMemFree(Some(p as *const _)) };
        }
    }
}

/// A shell data object for `paths` (files and folders, from any folders),
/// as Explorer would build it. Paths that no longer exist are skipped.
pub(super) fn data_object(paths: &[PathBuf]) -> Option<IDataObject> {
    let mut pidls = Pidls(Vec::new());
    for p in paths {
        let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
        // SAFETY: a valid NUL-terminated path; on success `pidl` receives a
        // CoTaskMem allocation owned by `pidls`.
        let ok =
            unsafe { SHParseDisplayName(&HSTRING::from(p.as_os_str()), None, &mut pidl, 0, None) };
        if ok.is_ok() && !pidl.is_null() {
            pidls.0.push(pidl);
        }
    }
    if pidls.0.is_empty() {
        return None;
    }
    let list: Vec<*const ITEMIDLIST> = pidls.0.iter().map(|p| p.cast_const()).collect();
    // SAFETY: `list` holds valid absolute id lists that outlive the calls;
    // the shell copies what it keeps.
    unsafe {
        let from_array = SHCreateShellItemArrayFromIDLists(&list).and_then(|a: IShellItemArray| {
            a.BindToHandler::<_, IDataObject>(None, &BHID_DataObject)
        });
        match from_array {
            Ok(d) => Some(d),
            Err(e) => {
                tracing::debug!(
                    "drop shelf: item array data object failed ({e}), trying desktop-relative"
                );
                SHCreateDataObject::<_, IDataObject>(None, Some(&list), None).ok()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Drop target
// ---------------------------------------------------------------------------

/// Callbacks of the drop target into the window (always called on the
/// shelf thread, which registered the target).
pub(super) trait DropSink {
    /// Something is over the shelf (`true`) or left it (`false`).
    fn hover(&self, on: bool);
    /// The shelf is dragging its own items out (ignore drops on itself).
    fn busy(&self) -> bool;
    /// Store folder and texts for written items.
    fn store(&self) -> Option<(PathBuf, ShelfTexts)>;
    fn dropped(&self, added: Vec<Added>);
}

thread_local! {
    /// The shell's drag image helper, on the shelf thread.
    static HELPER: RefCell<Option<IDropTargetHelper>> = const { RefCell::new(None) };
}

fn helper() -> Option<IDropTargetHelper> {
    HELPER.with(|h| h.borrow().clone())
}

/// The drop target. OLE calls it only on the thread that registered it (the
/// shelf thread), but `#[implement]` asks for `Send + Sync`, so its state is
/// plain data and the COM helper lives in a thread local.
#[implement(IDropTarget)]
pub(super) struct DropTarget {
    hwnd: isize,
    accept: AtomicBool,
    sink: Box<dyn DropSink + Send + Sync>,
}

impl DropTarget {
    pub(super) fn new(hwnd: HWND, sink: Box<dyn DropSink + Send + Sync>) -> Self {
        // SAFETY: plain in-process COM creation on this (OLE-initialized)
        // thread; without the helper the drag image just hides over us.
        let h: Option<IDropTargetHelper> =
            unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok();
        HELPER.with(|c| *c.borrow_mut() = h);
        Self {
            hwnd: hwnd.0 as isize,
            accept: AtomicBool::new(false),
            sink,
        }
    }

    fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }
}

fn point(pt: &POINTL) -> POINT {
    POINT { x: pt.x, y: pt.y }
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> ::windows::core::Result<()> {
        let accept = !self.sink.busy() && pdataobj.as_ref().is_some_and(can_accept);
        self.accept.store(accept, Ordering::Relaxed);
        // SAFETY: OLE passes a valid in/out effect pointer.
        let effect = unsafe {
            let e = if accept {
                choose_effect(*pdweffect)
            } else {
                DROPEFFECT_NONE
            };
            *pdweffect = e;
            e
        };
        if let (Some(h), Some(d)) = (helper(), pdataobj.as_ref()) {
            // SAFETY: forwarding to the shell's drag image helper with our
            // own window and the data object OLE handed us.
            let _ = unsafe { h.DragEnter(self.hwnd(), d, &point(pt), effect) };
        }
        self.sink.hover(accept);
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> ::windows::core::Result<()> {
        // SAFETY: OLE passes a valid in/out effect pointer.
        let effect = unsafe {
            let e = if self.accept.load(Ordering::Relaxed) {
                choose_effect(*pdweffect)
            } else {
                DROPEFFECT_NONE
            };
            *pdweffect = e;
            e
        };
        if let Some(h) = helper() {
            // SAFETY: see DragEnter.
            let _ = unsafe { h.DragOver(&point(pt), effect) };
        }
        Ok(())
    }

    fn DragLeave(&self) -> ::windows::core::Result<()> {
        if let Some(h) = helper() {
            // SAFETY: see DragEnter.
            let _ = unsafe { h.DragLeave() };
        }
        self.accept.store(false, Ordering::Relaxed);
        self.sink.hover(false);
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Ref<IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> ::windows::core::Result<()> {
        // SAFETY: OLE passes a valid in/out effect pointer.
        let effect = unsafe {
            let e = if self.accept.load(Ordering::Relaxed) {
                choose_effect(*pdweffect)
            } else {
                DROPEFFECT_NONE
            };
            *pdweffect = e;
            e
        };
        if let (Some(h), Some(d)) = (helper(), pdataobj.as_ref()) {
            // SAFETY: see DragEnter.
            let _ = unsafe { h.Drop(d, &point(pt), effect) };
        }
        self.sink.hover(false);
        let accept = self.accept.swap(false, Ordering::Relaxed);
        if accept
            && effect != DROPEFFECT_NONE
            && let (Some(d), Some((store, texts))) = (pdataobj.as_ref(), self.sink.store())
        {
            let added = extract(d, &store, &texts);
            if added.is_empty() {
                // SAFETY: as above.
                unsafe { *pdweffect = DROPEFFECT_NONE };
            } else {
                self.sink.dropped(added);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_never_move() {
        use ::windows::Win32::System::Ole::DROPEFFECT_MOVE;
        let all = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
        assert_eq!(choose_effect(all), DROPEFFECT_COPY);
        assert_eq!(
            choose_effect(DROPEFFECT(DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0)),
            DROPEFFECT_LINK
        );
        assert_eq!(choose_effect(DROPEFFECT_MOVE), DROPEFFECT_NONE);
        assert_eq!(OUT_EFFECTS.0 & DROPEFFECT_MOVE.0, 0);
    }

    #[test]
    fn dib_to_bmp() {
        // 1x1 24-bit DIB: 40-byte header + 4 bytes of (padded) pixels.
        let mut dib = vec![0u8; 44];
        dib[0] = 40;
        dib[4] = 1; // width
        dib[8] = 1; // height
        dib[12] = 1; // planes
        dib[14] = 24; // bit count
        let bmp = bmp_from_dib(&dib).expect("bmp");
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(u32::from_le_bytes([bmp[2], bmp[3], bmp[4], bmp[5]]), 58);
        assert_eq!(u32::from_le_bytes([bmp[10], bmp[11], bmp[12], bmp[13]]), 54);
        assert!(bmp_from_dib(&[0; 10]).is_none());
    }

    #[test]
    fn utf16_text() {
        let b: Vec<u8> = "hi\0junk"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(utf16_until_nul(&b), "hi");
    }
}
