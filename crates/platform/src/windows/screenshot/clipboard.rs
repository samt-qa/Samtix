//! The screenshot on the clipboard, with delayed rendering.
//!
//! `SetClipboardData(format, NULL)` announces a format without data; Windows
//! sends `WM_RENDERFORMAT` to the owner window when a program actually asks
//! for it. Formats offered, in this order:
//!
//! - `PNG` (registered format; Office, browsers, chat apps), encoded on demand;
//! - `CF_DIB` (24-bit, every program; Windows synthesizes `CF_DIBV5` and
//!   `CF_BITMAP` from it);
//! - optionally `CF_HDROP` + `Preferred DropEffect` (copy), so pasting into an
//!   Explorer folder or on the desktop creates an image file.
//!
//! When `CF_HDROP` is requested, the program reading the clipboard is the one
//! that has it open (`GetOpenClipboardWindow`). If it is Explorer and an
//! Explorer folder or the desktop has the focus, the file format follows the
//! "when pasting in a folder" setting (asking with a small dialog if needed);
//! any other program gets the default format silently. Explorer also reads
//! the file list on its own (a folder window opening): when the dialog would
//! be needed but no paste gesture is seen, the request is left unrendered so
//! the real paste asks again. The file is written to
//! `%TEMP%\Samtix\Screenshots` (or the already saved file is reused) and
//! Explorer copies it into the target folder.
//!
//! The owner is a message-only window that exists only while Samtix owns the
//! clipboard: it is destroyed when another program takes the clipboard
//! (`WM_DESTROYCLIPBOARD`) or when the module is turned off. Before it goes,
//! `WM_RENDERALLFORMATS` renders the picture formats, so the screenshot stays
//! pasteable as an image after Samtix exits.
//!
//! Memory: a 4K capture is ~33 MB of raw pixels (a multi-monitor one well
//! over 100 MB), held as long as Samtix owns the clipboard. Right after
//! copying, a background thread compresses the pixels losslessly ([`pack`];
//! this crate has no image codecs, so it is a small QOI-style coder that
//! shrinks screenshots several times over) and the raw pixels are dropped.
//! A request is rendered from the compressed copy, unpacked for that one
//! render; one that arrives before compression is done uses the raw pixels.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::thread::JoinHandle;
use std::time::Duration;

use ::windows::Win32::Foundation::{
    GetLastError, GlobalFree, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, SetLastError, WIN32_ERROR,
    WPARAM,
};
use ::windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardOwner, GetOpenClipboardWindow, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClassNameW, GetForegroundWindow,
    GetWindowThreadProcessId, HWND_MESSAGE, PostMessageW, RegisterClassW, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WM_DESTROYCLIPBOARD, WM_RENDERALLFORMATS, WM_RENDERFORMAT, WNDCLASSW,
};
use ::windows::core::{PCWSTR, w};

use super::super::os_err;
use super::card;
use crate::screenshot::{
    ClipboardImage, FolderPaste, Image, ImageFormat, dib, drop_files, is_folder_paste, paste_dir,
};
use crate::{PlatformError, Result};

const CLASS_NAME: PCWSTR = w!("SamtixScreenshotClipboard");
const WM_RELEASE: u32 = WM_APP + 50;
/// A compression pass finished (posted by its thread).
const WM_PACKED: u32 = WM_APP + 51;
/// Pictures smaller than this (raw) are kept as they are.
const PACK_FROM: usize = 1 << 20;
const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;
const DROPEFFECT_COPY: u32 = 1;
const OPEN_ATTEMPTS: u32 = 10;
const RETRY_DELAY: Duration = Duration::from_millis(15);

struct Owner {
    /// Once `packed` is set, `data.image` is an empty stand-in that only
    /// keeps the width and height.
    data: ClipboardImage,
    /// The pixels, compressed with [`pack`].
    packed: Option<Vec<u8>>,
    /// Files written for pastes of this image.
    files: Vec<PathBuf>,
}

/// A compression pass running on another thread.
struct Packing {
    /// Keeps the pixels the thread reads alive and unchanged: while this
    /// shared handle exists nobody can get `&mut` access to the image.
    image: Rc<Image>,
    thread: Option<JoinHandle<Option<Vec<u8>>>>,
}

