//! Screenshot module, Windows side: capture, region overlay, image clipboard
//! with paste-as-file, the format dialog, the toast and the shutter sound.
//!
//! Ideas follow PowerToys where it has them (the Color Picker's on-demand
//! overlay in `src/modules/colorPicker/`, `WDA_EXCLUDEFROMCAPTURE`-free
//! frozen-screen selection like `src/modules/CropAndLock/`), the rest is
//! plain documented Win32: delayed clipboard rendering (`WM_RENDERFORMAT`,
//! `WM_RENDERALLFORMATS`), `CF_HDROP` with `Preferred DropEffect`, and
//! `DWMWA_EXTENDED_FRAME_BOUNDS` for the active window.

mod capture;
mod card;
mod clipboard;
pub(crate) mod gdi;
mod region;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use ::windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use ::windows::Win32::System::Com::CoTaskMemFree;
use ::windows::Win32::System::SystemInformation::GetLocalTime;
use ::windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Pictures, FOLDERID_Screenshots, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};
use ::windows::core::{GUID, HSTRING, PCWSTR, w};

pub use capture::{capture_active_window, capture_screen};
pub use card::{close_toast, show_toast};
pub use clipboard::{release_clipboard, set_clipboard};
pub use region::{cancel_region, region_active, start_region};

use crate::screenshot::{KnownFolder, LocalTime, shutter_wav};
use crate::{PlatformError, Result};

pub fn known_folder(folder: KnownFolder) -> Option<PathBuf> {
    let id: &GUID = match folder {
        KnownFolder::Desktop => &FOLDERID_Desktop,
        KnownFolder::Pictures => &FOLDERID_Pictures,
        KnownFolder::Screenshots => &FOLDERID_Screenshots,
    };
    // SAFETY: valid known-folder id; the returned buffer is freed with
    // CoTaskMemFree as the API requires, after copying it into a String.
    let path = unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0 as *const _));
        s.ok()?
    };
    Some(PathBuf::from(path))
}

pub fn local_time() -> Option<LocalTime> {
    // SAFETY: plain query.
    let t = unsafe { GetLocalTime() };
    Some(LocalTime {
        year: t.wYear,
        month: t.wMonth as u8,
        day: t.wDay as u8,
        hour: t.wHour as u8,
        minute: t.wMinute as u8,
        second: t.wSecond as u8,
    })
}

pub fn reveal(path: &Path) -> Result<()> {
    let params = HSTRING::from(format!("/select,\"{}\"", path.display()));
    // SAFETY: all strings are valid NUL-terminated wide strings that outlive
    // the call. ShellExecuteW returns a value > 32 on success.
    let r = unsafe {
        ::windows::Win32::UI::Shell::ShellExecuteW(
            None,
            w!("open"),
            w!("explorer.exe"),
            &params,
            PCWSTR::null(),
            ::windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        )
    };
    if r.0 as usize > 32 {
        Ok(())
    } else {
        Err(PlatformError::Os(format!(
            "ShellExecuteW failed ({})",
            r.0 as usize
        )))
    }
}

