//! Shake watcher: a low-level mouse hook on a small thread of its own.
//!
//! Windows has no system-wide "a drag started" notification, so the hook
//! follows the left button: the hook procedure only stores the press point
//! and returns, and the shake detector runs only while the button is held and
//! the pointer has left the drag rectangle (a drag is in progress). A
//! recognized shake is checked once more (not while a window is being moved
//! or sized, where Windows' own "title bar shake" applies) and handed to the
//! thread's message loop, so the hook itself never waits on anything.
//!
//! The thread exists only while shake-to-open is on. It runs nothing between
//! mouse events; its cost is the hook call per mouse message.

use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;

use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::Threading::GetCurrentThreadId;
use ::windows::Win32::UI::HiDpi::GetDpiForSystem;
use ::windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GUI_INMOVESIZE, GUITHREADINFO, GetClassNameW,
    GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetSystemMetrics, GetWindowThreadProcessId,
    HC_ACTION, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SM_CXDRAG,
    SM_CYDRAG, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_QUIT,
};
use samtix_drop_shelf_core::{DragTracker, Sensitivity};

use super::super::os_err;
use crate::drop_shelf::ShakeHandler;
use crate::{PlatformError, Point, Result};

const WM_SHAKE: u32 = WM_APP + 71;

struct Watcher {
    thread_id: u32,
    join: JoinHandle<()>,
}

static WATCHER: Mutex<Option<Watcher>> = Mutex::new(None);
/// Only real OLE drags count (see `shake_counts`).
static REQUIRE_DRAG: AtomicBool = AtomicBool::new(true);

thread_local! {
    static TRACKER: RefCell<Option<DragTracker>> = const { RefCell::new(None) };
}

/// Class of the hidden window OLE captures the mouse with while
/// `DoDragDrop` runs (verified by the live test
/// `files_and_text_drop_onto_the_shelf`).
const OLE_DRAG_CLASS: &str = "CLIPBRDWNDCLASS";

/// Whether a shake at this moment should open the shelf.
///
/// Never while a window is being moved or sized (Windows' own "shake the
/// title bar" gesture). With `require_drag`, only while an OLE drag and drop
/// is running in the foreground app (its mouse capture is OLE's tracking
/// window), so scribbling in a paint program or selecting text does not
/// open the shelf.
fn shake_counts(require_drag: bool) -> bool {
    // SAFETY: plain queries; GUITHREADINFO carries its size and the class
    // buffer its length.
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return !require_drag;
        }
        let tid = GetWindowThreadProcessId(fg, None);
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(tid, &mut info).is_err() {
            return !require_drag;
        }
        if info.flags.0 & GUI_INMOVESIZE.0 != 0 {
            return false;
        }
        if !require_drag {
            return true;
        }
        if info.hwndCapture.is_invalid() {
            return false;
        }
        let mut buf = [0u16; 64];
        let n = GetClassNameW(info.hwndCapture, &mut buf).max(0) as usize;
        String::from_utf16_lossy(&buf[..n]) == OLE_DRAG_CLASS
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for HC_ACTION, `lparam` points to an MSLLHOOKSTRUCT that
        // is valid for the duration of this call.
        let ms = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let (x, y) = (ms.pt.x, ms.pt.y);
        let fired = TRACKER.with(|t| {
            let Ok(mut t) = t.try_borrow_mut() else {
                return false;
            };
            let Some(t) = t.as_mut() else { return false };
            match wparam.0 as u32 {
                WM_LBUTTONDOWN => {
                    t.button_down(x, y);
                    false
                }
                WM_LBUTTONUP => {
                    t.button_up();
                    false
                }
                WM_MOUSEMOVE => t.moved(x, y, u64::from(ms.time)),
                _ => false,
            }
        });
        if fired && shake_counts(REQUIRE_DRAG.load(Ordering::Relaxed)) {
            // SAFETY: posting to this thread's own queue; handled by the
            // loop in `run`, after the hook has returned.
            unsafe {
                let _ = PostThreadMessageW(
                    GetCurrentThreadId(),
                    WM_SHAKE,
                    WPARAM(x as isize as usize),
                    LPARAM(y as isize),
                );
            }
        }
    }
    // SAFETY: passing the event on unchanged, as every hook must.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn run(sensitivity: Sensitivity, on_shake: ShakeHandler, ready: mpsc::Sender<Result<u32>>) {
    // SAFETY: plain thread setup: PeekMessage creates this thread's queue
    // before anyone posts to it; the hook is removed below on this thread.
    let hook = unsafe {
        let mut msg = MSG::default();
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let dpi = GetDpiForSystem();
        let drag = (GetSystemMetrics(SM_CXDRAG), GetSystemMetrics(SM_CYDRAG));
        TRACKER.with(|t| {
            *t.borrow_mut() = Some(DragTracker::new(sensitivity.params().scaled(dpi), drag));
        });
        let module = GetModuleHandleW(None).ok();
        SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module.map(Into::into), 0)
    };
    let hook = match hook {
        Ok(h) => {
            // SAFETY: plain query.
            let _ = ready.send(Ok(unsafe { GetCurrentThreadId() }));
            h
        }
        Err(e) => {
            let _ = ready.send(Err(os_err(e)));
            return;
        }
    };
    let mut msg = MSG::default();
    loop {
        // SAFETY: standard message loop on this thread.
        let r = unsafe { GetMessageW(&mut msg, None::<HWND>, 0, 0) };
        if r.0 <= 0 || msg.message == WM_QUIT {
            break;
        }
        if msg.message == WM_SHAKE && msg.hwnd.is_invalid() {
            let p = Point {
                x: msg.wParam.0 as isize as i32,
                y: msg.lParam.0 as i32,
            };
            on_shake(p);
            continue;
        }
        // SAFETY: dispatching our own thread's messages.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // SAFETY: the hook was installed by this thread above.
    let _ = unsafe { UnhookWindowsHookEx(hook) };
    TRACKER.with(|t| t.borrow_mut().take());
}

pub fn start(sensitivity: Sensitivity, require_drag: bool, on_shake: ShakeHandler) -> Result<()> {
    stop();
    REQUIRE_DRAG.store(require_drag, Ordering::Relaxed);
    let (tx, rx) = mpsc::channel();
    let join = std::thread::Builder::new()
        .name("samtix-shelf-shake".into())
        .stack_size(128 * 1024)
        .spawn(move || run(sensitivity, on_shake, tx))?;
    let thread_id = rx
        .recv()
        .map_err(|_| PlatformError::Os("shake watcher did not start".into()))??;
    let mut w = WATCHER
        .lock()
        .map_err(|_| PlatformError::Os("shake watcher state poisoned".into()))?;
    *w = Some(Watcher { thread_id, join });
    Ok(())
}

pub fn stop() {
    let old = WATCHER.lock().ok().and_then(|mut w| w.take());
    if let Some(w) = old {
        // SAFETY: posting WM_QUIT to the watcher thread's queue (created in
        // `run` before it reported ready).
        let _ = unsafe { PostThreadMessageW(w.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        let _ = w.join.join();
    }
}

pub fn active() -> bool {
    WATCHER.lock().is_ok_and(|w| w.is_some())
}
