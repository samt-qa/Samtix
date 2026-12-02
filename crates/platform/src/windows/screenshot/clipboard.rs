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

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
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
    ClipboardImage, FolderPaste, ImageFormat, dib, drop_files, is_folder_paste, paste_dir,
};
use crate::{PlatformError, Result};

const CLASS_NAME: PCWSTR = w!("SamtixScreenshotClipboard");
const WM_RELEASE: u32 = WM_APP + 50;
const CF_DIB: u32 = 8;
const CF_HDROP: u32 = 15;
const DROPEFFECT_COPY: u32 = 1;
const OPEN_ATTEMPTS: u32 = 10;
const RETRY_DELAY: Duration = Duration::from_millis(15);

struct Owner {
    data: ClipboardImage,
    /// Files written for pastes of this image.
    files: Vec<PathBuf>,
}

thread_local! {
    static OWNER: RefCell<Option<Owner>> = const { RefCell::new(None) };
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
    let old = OWNER.with(|o| {
        o.try_borrow_mut().ok().and_then(|mut o| {
            o.replace(Owner {
                data,
                files: Vec::new(),
            })
        })
    });
    if let Some(old) = old {
        remove_files(&old.files);
    }
    if result.is_err() {
        release();
    }
    result
}

/// Stop owning the clipboard; picture formats are rendered first.
pub fn release_clipboard() {
    release();
}

fn release() {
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
            if format == CF_DIB {
                Some(dib(&o.data.image))
            } else {
                (o.data.encode)(&o.data.image, ImageFormat::Png)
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
            let d = &o.as_ref()?.data;
            (d.encode)(&d.image, format)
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