pub fn play_shutter() {
    // SND_MEMORY with SND_ASYNC needs the bytes to outlive playback: they
    // live in a static, generated on first use (about 2 KB).
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = WAV.get_or_init(shutter_wav);
    // SAFETY: with SND_MEMORY the "name" is a pointer to a complete WAV image
    // that stays valid for the life of the process.
    let ok = unsafe {
        PlaySoundW(
            PCWSTR(wav.as_ptr().cast()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        )
    };
    if !ok.as_bool() {
        tracing::debug!("shutter sound failed");
    }
}

#[cfg(test)]
mod tests {
    //! Live tests on the interactive desktop. They only ever capture a test
    //! window created here (solid known colors), never other content, and
    //! remove every file they create. Run with:
    //! `cargo test -p samtix-platform -- --ignored screenshot_ --test-threads=1`
    use std::time::{Duration, Instant};

    use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
    use ::windows::Win32::Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, HGDIOBJ, PAINTSTRUCT,
        UpdateWindow,
    };
    use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use ::windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE,
        PeekMessageW, PostMessageW, RegisterClassW, SW_SHOW, SetForegroundWindow, ShowWindow,
        TranslateMessage, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WNDCLASSW,
        WS_EX_TOPMOST, WS_POPUP,
    };
    use ::windows::core::w;

    use super::*;
    use crate::Rect;
    use crate::screenshot::{Image, RegionOptions};

    /// Burgundy left half, gold right half.
    const LEFT: u32 = 0x8A1538;
    const RIGHT: u32 = 0xD4B465;

    extern "system" fn test_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if msg == WM_PAINT {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: painting our own test window during WM_PAINT.
            unsafe {
                let dc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = ::windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut rc);
                let half = rc.right / 2;
                for (r, c) in [
                    (RECT { right: half, ..rc }, LEFT),
                    (RECT { left: half, ..rc }, RIGHT),
                ] {
                    let b = CreateSolidBrush(gdi::colorref(c));
                    FillRect(dc, &r, b);
                    let _ = DeleteObject(HGDIOBJ(b.0));
                }
                let _ = EndPaint(hwnd, &ps);
            }
            return LRESULT(0);
        }
        // SAFETY: default handling.
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    fn pump(for_: Duration) {
        let end = Instant::now() + for_;
        while Instant::now() < end {
            let mut msg = MSG::default();
            // SAFETY: standard non-blocking pump on this thread.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// A 400×300 topmost test window at (200, 200) physical pixels.
    fn test_window() -> (HWND, Rect) {
        let _px = capture::PhysicalPixels::new();
        let r = Rect {
            x: 200,
            y: 200,
            width: 400,
            height: 300,
        };
        // SAFETY: test window with a 'static class name and a valid proc.
        let hwnd = unsafe {
            let hinstance = GetModuleHandleW(None).expect("module");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(test_proc),
                hInstance: hinstance.into(),
                lpszClassName: w!("SamtixScreenshotTestWindow"),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST,
                w!("SamtixScreenshotTestWindow"),
                w!("Samtix screenshot test"),
                WS_POPUP,
                r.x,
                r.y,
                r.width,
                r.height,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .expect("window");
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = UpdateWindow(hwnd);
            hwnd
        };
        pump(Duration::from_millis(400));
        // Only ever capture our own pixels: stop if anything covers the test
        // window (another topmost window, a locked session...).
        let _px = capture::PhysicalPixels::new();
        for (x, y) in [(r.x + 5, r.y + 5), (r.x + r.width - 6, r.y + r.height - 6)] {
            // SAFETY: plain hit-test query.
            let at = unsafe {
                ::windows::Win32::UI::WindowsAndMessaging::WindowFromPoint(
                    ::windows::Win32::Foundation::POINT { x, y },
                )
            };
            if at != hwnd {
                close(hwnd);
                panic!("the test window is covered (locked session?); nothing was captured");
            }
        }
        (hwnd, r)
    }

    fn close(hwnd: HWND) {
        // SAFETY: our own test window.
        let _ = unsafe { DestroyWindow(hwnd) };
    }

    fn assert_halves(img: &Image) {
        let (w, h) = (img.width, img.height);
        assert_eq!(img.pixel(w / 4, h / 2), Some(LEFT), "left half");
        assert_eq!(img.pixel(w * 3 / 4, h / 2), Some(RIGHT), "right half");
    }

    #[test]
    #[ignore = "needs an interactive desktop"]
    fn screenshot_active_window_live() {
        let (hwnd, r) = test_window();
        // Same path as the active-window hotkey, aimed at the test window:
        // the test process may not take the foreground from the user.
        let img = capture::capture_window(hwnd);
        close(hwnd);
        let img = img.expect("capture");
        assert_eq!((img.width, img.height), (r.width as u32, r.height as u32));
        assert_halves(&img);
    }

    #[test]
    #[ignore = "needs an interactive desktop"]
    fn screenshot_region_live() {
        let (hwnd, r) = test_window();
        let result = std::rc::Rc::new(std::cell::RefCell::new(None::<Option<Image>>));
        let out = std::rc::Rc::clone(&result);
        let started = Instant::now();
        // The session is limited to the test window, so nothing else of the
        // desktop is ever copied.
        region::start_region_in(
            RegionOptions {
                magnifier: true,
                rtl: true,
                hint: "اسحب لتحديد منطقة".into(),
                on_finish: Box::new(move |img| *out.borrow_mut() = Some(img)),
            },
            Some(r),
        )
        .expect("start");
        println!("overlay up after {:?}", started.elapsed());
        assert!(region_active());
        pump(Duration::from_millis(300));
        let overlay = region::tests_target();
        let lp = |x: i32, y: i32| LPARAM(((y as isize) << 16) | (x as isize & 0xFFFF));
        // Posted mouse coordinates are rescaled between DPI contexts: send
        // them as physical pixels, like the per-monitor-aware runner does.
        let _px = capture::PhysicalPixels::new();
        // SAFETY: posting synthetic mouse messages to our own overlay.
        unsafe {
            let _ = PostMessageW(Some(overlay), WM_LBUTTONDOWN, WPARAM(1), lp(150, 100));
            let _ = PostMessageW(Some(overlay), WM_MOUSEMOVE, WPARAM(1), lp(220, 150));
            let _ = PostMessageW(Some(overlay), WM_MOUSEMOVE, WPARAM(1), lp(249, 199));
            let _ = PostMessageW(Some(overlay), WM_LBUTTONUP, WPARAM(0), lp(249, 199));
        }
        pump(Duration::from_millis(300));
        close(hwnd);
        assert!(!region_active());
        let img = result.borrow_mut().take().flatten().expect("selection");
        assert_eq!((img.width, img.height), (100, 100));
        assert_halves(&img);
    }

    #[test]
    #[ignore = "needs an interactive desktop"]
    fn screenshot_region_escape_live() {
        let (hwnd, r) = test_window();
        let result = std::rc::Rc::new(std::cell::RefCell::new(None::<Option<Image>>));
        let out = std::rc::Rc::clone(&result);
        region::start_region_in(
            RegionOptions {
                magnifier: false,
                rtl: false,
                hint: "Drag to select".into(),
                on_finish: Box::new(move |img| *out.borrow_mut() = Some(img)),
            },
            Some(r),
        )
        .expect("start");
        pump(Duration::from_millis(200));
        cancel_region();
        pump(Duration::from_millis(200));
        close(hwnd);
        assert_eq!(*result.borrow(), Some(None), "cancelled, no image");
        assert!(!region_active());
    }

    // ---- Clipboard -------------------------------------------------------
    //
    // These replace the clipboard content (it is emptied at the end).

    use std::path::PathBuf;
    use std::rc::Rc;

    use ::windows::Win32::Foundation::HGLOBAL;
    use ::windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
        OpenClipboard, RegisterClipboardFormatW,
    };
    use ::windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    use crate::screenshot::{AskText, ClipboardImage, FolderPaste, ImageFormat, dib, paste_dir};

    const CF_DIB: u32 = 8;
    const CF_HDROP: u32 = 15;

    /// 6×4, burgundy then gold columns.
    fn small_image() -> Image {
        let mut bgra = Vec::new();
        for _ in 0..4 {
            for x in 0..6 {
                let c: u32 = if x < 3 { LEFT } else { RIGHT };
                bgra.extend_from_slice(&[c as u8, (c >> 8) as u8, (c >> 16) as u8, 255]);
            }
        }
        Image {
            width: 6,
            height: 4,
            bgra,
        }
    }

    /// Stand-in encoder output: known bytes per format, so files can be checked.
    fn fake_bytes(f: ImageFormat) -> Vec<u8> {
        match f {
            ImageFormat::Png => b"samtix test png".to_vec(),
            ImageFormat::Jpeg => b"samtix test jpeg".to_vec(),
        }
    }

    fn offer(stem: &str, remembered: Rc<std::cell::Cell<Option<ImageFormat>>>) -> ClipboardImage {
        ClipboardImage {
            image: Rc::new(small_image()),
            encode: Box::new(|_, f| Some(fake_bytes(f))),
            file_stem: stem.into(),
            default_format: ImageFormat::Png,
            offer_file: true,
            folder_paste: FolderPaste::Ask,
            saved: None,
            ask: AskText {
                title: "Paste screenshot as".into(),
                body: "Choose the file format.".into(),
                png: "PNG".into(),
                jpeg: "JPEG".into(),
                remember: "Remember my choice".into(),
            },
            rtl: false,
            on_remember: Box::new(move |f| remembered.set(Some(f))),
        }
    }

    /// Bytes of a clipboard format; the clipboard must be open.
    fn clip_bytes(format: u32) -> Option<Vec<u8>> {
        // SAFETY: called with the clipboard open by this thread; the global
        // is only read while locked, within its reported size.
        unsafe {
            let h = GetClipboardData(format).ok()?;
            let g = HGLOBAL(h.0);
            let size = GlobalSize(g);
            let p = GlobalLock(g) as *const u8;
            if p.is_null() {
                return None;
            }
            let v = std::slice::from_raw_parts(p, size).to_vec();
            let _ = GlobalUnlock(g);
            Some(v)
        }
    }

    /// First path of a `DROPFILES` block (wide strings).
    fn first_drop_path(bytes: &[u8]) -> PathBuf {
        let offset = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        let wide: Vec<u16> = bytes[offset..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&c| c != 0)
            .collect();
        PathBuf::from(String::from_utf16_lossy(&wide))
    }

    fn empty_clipboard() {
        // SAFETY: open, empty and close on this thread.
        unsafe {
            if OpenClipboard(None).is_ok() {
                let _ = EmptyClipboard();
                let _ = CloseClipboard();
            }
        }
    }

    #[test]
    #[ignore = "uses the real clipboard"]
    fn screenshot_clipboard_render_live() {
        let stem = format!("samtix-clipboard-test-{}", std::process::id());
        let remembered = Rc::new(std::cell::Cell::new(None));
        set_clipboard(offer(&stem, Rc::clone(&remembered))).expect("set");
        // SAFETY: registering a well-known format name.
        let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
        // SAFETY: open/close pair on this thread; the delayed formats are
        // rendered by our owner window, on this same thread.
        let (dib_bytes, png_bytes, drop) = unsafe {
            OpenClipboard(None).expect("open");
            let r = (clip_bytes(CF_DIB), clip_bytes(png), clip_bytes(CF_HDROP));
            let _ = CloseClipboard();
            r
        };
        let want = dib(&small_image());
        assert_eq!(&dib_bytes.expect("CF_DIB")[..want.len()], &want[..]);
        assert_eq!(&png_bytes.expect("PNG")[..15], b"samtix test png");
        // Not Explorer: no dialog, the default format.
        let file = first_drop_path(&drop.expect("CF_HDROP"));
        assert_eq!(file, paste_dir().join(format!("{stem}.png")));
        assert_eq!(
            std::fs::read(&file).expect("file"),
            fake_bytes(ImageFormat::Png)
        );
        assert_eq!(remembered.get(), None);
        // Releasing keeps the picture on the clipboard.
        release_clipboard();
        // SAFETY: plain query.
        let still = unsafe { IsClipboardFormatAvailable(CF_DIB) }.is_ok();
        empty_clipboard();
        let _ = std::fs::remove_file(&file);
        assert!(still, "CF_DIB rendered on release");
    }

    fn class_of(h: HWND) -> String {
        let mut c = [0u16; 64];
        // SAFETY: local buffer, length returned.
        let n = unsafe { ::windows::Win32::UI::WindowsAndMessaging::GetClassNameW(h, &mut c) };
        String::from_utf16_lossy(&c[..(n as usize).min(c.len())])
    }

    /// A top-level window of `class` whose title contains `title`.
    fn find_top(class: &str, title: &str) -> Option<HWND> {
        use ::windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowTextW};
        let mut after: Option<HWND> = None;
        loop {
            // SAFETY: plain window enumeration.
            let h = unsafe { FindWindowExW(None, after, None, None) }.ok()?;
            let mut t = [0u16; 512];
            // SAFETY: local buffer, length returned.
            let m = unsafe { GetWindowTextW(h, &mut t) } as usize;
            if class_of(h) == class
                && String::from_utf16_lossy(&t[..m.min(t.len())]).contains(title)
            {
                return Some(h);
            }
            after = Some(h);
        }
    }

    /// Depth-first search for a descendant window of `class`.
    fn find_child(parent: HWND, class: &str) -> Option<HWND> {
        use ::windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
        let mut after: Option<HWND> = None;
        loop {
            // SAFETY: plain window enumeration.
            let h = unsafe { FindWindowExW(Some(parent), after, None, None) }.ok()?;
            if class_of(h) == class {
                return Some(h);
            }
            if let Some(found) = find_child(h, class) {
                return Some(found);
            }
            after = Some(h);
        }
    }

    /// Paste into an Explorer window showing a new, empty temp folder (never
    /// the real desktop) with a real Ctrl+V: the format dialog appears,
    /// "JPEG" is chosen, and Explorer creates the image file in that folder.
    /// Explorer's own reads when the folder opens must create nothing.
    #[test]
    #[ignore = "needs an interactive desktop; opens File Explorer"]
    fn screenshot_paste_into_folder_live() {
        use ::windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use ::windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
            SendInput, VIRTUAL_KEY, VK_CONTROL,
        };
        use ::windows::Win32::UI::WindowsAndMessaging::{
            FindWindowW, GetForegroundWindow, GetWindowThreadProcessId, WM_CHAR, WM_CLOSE,
        };
        let key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };

        let name = format!("samtix-paste-test-{}", std::process::id());
        let dir = std::env::temp_dir().join(&name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp folder");
        let cleanup = |explorer: Option<HWND>| {
            if let Some(h) = explorer {
                // SAFETY: closing the Explorer window this test opened.
                let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            release_clipboard();
            empty_clipboard();
            let _ = std::fs::remove_dir_all(&dir);
            for ext in ["png", "jpg"] {
                let _ = std::fs::remove_file(paste_dir().join(format!("{name}.{ext}")));
            }
        };

        let remembered = Rc::new(std::cell::Cell::new(None));
        set_clipboard(offer(&name, Rc::clone(&remembered))).expect("set");
        std::process::Command::new("explorer.exe")
            .arg(&dir)
            // Hands the folder to the running shell and exits.
            .status()
            .expect("explorer");
        let started = Instant::now();
        let explorer = loop {
            if let Some(h) = find_top("CabinetWClass", &name) {
                break h;
            }
            if started.elapsed() > Duration::from_secs(15) {
                cleanup(None);
                panic!("no Explorer window for the test folder");
            }
            pump(Duration::from_millis(100));
        };
        pump(Duration::from_millis(800));
        // The folder check looks at the foreground window, so the test
        // folder must be in front; nothing is pasted otherwise.
        // SAFETY: focus calls on the window this test opened; the input
        // attachment is undone right away.
        unsafe {
            if GetForegroundWindow() != explorer {
                let fg_thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
                let me = GetCurrentThreadId();
                let _ = AttachThreadInput(me, fg_thread, true);
                let _ = SetForegroundWindow(explorer);
                let _ = AttachThreadInput(me, fg_thread, false);
            }
        }
        pump(Duration::from_millis(300));
        // SAFETY: plain query.
        if unsafe { GetForegroundWindow() } != explorer {
            cleanup(Some(explorer));
            panic!("could not bring the test folder to the front; nothing was pasted");
        }
        if find_child(explorer, "SHELLDLL_DefView").is_none() {
            cleanup(Some(explorer));
            panic!("no folder view");
        }
        // Opening the folder may already have made Explorer read the file
        // list; that must not have created anything.
        let early: Vec<_> = std::fs::read_dir(&dir)
            .map(|d| d.flatten().map(|e| e.file_name()).collect())
            .unwrap_or_default();

        // Answer the dialog with "J" (JPEG) once it shows up.
        let answer = std::thread::spawn(|| {
            let end = Instant::now() + Duration::from_secs(15);
            while Instant::now() < end {
                // SAFETY: finding and posting to Samtix's own dialog class.
                unsafe {
                    if let Ok(h) = FindWindowW(w!("SamtixScreenshotAsk"), None) {
                        let _ = PostMessageW(Some(h), WM_CHAR, WPARAM('j' as usize), LPARAM(0));
                        return true;
                    }
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            false
        });
        // A real Ctrl+V into the test folder, which is in front.
        let v = VIRTUAL_KEY(u16::from(b'V'));
        let none = KEYBD_EVENT_FLAGS(0);
        let inputs = [
            key(VK_CONTROL, none),
            key(v, none),
            key(v, KEYEVENTF_KEYUP),
            key(VK_CONTROL, KEYEVENTF_KEYUP),
        ];
        // SAFETY: a fully initialized INPUT array of the stated element size.
        let _ = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };

        let want = dir.join(format!("{name}.jpg"));
        let end = Instant::now() + Duration::from_secs(20);
        while Instant::now() < end && !want.is_file() {
            pump(Duration::from_millis(100));
        }
        pump(Duration::from_millis(500));
        let asked = answer.join().unwrap_or(false);
        let bytes = std::fs::read(&want).ok();
        let entries: Vec<_> = std::fs::read_dir(&dir)
            .map(|d| d.flatten().map(|e| e.file_name()).collect())
            .unwrap_or_default();
        cleanup(Some(explorer));
        assert!(early.is_empty(), "nothing before the paste: {early:?}");
        assert!(
            asked,
            "the format dialog appeared; folder holds {entries:?}"
        );
        assert_eq!(
            bytes,
            Some(fake_bytes(ImageFormat::Jpeg)),
            "JPEG file pasted"
        );
        assert_eq!(entries.len(), 1, "only the pasted file: {entries:?}");
        assert_eq!(remembered.get(), None, "remember was not ticked");
    }
}
