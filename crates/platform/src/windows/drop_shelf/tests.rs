//! Live tests of the shelf window, drag and drop and the shake watcher.
//!
//! They move the real mouse (synthesized input) between windows these tests
//! create themselves, using temp files only. Run on an unlocked desktop:
//! `cargo test -p samtix-platform drop_shelf -- --ignored --test-threads=1 --nocapture`

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use ::windows::Win32::System::Com::{IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use ::windows::Win32::System::Ole::{
    CF_UNICODETEXT, DROPEFFECT_COPY, OleInitialize, OleUninitialize, RegisterDragDrop,
};
use ::windows::Win32::System::Threading::GetCurrentThreadId;
use ::windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput,
};
use ::windows::Win32::UI::Shell::SHCreateDataObject;
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GUITHREADINFO,
    GetClassNameW, GetGUIThreadInfo, GetMessageW, GetSystemMetrics, GetWindowRect, HWND_TOPMOST,
    IsWindowVisible, MSG, PostQuitMessage, PostThreadMessageW, RegisterClassW, SM_CXVIRTUALSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SWP_SHOWWINDOW, SetWindowPos,
    TranslateMessage, WM_DESTROY, WM_QUIT, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use ::windows::core::{PCWSTR, w};

use super::ole::{self, DropSink, DropTarget};
use crate::drop_shelf::{
    self as facade, Added, Layout, Sensitivity, ShelfEntry, ShelfEvent, ShelfOptions, ShelfTexts,
    ShelfView,
};
use crate::{Point, Rect};

fn physical() {
    // SAFETY: process-wide setting; fails harmlessly when already set.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

fn mouse(flags: MOUSE_EVENT_FLAGS, x: i32, y: i32) {
    // SAFETY: plain metrics queries and one synthesized mouse event.
    unsafe {
        let (vx, vy) = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
        );
        let (vw, vh) = (
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2),
        );
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: ((i64::from(x - vx) * 65535) / i64::from(vw - 1)) as i32,
                    dy: ((i64::from(y - vy) * 65535) / i64::from(vh - 1)) as i32,
                    mouseData: 0,
                    dwFlags: flags
                        | MOUSEEVENTF_ABSOLUTE
                        | MOUSEEVENTF_VIRTUALDESK
                        | MOUSEEVENTF_MOVE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        SendInput(&[input], size_of::<INPUT>() as i32);
    }
    std::thread::sleep(Duration::from_millis(15));
}