impl Drop for Packing {
    fn drop(&mut self) {
        // The pixels must outlive the thread reading them (a few ms at most).
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Read-only view of an image's pixels handed to the compression thread.
struct Pixels {
    ptr: *const u8,
    len: usize,
}

// SAFETY: the bytes are only read. The `Packing` entry created with this
// view holds an `Rc` to the image, so the buffer stays allocated and cannot
// be mutated (no unique owner exists) until that entry has joined the thread.
// The `Rc` itself never leaves the clipboard thread.
unsafe impl Send for Pixels {}

impl Pixels {
    /// # Safety
    /// The image these pixels came from must still be alive and unchanged.
    unsafe fn bytes(&self) -> &[u8] {
        // SAFETY: guaranteed by the caller (see `Packing`); `ptr`/`len` come
        // from a live `Vec<u8>`.
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

thread_local! {
    static OWNER: RefCell<Option<Owner>> = const { RefCell::new(None) };
    /// Compression passes still running or not yet collected.
    static PACKING: RefCell<Vec<Packing>> = const { RefCell::new(Vec::new()) };
    /// The owner window, valid while `OWNER` holds one (read by `wndproc`
    /// without borrowing `OWNER`).
    static HWND_NOW: Cell<isize> = const { Cell::new(0) };
    /// Set while this thread empties the clipboard itself.
    static REPLACING: Cell<bool> = const { Cell::new(false) };
    /// Set while the format dialog is open.
    static ASKING: Cell<bool> = const { Cell::new(false) };
}

/// Input this recent (ms) counts as the click that asked for the paste.
const PASTE_INPUT_MS: u32 = 500;

fn png_format() -> u32 {
    // SAFETY: registering (or looking up) a named format with a static name.
    unsafe { RegisterClipboardFormatW(w!("PNG")) }
}

fn drop_effect_format() -> u32 {
    // SAFETY: as above (CFSTR_PREFERREDDROPEFFECT).
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}

/// Copy `bytes` into a new movable global block.
fn global(bytes: &[u8]) -> Result<HGLOBAL> {
    // SAFETY: the block is allocated with the exact size and filled while
    // locked; on failure it is freed here.
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).map_err(os_err)?;
        let dst = GlobalLock(mem).cast::<u8>();
        if dst.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err(PlatformError::Os("GlobalLock failed".into()));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst, bytes.len());
        let _ = GlobalUnlock(mem);
        Ok(mem)
    }
}

/// Hand `bytes` to the clipboard (which must be open, or this must be a
/// `WM_RENDERFORMAT` reply).
fn put(format: u32, bytes: &[u8]) -> Result<()> {
    let mem = global(bytes)?;
    // SAFETY: on success the system owns the block; on failure we free it.
    unsafe {
        if let Err(e) = SetClipboardData(format, Some(HANDLE(mem.0))) {
            let _ = GlobalFree(Some(mem));
            return Err(os_err(e));
        }
    }
    Ok(())
}

/// Offer `format` for delayed rendering (the clipboard must be open).
/// With NULL data `SetClipboardData` returns NULL even on success, so only
/// a fresh last-error code means it failed.
fn announce(format: u32) -> Result<()> {
    // SAFETY: NULL data = delayed rendering; WM_RENDERFORMAT follows. The
    // last error is cleared first so a stale code is not read as failure.
    unsafe {
        SetLastError(WIN32_ERROR(0));
        match SetClipboardData(format, None) {
            Ok(_) => Ok(()),
            Err(_) if GetLastError() == WIN32_ERROR(0) => Ok(()),
            Err(e) => Err(os_err(e)),
        }
    }
}

/// Closes the clipboard when dropped.
struct Opened;

impl Drop for Opened {
    fn drop(&mut self) {
        // SAFETY: only constructed after OpenClipboard succeeded on this thread.
        let _ = unsafe { CloseClipboard() };
    }
}

fn open(hwnd: HWND) -> Result<Opened> {
    let mut last = None;
    for _ in 0..OPEN_ATTEMPTS {
        // SAFETY: the clipboard is closed again by `Opened`.
        match unsafe { OpenClipboard(Some(hwnd)) } {
            Ok(()) => return Ok(Opened),
            Err(e) => last = Some(e),
        }
        std::thread::sleep(RETRY_DELAY);
    }
    Err(last.map_or_else(|| PlatformError::Os("clipboard busy".into()), os_err))
}

fn owner_window() -> Result<HWND> {
    let now = HWND_NOW.with(Cell::get);
    if now != 0 {
        return Ok(HWND(now as *mut _));
    }
    // SAFETY: registering a class with a 'static name and a valid procedure,
    // then creating a message-only window of it, destroyed in `release`.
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
            WINDOW_EX_STYLE::default(),
            CLASS_NAME,
            w!("Samtix screenshot clipboard"),
            WINDOW_STYLE::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance.into()),
            None,
        )
        .map_err(os_err)?;
        HWND_NOW.with(|h| h.set(hwnd.0 as isize));
        Ok(hwnd)
    }
}

fn remove_files(files: &[PathBuf]) {
    for f in files {
        let _ = std::fs::remove_file(f);
    }
}

pub fn set_clipboard(data: ClipboardImage) -> Result<()> {
    let hwnd = owner_window()?;
    let offer_file = data.offer_file;
    let result = {
        REPLACING.with(|r| r.set(true));
        let r = (|| -> Result<()> {
            let _open = open(hwnd)?;
            // SAFETY: the clipboard is open by this thread (`_open`).
            unsafe { EmptyClipboard() }.map_err(os_err)?;
            announce(png_format())?;
            announce(CF_DIB)?;
            if offer_file {
                announce(CF_HDROP)?;
            }
            if offer_file {
                put(drop_effect_format(), &DROPEFFECT_COPY.to_le_bytes())?;
            }
            Ok(())
        })();
        REPLACING.with(|r| r.set(false));
        r
    };
    let image = Rc::clone(&data.image);
    let old = OWNER.with(|o| {
        o.try_borrow_mut().ok().and_then(|mut o| {
            o.replace(Owner {
                data,
                packed: None,
                files: Vec::new(),
            })
        })
    });
    if let Some(old) = old {
        remove_files(&old.files);
    }
    if result.is_err() {
        release();
    } else if image.bgra.len() >= PACK_FROM {
        start_packing(hwnd, image);
    }
    result
}

/// Compress `image` on another thread; [`WM_PACKED`] collects the result.
fn start_packing(hwnd: HWND, image: Rc<Image>) {
    let pixels = Pixels {
        ptr: image.bgra.as_ptr(),
        len: image.bgra.len(),
    };
    let target = hwnd.0 as isize;
    let spawned = std::thread::Builder::new()
        .name("samtix-screenshot-pack".into())
        .spawn(move || {
            // SAFETY: the `Packing` entry pushed below keeps the image alive
            // and unchanged until this thread has been joined.
            let packed = pack(unsafe { pixels.bytes() });
            // SAFETY: posting to our owner window; it is destroyed only
            // after this thread is joined (`release`).
            let _ = unsafe {
                PostMessageW(
                    Some(HWND(target as *mut _)),
                    WM_PACKED,
                    WPARAM(0),
                    LPARAM(0),
                )
            };
            packed
        });
    match spawned {
        Ok(thread) => PACKING.with(|p| {
            let job = Packing {
                image,
                thread: Some(thread),
            };
            match p.try_borrow_mut() {
                Ok(mut p) => p.push(job),
                // Never expected; dropping the job waits for the thread.
                Err(_) => drop(job),
            }
        }),
        Err(e) => tracing::debug!("screenshot clipboard: cannot compress: {e}"),
    }
}