fn glide(from: Point, to: Point, steps: i32) {
    for i in 1..=steps {
        mouse(
            MOUSE_EVENT_FLAGS(0),
            from.x + (to.x - from.x) * i / steps,
            from.y + (to.y - from.y) * i / steps,
        );
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn wait_until(timeout: Duration, mut cond: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if cond() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    cond()
}

fn shelf_rect() -> Option<Rect> {
    // SAFETY: plain queries on a window we find by our own class name.
    unsafe {
        let h = FindWindowW(w!("SamtixDropShelf"), PCWSTR::null()).ok()?;
        if !IsWindowVisible(h).as_bool() {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(h, &mut r).ok()?;
        Some(Rect {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        })
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("samtix-shelf-live-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("temp dir");
    d
}

fn texts() -> ShelfTexts {
    ShelfTexts {
        title: "Drop Shelf".into(),
        empty: "Drop files here".into(),
        drop_here: "Drop to add".into(),
        text_name: "Text".into(),
        link_name: "Link".into(),
        image_name: "Image".into(),
        file_name: "File".into(),
        ..ShelfTexts::default()
    }
}

type Events = Arc<Mutex<Vec<ShelfEvent>>>;

fn open_shelf(store: PathBuf, entries: Vec<ShelfEntry>, at: Point) -> Events {
    let events: Events = Arc::default();
    let ev = events.clone();
    facade::open(
        ShelfOptions {
            rtl: false,
            texts: texts(),
            store_dir: store,
        },
        ShelfView {
            count_text: format!("{} items", entries.len()),
            entries,
        },
        Some(at),
        Arc::new(move |e| {
            if let Ok(mut v) = ev.lock() {
                v.push(e);
            }
        }),
    )
    .expect("open shelf");
    assert!(
        wait_until(Duration::from_secs(3), || shelf_rect().is_some()),
        "shelf shown"
    );
    events
}

fn close_shelf() {
    facade::close();
    assert!(
        wait_until(Duration::from_secs(3), || !facade::is_open()),
        "shelf closed"
    );
}

fn center(r: Rect) -> Point {
    Point {
        x: r.x + r.width / 2,
        y: r.y + r.height / 2,
    }
}

/// A plain top-most window owned by a thread of its own, optionally a drop
/// target that records what is dropped on it.
struct TestWindow {
    hwnd: isize,
    thread: u32,
    join: Option<std::thread::JoinHandle<()>>,
}

extern "system" fn test_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        // SAFETY: ends this thread's loop.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: forwarding with the original arguments.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

struct RecordSink(mpsc::Sender<Vec<Added>>, PathBuf);

impl DropSink for RecordSink {
    fn hover(&self, _on: bool) {}
    fn busy(&self) -> bool {
        false
    }
    fn store(&self) -> Option<(PathBuf, ShelfTexts)> {
        Some((self.1.clone(), texts()))
    }
    fn dropped(&self, added: Vec<Added>) {
        let _ = self.0.send(added);
    }
}

impl TestWindow {
    fn new(r: Rect, drops: Option<(mpsc::Sender<Vec<Added>>, PathBuf)>) -> Self {
        let (tx, rx) = mpsc::channel();
        let join = std::thread::spawn(move || {
            // SAFETY: test window setup on this thread: OLE for the optional
            // drop target, a registered class with a 'static name, a popup
            // destroyed on WM_QUIT below.
            unsafe {
                let _ = OleInitialize(None);
                let hinstance = GetModuleHandleW(None).expect("module");
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(test_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: w!("SamtixShelfTestWindow"),
                    ..Default::default()
                };
                RegisterClassW(&wc);
                let hwnd = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                    w!("SamtixShelfTestWindow"),
                    w!("Samtix shelf test"),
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
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    r.x,
                    r.y,
                    r.width,
                    r.height,
                    SWP_SHOWWINDOW,
                );
                let _target = drops.map(|(s, dir)| {
                    let t: ::windows::Win32::System::Ole::IDropTarget =
                        DropTarget::new(hwnd, Box::new(RecordSink(s, dir))).into();
                    RegisterDragDrop(hwnd, &t).expect("register");
                    t
                });
                let _ = tx.send((hwnd.0 as isize, GetCurrentThreadId()));
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    if msg.message == WM_QUIT {
                        break;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = ::windows::Win32::System::Ole::RevokeDragDrop(hwnd);
                let _ = DestroyWindow(hwnd);
                drop(_target);
                OleUninitialize();
            }
        });
        let (hwnd, thread) = rx.recv().expect("test window");
        Self {
            hwnd,
            thread,
            join: Some(join),
        }
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: asking our own test thread to end its loop.
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
        let _ = self.hwnd;
    }
}

/// A data object holding plain text.
fn text_object(text: &str) -> IDataObject {
    // SAFETY: an empty shell data object, then one HGLOBAL of UTF-16 text
    // handed over to it (fRelease = true).
    unsafe {
        let d: IDataObject = SHCreateDataObject(None, None, None).expect("data object");
        let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let h = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2).expect("alloc");
        let p = GlobalLock(h).cast::<u16>();
        std::ptr::copy_nonoverlapping(units.as_ptr(), p, units.len());
        let _ = GlobalUnlock(h);
        let f = ole_fmt(CF_UNICODETEXT.0);
        let m = STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: h },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        };
        d.SetData(&f, &m, true).expect("set text");
        d
    }
}

fn ole_fmt(cf: u16) -> ::windows::Win32::System::Com::FORMATETC {
    ::windows::Win32::System::Com::FORMATETC {
        cfFormat: cf,
        ptd: std::ptr::null_mut(),
        dwAspect: ::windows::Win32::System::Com::DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn class_of(h: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: a fixed buffer; a stale handle gives 0.
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Press the left button on a source window owned by a drag thread (as in a
/// real app, the thread that gets the press runs the drag), start an OLE
/// drag of `make()` there and move it onto `to`. Returns the drag thread's
/// capture window class seen mid-drag.
fn drag_onto(
    make: impl FnOnce() -> Option<IDataObject> + Send + 'static,
    from: Point,
    to: Point,
    during: impl FnOnce(),
) -> String {
    use ::windows::Win32::UI::WindowsAndMessaging::{PM_REMOVE, PeekMessageW};
    let (tx, rx) = mpsc::channel();
    let go = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let go2 = go.clone();
    let t = std::thread::spawn(move || {
        // SAFETY: OLE for this thread; a source popup owned by it; its
        // messages are pumped until the press arrived, then a modal drag of
        // our own data object (the shell supplies the drop source).
        unsafe {
            let _ = OleInitialize(None);
            let hinstance = GetModuleHandleW(None).expect("module");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(test_proc),
                hInstance: hinstance.into(),
                lpszClassName: w!("SamtixShelfTestSource"),
                ..Default::default()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                w!("SamtixShelfTestSource"),
                w!("Samtix shelf test source"),
                WS_POPUP,
                from.x - 50,
                from.y - 50,
                100,
                100,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .expect("source window");
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                from.x - 50,
                from.y - 50,
                100,
                100,
                SWP_SHOWWINDOW,
            );
            let _ = tx.send(GetCurrentThreadId());
            let mut msg = MSG::default();
            let end = Instant::now() + Duration::from_secs(5);
            while !go2.load(std::sync::atomic::Ordering::SeqCst) && Instant::now() < end {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            // Let the press reach this thread's input state.
            for _ in 0..10 {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            if let Some(d) = make() {
                let _ = ::windows::Win32::UI::Shell::SHDoDragDrop(
                    Some(hwnd),
                    &d,
                    None,
                    DROPEFFECT_COPY,
                );
            }
            let _ = DestroyWindow(hwnd);
            OleUninitialize();
        }
    });
    let tid = rx.recv().expect("drag thread");
    std::thread::sleep(Duration::from_millis(100));
    mouse(MOUSE_EVENT_FLAGS(0), from.x, from.y);
    mouse(MOUSEEVENTF_LEFTDOWN, from.x, from.y);
    go.store(true, std::sync::atomic::Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(200));
    glide(
        from,
        Point {
            x: from.x + 20,
            y: from.y + 5,
        },
        4,
    );
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: plain query on the drag thread.
    let capture =
        if unsafe { GetGUIThreadInfo(tid, &mut info) }.is_ok() && !info.hwndCapture.is_invalid() {
            class_of(info.hwndCapture)
        } else {
            String::new()
        };
    during();
    glide(
        Point {
            x: from.x + 20,
            y: from.y + 5,
        },
        to,
        12,
    );
    std::thread::sleep(Duration::from_millis(150));
    mouse(MOUSEEVENTF_LEFTUP, to.x, to.y);
    let _ = t.join();
    capture
}

#[test]
#[ignore = "live: opens the shelf window on the desktop"]
fn shelf_opens_updates_and_closes() {
    physical();
    let dir = temp_dir("open");
    let a = dir.join("a.txt");
    let b = dir.join("b.txt");
    std::fs::write(&a, "a").expect("a");
    std::fs::write(&b, "b").expect("b");
    let entries = vec![ShelfEntry { id: 1, path: a }, ShelfEntry { id: 2, path: b }];
    let _ev = open_shelf(dir.clone(), entries, Point { x: 300, y: 300 });
    let r = shelf_rect().expect("rect");
    let l2 = Layout::new(96, false, 2, 0);
    assert!(r.width >= l2.width && r.height >= l2.height / 2, "{r:?}");
    facade::update(ShelfView::default());
    assert!(wait_until(Duration::from_secs(2), || shelf_rect()
        .is_some_and(|n| n.height < r.height + 40)));
    // Opening again while open reuses the window.
    let _ev = open_shelf(dir.clone(), Vec::new(), Point { x: 320, y: 320 });
    close_shelf();
    assert!(shelf_rect().is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "live: drags with the real mouse between test windows"]
fn files_and_text_drop_onto_the_shelf() {
    physical();
    let dir = temp_dir("drop");
    let store = dir.join("store");
    let file = dir.join("parked file.txt");
    std::fs::write(&file, "keep me").expect("file");
    let events = open_shelf(store.clone(), Vec::new(), Point { x: 400, y: 300 });
    let shelf = shelf_rect().expect("shelf");
    let start = Point {
        x: shelf.x - 140,
        y: shelf.y + shelf.height / 2,
    };
    let target = center(shelf);

    // A file from "Explorer": kept as a reference, not copied.
    let f = file.clone();
    let capture = drag_onto(move || ole::data_object(&[f]), start, target, || {});
    eprintln!("capture window during an OLE drag: {capture:?}");
    assert!(
        wait_until(Duration::from_secs(3), || events
            .lock()
            .is_ok_and(|v| !v.is_empty())),
        "drop event"
    );
    let first = events.lock().expect("events").remove(0);
    assert_eq!(
        first,
        ShelfEvent::Added(vec![Added {
            path: file.clone(),
            stored: false
        }])
    );
    assert!(!store.exists(), "a reference writes nothing");

    // Text from a browser: written into the shelf folder.
    drag_onto(
        || Some(text_object("Hello shelf\nsecond line")),
        start,
        target,
        || {},
    );
    assert!(
        wait_until(Duration::from_secs(3), || events
            .lock()
            .is_ok_and(|v| !v.is_empty())),
        "text drop event"
    );
    let second = events.lock().expect("events").remove(0);
    let ShelfEvent::Added(added) = second else {
        panic!("unexpected {second:?}");
    };
    assert_eq!(added.len(), 1);
    assert!(added[0].stored);
    assert!(added[0].path.starts_with(&store));
    assert_eq!(
        added[0].path.file_name().and_then(|n| n.to_str()),
        Some("Hello shelf.txt")
    );
    close_shelf();
    assert_eq!(std::fs::read_to_string(&file).expect("original"), "keep me");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "live: drags with the real mouse between test windows"]
fn items_drag_out_as_copies_and_originals_stay() {
    physical();
    let dir = temp_dir("out");
    let a = dir.join("one.txt");
    let other = dir.join("sub");
    std::fs::create_dir_all(&other).expect("sub");
    let b = other.join("two.txt");
    std::fs::write(&a, "1").expect("a");
    std::fs::write(&b, "2").expect("b");
    let entries = vec![
        ShelfEntry {
            id: 7,
            path: a.clone(),
        },
        ShelfEntry {
            id: 8,
            path: b.clone(),
        },
    ];
    let events = open_shelf(dir.join("store"), entries, Point { x: 400, y: 300 });
    let shelf = shelf_rect().expect("shelf");
    // SAFETY: plain query.
    let dpi = unsafe { ::windows::Win32::UI::HiDpi::GetDpiForSystem() };
    let layout = Layout::new(dpi, false, 2, 0);
    let (tx, rx) = mpsc::channel();
    let target_rect = Rect {
        x: shelf.x + shelf.width + 60,
        y: shelf.y,
        width: 200,
        height: 200,
    };
    let target = TestWindow::new(target_rect, Some((tx, dir.join("target-store"))));

    // Drag all with the handle.
    let handle = Point {
        x: shelf.x + layout.handle.x + layout.handle.width / 2,
        y: shelf.y + layout.handle.y + layout.handle.height / 2,
    };
    mouse(MOUSE_EVENT_FLAGS(0), handle.x, handle.y);
    mouse(MOUSEEVENTF_LEFTDOWN, handle.x, handle.y);
    glide(handle, center(target_rect), 16);
    std::thread::sleep(Duration::from_millis(200));
    mouse(
        MOUSEEVENTF_LEFTUP,
        center(target_rect).x,
        center(target_rect).y,
    );
    let got = rx
        .recv_timeout(Duration::from_secs(5))
        .expect("drop on target");
    let paths: Vec<PathBuf> = got.into_iter().map(|a| a.path).collect();
    assert_eq!(paths, [a.clone(), b.clone()]);
    assert!(
        wait_until(Duration::from_secs(3), || events
            .lock()
            .is_ok_and(|v| v.contains(&ShelfEvent::DraggedOut(vec![7, 8])))),
        "dragged out event: {:?}",
        events.lock().map(|v| v.clone())
    );
    drop(target);
    close_shelf();
    // The shelf never moves or deletes the originals.
    assert!(a.is_file() && b.is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

type Hits = Arc<Mutex<Vec<Point>>>;

fn watch(require_drag: bool) -> Hits {
    let hits: Hits = Arc::default();
    let h = hits.clone();
    facade::start_shake_watch(
        Sensitivity::Medium,
        require_drag,
        Box::new(move |p| {
            if let Ok(mut v) = h.lock() {
                v.push(p);
            }
        }),
    )
    .expect("watch");
    assert!(facade::shake_watch_active());
    hits
}

fn zigzag(c: Point) {
    // SAFETY: plain query.
    let dpi = unsafe { ::windows::Win32::UI::HiDpi::GetDpiForSystem() };
    let amp = crate::picker::scale(80, dpi);
    for i in 0..10 {
        let x = if i % 2 == 0 { c.x + amp } else { c.x - amp };
        glide(c, Point { x, y: c.y }, 3);
    }
}

#[test]
#[ignore = "live: moves the real mouse over test windows"]
fn shaking_while_dragging_is_recognized() {
    physical();
    let r = Rect {
        x: 300,
        y: 300,
        width: 500,
        height: 300,
    };
    let win = TestWindow::new(r, None);
    let c = center(r);
    let fired = |hits: &Hits| {
        wait_until(Duration::from_millis(800), || {
            !hits.lock().expect("hits").is_empty()
        })
    };

    // Just moving around: never.
    let hits = watch(true);
    mouse(MOUSE_EVENT_FLAGS(0), c.x, c.y);
    zigzag(c);
    assert!(!fired(&hits), "no shake without a drag");

    // Button held on a plain window (drawing, selecting): not a drag and
    // drop, ignored by default...
    mouse(MOUSEEVENTF_LEFTDOWN, c.x, c.y);
    zigzag(c);
    mouse(MOUSEEVENTF_LEFTUP, c.x, c.y);
    assert!(!fired(&hits), "plain button-held shake ignored");

    // ...but counted when any drag may open the shelf.
    let hits = watch(false);
    mouse(MOUSEEVENTF_LEFTDOWN, c.x, c.y);
    zigzag(c);
    mouse(MOUSEEVENTF_LEFTUP, c.x, c.y);
    assert!(fired(&hits), "shake recognized with require_drag off");
    drop(win);

    // A real OLE drag of a file with a shake in the middle.
    let hits = watch(true);
    let dir = temp_dir("shake");
    let file = dir.join("shake.txt");
    std::fs::write(&file, "x").expect("file");
    let start = Point { x: 500, y: 450 };
    drag_onto(
        move || ole::data_object(&[file]),
        start,
        start,
        || {
            zigzag(Point {
                x: start.x + 20,
                y: start.y + 5,
            })
        },
    );
    assert!(fired(&hits), "shake during a drag and drop");
    facade::stop_shake_watch();
    assert!(!facade::shake_watch_active());
    let _ = std::fs::remove_dir_all(&dir);
}