/// Take finished compression passes; the current picture's raw pixels are
/// dropped in favour of the compressed copy.
fn collect_packed() {
    let done: Vec<Packing> = PACKING.with(|p| {
        let Ok(mut p) = p.try_borrow_mut() else {
            return Vec::new();
        };
        let (done, running) = std::mem::take(&mut *p)
            .into_iter()
            .partition(|j| j.thread.as_ref().is_none_or(JoinHandle::is_finished));
        *p = running;
        done
    });
    for mut job in done {
        let Some(Ok(Some(packed))) = job.thread.take().map(JoinHandle::join) else {
            continue;
        };
        OWNER.with(|o| {
            if let Ok(mut o) = o.try_borrow_mut()
                && let Some(o) = o.as_mut()
                && o.packed.is_none()
                && Rc::ptr_eq(&o.data.image, &job.image)
            {
                tracing::debug!(
                    raw = job.image.bgra.len(),
                    packed = packed.len(),
                    "screenshot clipboard compressed"
                );
                o.data.image = Rc::new(Image {
                    width: job.image.width,
                    height: job.image.height,
                    bgra: Vec::new(),
                });
                o.packed = Some(packed);
            }
        });
    }
}

/// The picture's pixels: the originals, or unpacked for one render.
fn pixels_of(o: &Owner) -> Option<Rc<Image>> {
    let Some(packed) = &o.packed else {
        return Some(Rc::clone(&o.data.image));
    };
    let (width, height) = (o.data.image.width, o.data.image.height);
    let count = width as usize * height as usize;
    let bgra = unpack(packed, count);
    if bgra.is_none() {
        tracing::error!("screenshot clipboard: compressed picture is damaged");
    }
    Some(Rc::new(Image {
        width,
        height,
        bgra: bgra?,
    }))
}

/// Stop owning the clipboard; picture formats are rendered first.
pub fn release_clipboard() {
    release();
}

fn release() {
    // Wait for a compression pass still reading the pixels (dropping the
    // entries joins their threads), so none posts to a destroyed window.
    let running = PACKING.with(|p| p.try_borrow_mut().map(|mut p| std::mem::take(&mut *p)));
    drop(running);
    let hwnd = HWND_NOW.with(Cell::get);
    if hwnd != 0 {
        // SAFETY: destroying our own owner window; if it still owns the
        // clipboard, Windows sends WM_RENDERALLFORMATS first.
        let _ = unsafe { DestroyWindow(HWND(hwnd as *mut _)) };
    }
    HWND_NOW.with(|h| h.set(0));
    // Files may still be referenced by a CF_HDROP already on the clipboard;
    // they are removed with the next screenshot or at the next start.
    let _ = OWNER.with(|o| o.try_borrow_mut().ok().and_then(|mut o| o.take()));
}

fn render_picture(format: u32) -> Result<()> {
    let bytes = OWNER
        .with(|o| {
            let o = o.try_borrow().ok()?;
            let o = o.as_ref()?;
            let image = pixels_of(o)?;
            if format == CF_DIB {
                Some(dib(&image))
            } else {
                (o.data.encode)(&image, ImageFormat::Png)
            }
        })
        .ok_or_else(|| PlatformError::Os("no image to render".into()))?;
    put(format, &bytes)
}

fn window_class(hwnd: HWND) -> Option<String> {
    let mut buf = [0u16; 128];
    // SAFETY: the buffer outlives the call; the length is returned.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    (n > 0).then(|| String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]))
}

fn process_path(hwnd: HWND) -> Option<String> {
    use ::windows::Win32::Foundation::CloseHandle;
    use ::windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    let mut pid = 0u32;
    // SAFETY: plain query into a local.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == 0 {
        return None;
    }
    // SAFETY: the handle is closed below; the buffer outlives the call and
    // `len` holds its capacity in characters.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let r = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            ::windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(process);
        r.ok()?;
        Some(String::from_utf16_lossy(
            &buf[..(len as usize).min(buf.len())],
        ))
    }
}

/// Who is pasting: the program holding the clipboard open, and the class of
/// the focused top-level window.
fn requester() -> (Option<String>, Option<String>) {
    // SAFETY: plain queries; a missing window yields None.
    let open = unsafe { GetOpenClipboardWindow() }.ok();
    let fg = unsafe { GetForegroundWindow() };
    let exe = open.and_then(process_path);
    let class = (!fg.is_invalid()).then(|| window_class(fg)).flatten();
    (exe, class)
}

/// Whether the user is pasting right now: Ctrl is held (Ctrl+V) or there
/// was input a moment ago (a Paste menu item or button). Explorer also reads
/// the file list on its own, e.g. when a folder window opens; those reads
/// must not pop the format dialog.
fn paste_gesture() -> bool {
    use ::windows::Win32::System::SystemInformation::GetTickCount;
    use ::windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_CONTROL,
    };
    // SAFETY: plain state queries into a local struct sized for the call.
    unsafe {
        if GetAsyncKeyState(i32::from(VK_CONTROL.0)) < 0 {
            return true;
        }
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        GetLastInputInfo(&mut info).as_bool()
            && GetTickCount().wrapping_sub(info.dwTime) <= PASTE_INPUT_MS
    }
}

fn render_file() -> Result<()> {
    // A second request while the dialog is open (Explorer retrying): leave
    // it unrendered; the answer is given to the first one.
    if ASKING.with(Cell::get) {
        return Ok(());
    }
    let (exe, class) = requester();
    let folder = is_folder_paste(exe.as_deref(), class.as_deref());
    tracing::info!(
        requester = exe.as_deref().unwrap_or("?"),
        foreground = class.as_deref().unwrap_or("?"),
        folder,
        "screenshot file requested"
    );
    // Copy out what the dialog needs: no borrow is held while it runs (its
    // message loop may deliver other clipboard messages).
    let (policy, default, ask, rtl, primary) = OWNER
        .with(|o| {
            let o = o.try_borrow().ok()?;
            let d = &o.as_ref()?.data;
            Some((
                d.folder_paste,
                d.default_format,
                d.ask.clone(),
                d.rtl,
                d.default_format,
            ))
        })
        .ok_or_else(|| PlatformError::Os("no image to render".into()))?;
    let format = if folder {
        match policy {
            FolderPaste::Always(f) => f,
            FolderPaste::Ask => {
                if !paste_gesture() {
                    // Left unrendered, so the real paste asks for it again.
                    tracing::debug!("file list read without a paste; not rendered");
                    return Ok(());
                }
                ASKING.with(|a| a.set(true));
                let asked = card::ask(&ask, primary, rtl);
                ASKING.with(|a| a.set(false));
                let Some((f, remember)) = asked else {
                    tracing::info!("screenshot paste cancelled");
                    return Ok(());
                };
                if remember {
                    OWNER.with(|o| {
                        if let Ok(mut o) = o.try_borrow_mut()
                            && let Some(o) = o.as_mut()
                        {
                            o.data.folder_paste = FolderPaste::Always(f);
                            (o.data.on_remember)(f);
                        }
                    });
                }
                f
            }
        }
    } else {
        default
    };
    let path = file_for(format)?;
    put(CF_HDROP, &drop_files(std::slice::from_ref(&path)))?;
    tracing::info!(path = %path.display(), "screenshot pasted as a file");
    Ok(())
}

/// The saved file when it has the right format, else a fresh one in the
/// paste folder.
fn file_for(format: ImageFormat) -> Result<PathBuf> {
    let found = OWNER.with(|o| {
        let o = o.try_borrow().ok()?;
        let d = &o.as_ref()?.data;
        Some((d.saved.clone(), d.file_stem.clone()))
    });
    let (saved, stem) = found.ok_or_else(|| PlatformError::Os("no image to render".into()))?;
    if let Some(p) = saved.filter(|p| format.matches(p) && p.is_file()) {
        return Ok(p);
    }
    let dir = paste_dir();
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{stem}.{}", format.extension()));
    let bytes = OWNER
        .with(|o| {
            let o = o.try_borrow().ok()?;
            let o = o.as_ref()?;
            let image = pixels_of(o)?;
            (o.data.encode)(&image, format)
        })
        .ok_or_else(|| PlatformError::Os("encoding failed".into()))?;
    std::fs::write(&path, bytes)?;
    OWNER.with(|o| {
        if let Ok(mut o) = o.try_borrow_mut()
            && let Some(o) = o.as_mut()
        {
            o.files.push(path.clone());
        }
    });
    Ok(path)
}

fn render(format: u32) {
    let r = match format {
        CF_HDROP => render_file(),
        f if f == CF_DIB || f == png_format() => render_picture(f),
        _ => Ok(()),
    };
    if let Err(e) = r {
        tracing::error!("screenshot clipboard render ({format}) failed: {e}");
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_RENDERFORMAT => {
            render(wparam.0 as u32);
            LRESULT(0)
        }
        WM_RENDERALLFORMATS => {
            // The owner is going away (module off, Samtix exiting): keep the
            // picture formats. Files are left out: nothing could clean them.
            if let Ok(_open) = open(hwnd) {
                // SAFETY: plain query while the clipboard is open.
                let still_ours = unsafe { GetClipboardOwner() }.is_ok_and(|o| o == hwnd);
                if still_ours {
                    render(png_format());
                    render(CF_DIB);
                }
            }
            LRESULT(0)
        }
        WM_DESTROYCLIPBOARD => {
            if !REPLACING.with(Cell::get) {
                // Another program took the clipboard: let go of the image once
                // this message has returned.
                // SAFETY: posting to our own window.
                let _ = unsafe { PostMessageW(Some(hwnd), WM_RELEASE, WPARAM(0), LPARAM(0)) };
            }
            LRESULT(0)
        }
        WM_PACKED => {
            collect_packed();
            LRESULT(0)
        }
        WM_RELEASE => {
            // Still ours if a new screenshot replaced the old one meanwhile.
            // SAFETY: plain query.
            let ours = unsafe { GetClipboardOwner() }.is_ok_and(|o| o == hwnd);
            if !ours {
                release();
                tracing::debug!("screenshot clipboard released");
            }
            LRESULT(0)
        }
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ---------------------------------------------------------------------------
// Lossless compression of the held picture
// ---------------------------------------------------------------------------
//
// The "Quite OK Image" scheme (qoiformat.org) on 4-byte pixels, without its
// header: every pixel is a repeat of the previous one (runs), a recently
// seen color (64-entry hash table), a small difference from the previous
// one, or a literal. Screenshots (flat backgrounds, repeated colors) shrink
// several times over; a 4K capture takes a few tens of ms.

const OP_INDEX: u8 = 0x00;
const OP_DIFF: u8 = 0x40;
const OP_LUMA: u8 = 0x80;
const OP_RUN: u8 = 0xc0;
const OP_RGB: u8 = 0xfe;
const OP_RGBA: u8 = 0xff;
const MASK_2: u8 = 0xc0;
const MAX_RUN: u8 = 62;

fn slot(p: [u8; 4]) -> usize {
    (usize::from(p[0]) * 3 + usize::from(p[1]) * 5 + usize::from(p[2]) * 7 + usize::from(p[3]) * 11)
        % 64
}

/// Compress 4-byte pixels; `None` when it would not be smaller.
fn pack(bytes: &[u8]) -> Option<Vec<u8>> {
    let (pixels, rest) = bytes.as_chunks::<4>();
    if !rest.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 8);
    let mut index = [[0u8; 4]; 64];
    let mut prev = [0u8, 0, 0, 255];
    let mut run = 0u8;
    for &p in pixels {
        if p == prev {
            run += 1;
            if run == MAX_RUN {
                out.push(OP_RUN | (run - 1));
                run = 0;
            }
            continue;
        }
        if run > 0 {
            out.push(OP_RUN | (run - 1));
            run = 0;
        }
        let h = slot(p);
        if index[h] == p {
            out.push(OP_INDEX | h as u8);
        } else {
            index[h] = p;
            if p[3] == prev[3] {
                let d = |i: usize| p[i].wrapping_sub(prev[i]) as i8;
                let (dr, dg, db) = (d(0), d(1), d(2));
                let (dr_dg, db_dg) = (dr.wrapping_sub(dg), db.wrapping_sub(dg));
                let small = |v: i8| (-2..=1).contains(&v);
                if small(dr) && small(dg) && small(db) {
                    out.push(
                        OP_DIFF | ((dr + 2) as u8) << 4 | ((dg + 2) as u8) << 2 | (db + 2) as u8,
                    );
                } else if (-32..=31).contains(&dg)
                    && (-8..=7).contains(&dr_dg)
                    && (-8..=7).contains(&db_dg)
                {
                    out.push(OP_LUMA | (dg + 32) as u8);
                    out.push(((dr_dg + 8) as u8) << 4 | (db_dg + 8) as u8);
                } else {
                    out.push(OP_RGB);
                    out.extend_from_slice(&p[..3]);
                }
            } else {
                out.push(OP_RGBA);
                out.extend_from_slice(&p);
            }
        }
        prev = p;
        if out.len() >= bytes.len() {
            return None;
        }
    }
    if run > 0 {
        out.push(OP_RUN | (run - 1));
    }
    out.shrink_to_fit();
    (out.len() < bytes.len()).then_some(out)
}

/// Expand [`pack`] output back to exactly `count` pixels; `None` if the data
/// does not decode to that.
fn unpack(data: &[u8], count: usize) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(count.checked_mul(4)?);
    let mut index = [[0u8; 4]; 64];
    let mut px = [0u8, 0, 0, 255];
    let mut bytes = data.iter().copied();
    let mut done = 0;
    while done < count {
        let b = bytes.next()?;
        let mut repeat = 1;
        match b {
            OP_RGB => {
                px[0] = bytes.next()?;
                px[1] = bytes.next()?;
                px[2] = bytes.next()?;
            }
            OP_RGBA => {
                px = [bytes.next()?, bytes.next()?, bytes.next()?, bytes.next()?];
            }
            _ => match b & MASK_2 {
                OP_INDEX => px = index[usize::from(b)],
                OP_DIFF => {
                    px[0] = px[0].wrapping_add((b >> 4) & 3).wrapping_sub(2);
                    px[1] = px[1].wrapping_add((b >> 2) & 3).wrapping_sub(2);
                    px[2] = px[2].wrapping_add(b & 3).wrapping_sub(2);
                }
                OP_LUMA => {
                    let b2 = bytes.next()?;
                    let dg = (b & 0x3f).wrapping_sub(32);
                    px[0] = px[0].wrapping_add(dg.wrapping_add(b2 >> 4).wrapping_sub(8));
                    px[1] = px[1].wrapping_add(dg);
                    px[2] = px[2].wrapping_add(dg.wrapping_add(b2 & 0x0f).wrapping_sub(8));
                }
                _ => repeat = usize::from(b & 0x3f) + 1,
            },
        }
        index[slot(px)] = px;
        if done + repeat > count {
            return None;
        }
        for _ in 0..repeat {
            out.extend_from_slice(&px);
        }
        done += repeat;
    }
    // Trailing bytes mean the data is not what was packed for this size.
    bytes.next().is_none().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcg(seed: &mut u64) -> u8 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (*seed >> 33) as u8
    }

    #[test]
    fn screenshot_like_pictures_shrink_and_come_back() {
        // Flat areas, text-like edges, gradients and an alpha change.
        let (w, h) = (300usize, 200usize);
        let mut bgra = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let p = match (x / 50, y / 40) {
                    (0, _) => [240, 240, 240, 255],
                    (1, r) => [(x * 2) as u8, (y + r) as u8, 30, 255],
                    (2, _) if (x + y) % 7 == 0 => [0, 0, 0, 255],
                    (3, _) => [(x % 3) as u8 * 40, 200, (y % 5) as u8 * 50, 255],
                    (4, 2) => [10, 20, 30, 128],
                    _ => [37, 99, 235, 255],
                };
                bgra.extend_from_slice(&p);
            }
        }
        let packed = pack(&bgra).expect("shrinks");
        assert!(
            packed.len() * 4 < bgra.len(),
            "{} of {}",
            packed.len(),
            bgra.len()
        );
        assert_eq!(unpack(&packed, w * h).as_deref(), Some(&bgra[..]));
    }

    #[test]
    fn every_kind_of_step_round_trips() {
        let mut seed = 7;
        let mut bgra = Vec::new();
        let mut p = [0u8, 0, 0, 255];
        for i in 0..20_000 {
            let r = lcg(&mut seed);
            match i % 9 {
                // Small, medium and wrapping differences.
                0 => p[0] = p[0].wrapping_add(r % 4).wrapping_sub(2),
                1 => {
                    let d = (r % 60) as i8 - 30;
                    for c in &mut p[..3] {
                        *c = c.wrapping_add_signed(d);
                    }
                    p[0] = p[0].wrapping_add(r % 8);
                }
                2 => p = [r, r.wrapping_mul(3), 255 - r, p[3]],
                3 => p[3] = r,
                // Long and exactly-62 runs.
                4 => {
                    for _ in 0..usize::from(r % 130) {
                        bgra.extend_from_slice(&p);
                    }
                }
                5 => {
                    for _ in 0..62 {
                        bgra.extend_from_slice(&p);
                    }
                }
                _ => {}
            }
            bgra.extend_from_slice(&p);
        }
        let packed = pack(&bgra).expect("shrinks");
        assert_eq!(unpack(&packed, bgra.len() / 4).as_deref(), Some(&bgra[..]));
        // Starts with the initial "previous" pixel, then a single pixel.
        let flat = [0u8, 0, 0, 255].repeat(500);
        let packed = pack(&flat).expect("shrinks");
        assert_eq!(unpack(&packed, 500).as_deref(), Some(&flat[..]));
        assert!(pack(&[1, 2, 3, 4]).is_none(), "one literal is not smaller");
    }

    #[test]
    fn noise_is_left_alone_and_bad_data_is_refused() {
        let mut seed = 1;
        let noise: Vec<u8> = (0..40_000).map(|_| lcg(&mut seed)).collect();
        assert!(pack(&noise).is_none());
        assert!(pack(&[1, 2, 3]).is_none(), "not whole pixels");
        let flat = [9u8, 9, 9, 255].repeat(1000);
        let packed = pack(&flat).expect("shrinks");
        assert_eq!(unpack(&packed, 1000).as_deref(), Some(&flat[..]));
        assert!(unpack(&packed, 999).is_none(), "more pixels than asked");
        assert!(unpack(&packed, 1001).is_none(), "fewer pixels than asked");
        assert!(unpack(&[OP_RGB, 1], 1).is_none(), "cut short");
    }

    /// The owner drops the raw pixels once the background pass is done and
    /// renders the same picture from the compressed copy.
    #[test]
    fn owner_swaps_to_the_compressed_copy() {
        let (w, h) = (640u32, 480u32);
        let mut bgra = Vec::new();
        for y in 0..h {
            for x in 0..w {
                bgra.extend_from_slice(&[(x / 8) as u8, (y / 8) as u8, 120, 255]);
            }
        }
        let original = Image {
            width: w,
            height: h,
            bgra: bgra.clone(),
        };
        let image = Rc::new(original);
        let want = dib(&image);
        OWNER.with(|o| {
            *o.borrow_mut() = Some(Owner {
                data: ClipboardImage {
                    image: Rc::clone(&image),
                    encode: Box::new(|_, _| None),
                    file_stem: "t".into(),
                    default_format: ImageFormat::Png,
                    offer_file: false,
                    folder_paste: FolderPaste::Ask,
                    saved: None,
                    ask: crate::screenshot::AskText::default(),
                    rtl: false,
                    on_remember: Box::new(|_| {}),
                },
                packed: None,
                files: Vec::new(),
            });
        });
        // Before the pass is collected the raw pixels serve requests.
        start_packing(HWND(std::ptr::null_mut()), Rc::clone(&image));
        OWNER.with(|o| {
            let o = o.borrow();
            let o = o.as_ref().expect("owner");
            assert_eq!(dib(&pixels_of(o).expect("pixels")), want);
        });
        while PACKING.with(|p| {
            p.borrow()
                .iter()
                .any(|j| j.thread.as_ref().is_some_and(|t| !t.is_finished()))
        }) {
            std::thread::yield_now();
        }
        collect_packed();
        drop(image);
        OWNER.with(|o| {
            let o = o.borrow();
            let o = o.as_ref().expect("owner");
            assert!(o.packed.is_some(), "compressed");
            assert!(o.data.image.bgra.is_empty(), "raw pixels dropped");
            let back = pixels_of(o).expect("pixels");
            assert_eq!(back.bgra, bgra);
            assert_eq!(dib(&back), want);
        });
        OWNER.with(|o| o.borrow_mut().take());
        assert!(PACKING.with(|p| p.borrow().is_empty()));
    }
}
