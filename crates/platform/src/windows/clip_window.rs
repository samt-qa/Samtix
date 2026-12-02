//! Windows of the Clipboard tool: the clipboard watcher thread and the
//! message-only window on the runner's UI thread.
//!
//! Watching (`AddClipboardFormatListener`, history / sync / paste-stack
//! collection) runs on its own thread with its own message-only window and
//! message loop, so opening and reading the clipboard (retries while another
//! app holds it, formats Excel or Word render on demand, large blocks) never
//! stalls the runner's hotkeys, tray or IPC. The change callback runs on that
//! thread.
//!
//! The UI-thread window exists while the clipboard is watched or while the
//! paste stack grabs Ctrl+V and Esc. It owns Samtix's clipboard writes, runs
//! work posted with [`post_to_ui`] and receives the paste-stack hotkeys.
//! Without either there is no window, no thread, no listener and no hotkey.
//!
//! Paste stack keys use `RegisterHotKey` instead of a low-level keyboard
//! hook: Windows delivers `WM_HOTKEY` for Ctrl+V / Esc only while the stack
//! is active, Samtix puts the next item on the clipboard, releases the key
//! for a moment, and re-sends it so the focused app pastes as usual. No
//! hook sees the user's other keys, and nothing runs between key presses.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;

use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use ::windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, HWND_MESSAGE,
    KillTimer, MSG, PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassW,
    SetTimer, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLIPBOARDUPDATE,
    WM_HOTKEY, WM_TIMER, WNDCLASSW, WNDPROC,
};
use ::windows::core::{PCWSTR, w};

use super::os_err;
use crate::clipboard_tool::{ChangeFn, ClipData, StackKey, StackKeyFn};
use crate::{PlatformError, Result};

const CLASS_NAME: PCWSTR = w!("SamtixClipboardListener");
const WATCH_CLASS: PCWSTR = w!("SamtixClipboardWatcher");
const HK_PASTE: i32 = 0xC1;
const HK_ESCAPE: i32 = 0xC2;
const TIMER_REARM: usize = 1;
/// Time for the re-sent key to pass the hotkey check before the hotkey is
/// registered again.
const REARM_MS: u32 = 120;
const VK_V: u32 = 0x56;
/// Posted by other threads: write the queued clipboard data.
const WM_WRITE_QUEUED: u32 = WM_APP + 41;
/// Posted by other threads: run the queued closures on the UI thread.
const WM_RUN_QUEUED: u32 = WM_APP + 42;
/// Posted to the watcher window: leave the watcher's message loop.
const WM_WATCH_STOP: u32 = WM_APP + 43;

type UiTask = Box<dyn FnOnce() + Send>;
/// The change callback, shared by the UI thread (replace / clear) and the
/// watcher thread (call). Cleared before the thread is stopped.
type SharedChange = Arc<Mutex<Option<ChangeFn>>>;

/// The UI-thread window, readable from other threads (for posting).
static SHARED_HWND: AtomicIsize = AtomicIsize::new(0);
/// Data other threads want on the clipboard (the newest wins).
static QUEUED: Mutex<Option<ClipData>> = Mutex::new(None);
/// Work other threads want done on the UI thread, in order.
static UI_TASKS: Mutex<Vec<UiTask>> = Mutex::new(Vec::new());
/// The watcher thread, while the clipboard is watched.
static WATCHER: Mutex<Option<Watcher>> = Mutex::new(None);

struct Watcher {
    hwnd: isize,
    on_change: SharedChange,
    thread: JoinHandle<()>,
}

thread_local! {
    static HWND_: Cell<isize> = const { Cell::new(0) };
    static GRABBED: Cell<bool> = const { Cell::new(false) };
    static ON_KEY: RefCell<Option<StackKeyFn>> = const { RefCell::new(None) };
    /// The watcher window, on the watcher thread only.
    static WATCH_HWND: Cell<isize> = const { Cell::new(0) };
    /// The change callback, on the watcher thread only.
    static WATCH_CHANGE: RefCell<Option<SharedChange>> = const { RefCell::new(None) };
}

/// The UI-thread window, if it exists (also used as clipboard owner).
pub(crate) fn window() -> Option<HWND> {
    let h = HWND_.with(Cell::get);
    (h != 0).then_some(HWND(h as *mut _))
}

/// The window to open the clipboard with on this thread: the UI window on
/// the UI thread, the watcher window on the watcher thread.
pub(crate) fn clipboard_owner() -> Option<HWND> {
    window().or_else(|| {
        let h = WATCH_HWND.with(Cell::get);
        (h != 0).then_some(HWND(h as *mut _))
    })
}

/// Create a message-only window of `class` (registered on first use) owned
/// by the calling thread.
fn create_message_window(class: PCWSTR, proc_: WNDPROC) -> Result<HWND> {
    // SAFETY: registering a class with a valid static name and window
    // procedure (registering it again fails harmlessly), then creating a
    // message-only window (HWND_MESSAGE parent) owned by this thread. The
    // caller destroys it on the same thread.
    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(os_err)?;
        let wc = WNDCLASSW {
            lpfnWndProc: proc_,
            hInstance: hinstance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Samtix clipboard"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinstance.into()),
            None,
        )
        .map_err(os_err)
    }
}

fn ensure_window() -> Result<HWND> {
    if let Some(h) = window() {
        return Ok(h);
    }
    let hwnd = create_message_window(CLASS_NAME, Some(wndproc))?;
    HWND_.with(|c| c.set(hwnd.0 as isize));
    SHARED_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    Ok(hwnd)
}

fn drop_window_if_unused() {
    if is_watching() || GRABBED.with(Cell::get) {
        return;
    }
    if let Some(h) = window() {
        HWND_.with(|c| c.set(0));
        SHARED_HWND.store(0, Ordering::SeqCst);
        // Nothing would run them any more.
        if let Ok(mut q) = UI_TASKS.lock() {
            q.clear();
        }
        // SAFETY: our own window, created on this thread.
        let _ = unsafe { DestroyWindow(h) };
    }
}

// ---------------------------------------------------------------------------
// Clipboard watcher thread
// ---------------------------------------------------------------------------

/// Call `on_change` (on the watcher thread) after every clipboard change
/// until [`stop_watching`]. Call on the UI thread. While watching, calling
/// it again only replaces the callback.
pub fn start_watching(on_change: ChangeFn) -> Result<()> {
    let mut slot = WATCHER
        .lock()
        .map_err(|_| PlatformError::Os("clipboard watcher state poisoned".into()))?;
    if let Some(w) = slot.as_ref() {
        if let Ok(mut c) = w.on_change.lock() {
            *c = Some(on_change);
        }
        return Ok(());
    }
    // The UI window owns Samtix's writes and runs `post_to_ui` work.
    ensure_window()?;
    let shared: SharedChange = Arc::new(Mutex::new(Some(on_change)));
    let (ready_tx, ready_rx) = mpsc::channel();
    let thread_change = Arc::clone(&shared);
    let spawned = std::thread::Builder::new()
        .name("samtix-clipboard-watch".into())
        .spawn(move || watch_thread(thread_change, &ready_tx));
    let started = match spawned {
        Ok(thread) => match ready_rx.recv() {
            Ok(Ok(hwnd)) => Ok(Watcher {
                hwnd,
                on_change: shared,
                thread,
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err(PlatformError::Os("clipboard watcher did not start".into()))
            }
        },
        Err(e) => Err(PlatformError::Os(format!(
            "cannot start the clipboard watcher: {e}"
        ))),
    };
    match started {
        Ok(w) => {
            *slot = Some(w);
            Ok(())
        }
        Err(e) => {
            drop(slot);
            drop_window_if_unused();
            Err(e)
        }
    }
}

/// Remove the listener and end the watcher thread (waits for a callback
/// that is running). Call on the UI thread.
pub fn stop_watching() {
    let w = WATCHER.lock().ok().and_then(|mut s| s.take());
    if let Some(w) = w {
        // No further calls; waits for one that is running right now.
        if let Ok(mut c) = w.on_change.lock() {
            *c = None;
        }
        // SAFETY: posting to the watcher window; a stale handle fails, and
        // then the thread has already left its loop.
        let _ = unsafe {
            PostMessageW(
                Some(HWND(w.hwnd as *mut _)),
                WM_WATCH_STOP,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if w.thread.join().is_err() {
            tracing::warn!("clipboard watcher ended with a panic");
        }
    }
    drop_window_if_unused();
}

pub fn is_watching() -> bool {
    WATCHER.lock().is_ok_and(|w| w.is_some())
}

/// Body of the watcher thread: own window, listener, message loop.
fn watch_thread(on_change: SharedChange, ready: &mpsc::Sender<Result<isize>>) {
    let hwnd = match create_message_window(WATCH_CLASS, Some(watch_proc)) {
        Ok(h) => h,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    // SAFETY: our own window, on this thread; removed below.
    if let Err(e) = unsafe { AddClipboardFormatListener(hwnd) } {
        // SAFETY: our own window, created on this thread.
        let _ = unsafe { DestroyWindow(hwnd) };
        let _ = ready.send(Err(os_err(e)));
        return;
    }
    WATCH_HWND.with(|c| c.set(hwnd.0 as isize));
    WATCH_CHANGE.with(|c| *c.borrow_mut() = Some(on_change));
    let _ = ready.send(Ok(hwnd.0 as isize));
    let mut msg = MSG::default();
    // SAFETY: standard blocking message loop of this thread; it ends on
    // WM_QUIT (0) or an error (-1).
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    WATCH_CHANGE.with(|c| c.borrow_mut().take());
    WATCH_HWND.with(|c| c.set(0));
    // SAFETY: the listener was added to this window, created on this thread.
    unsafe {
        let _ = RemoveClipboardFormatListener(hwnd);
        let _ = DestroyWindow(hwnd);
    }
}

extern "system" fn watch_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            // Changes that queued up while the last one was read: the
            // callback reads what is on the clipboard now, once.
            let mut more = MSG::default();
            // SAFETY: removing this window's own queued messages.
            while unsafe {
                PeekMessageW(
                    &mut more,
                    Some(hwnd),
                    WM_CLIPBOARDUPDATE,
                    WM_CLIPBOARDUPDATE,
                    PM_REMOVE,
                )
            }
            .as_bool()
            {}
            let shared = WATCH_CHANGE.with(|c| c.borrow().clone());
            if let Some(shared) = shared
                && let Ok(mut cb) = shared.lock()
                && let Some(cb) = cb.as_mut()
            {
                cb();
            }
            LRESULT(0)
        }
        WM_WATCH_STOP => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Run `task` on the UI thread (from the watcher or any other thread), for
/// work that touches the UI thread's windows. Fails when neither the
/// clipboard is watched nor the paste stack is active.
pub fn post_to_ui(task: Box<dyn FnOnce() + Send>) -> Result<()> {
    let h = SHARED_HWND.load(Ordering::SeqCst);
    if h == 0 {
        return Err(PlatformError::Os(
            "clipboard listener is not running".into(),
        ));
    }
    if let Ok(mut q) = UI_TASKS.lock() {
        q.push(task);
    }
    // SAFETY: posting to a window of this process; a stale handle fails.
    unsafe { PostMessageW(Some(HWND(h as *mut _)), WM_RUN_QUEUED, WPARAM(0), LPARAM(0)) }
        .map_err(os_err)
}

/// Run this thread's messages for `d` (tests and tools that have no event
/// loop of their own).
pub fn pump_messages(d: std::time::Duration) {
    let end = std::time::Instant::now() + d;
    while std::time::Instant::now() < end {
        let mut msg = MSG::default();
        // SAFETY: standard non-blocking message loop on this thread.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

// ---------------------------------------------------------------------------
// Paste stack keys
// ---------------------------------------------------------------------------

fn register(hwnd: HWND, id: i32) -> Result<()> {
    let (mods, vk) = match id {
        HK_PASTE => (MOD_CONTROL | MOD_NOREPEAT, VK_V),
        _ => (MOD_NOREPEAT, u32::from(VK_ESCAPE.0)),
    };
    // SAFETY: registering on our own window with a private id.
    unsafe { RegisterHotKey(Some(hwnd), id, mods, vk) }.map_err(|e| {
        PlatformError::Os(format!(
            "cannot grab {} for the paste stack: {}",
            if id == HK_PASTE { "Ctrl+V" } else { "Esc" },
            e.message()
        ))
    })
}

fn unregister(hwnd: HWND, id: i32) {
    // SAFETY: unregistering our own id; failing for an id that is not
    // registered is harmless.
    let _ = unsafe { UnregisterHotKey(Some(hwnd), id) };
}

/// Grab Ctrl+V and Esc for the paste stack. `on_key` runs before the key is
/// passed on to the focused app.
pub fn grab_stack_keys(on_key: StackKeyFn) -> Result<()> {
    ON_KEY.with(|c| *c.borrow_mut() = Some(on_key));
    if GRABBED.with(Cell::get) {
        return Ok(());
    }
    let hwnd = ensure_window()?;
    let r = register(hwnd, HK_PASTE)
        .and_then(|()| register(hwnd, HK_ESCAPE).inspect_err(|_| unregister(hwnd, HK_PASTE)));
    if let Err(e) = r {
        ON_KEY.with(|c| c.borrow_mut().take());
        drop_window_if_unused();
        return Err(e);
    }
    GRABBED.with(|c| c.set(true));
    Ok(())
}

pub fn release_stack_keys() {
    ON_KEY.with(|c| drop(c.borrow_mut().take()));
    if !GRABBED.with(|c| c.replace(false)) {
        return;
    }
    if let Some(h) = window() {
        unregister(h, HK_PASTE);
        unregister(h, HK_ESCAPE);
        // SAFETY: killing our own timer; harmless if it is not running.
        let _ = unsafe { KillTimer(Some(h), TIMER_REARM) };
    }
    drop_window_if_unused();
}

pub fn stack_keys_grabbed() -> bool {
    GRABBED.with(Cell::get)
}

fn on_stack_hotkey(hwnd: HWND, id: i32) {
    let key = if id == HK_PASTE {
        StackKey::Paste
    } else {
        StackKey::Escape
    };
    // Let the key through to the app: release it, run the callback (which
    // may end the stack), re-send it, and take it back a moment later.
    unregister(hwnd, id);
    let cb = ON_KEY.with(|c| c.borrow_mut().take());
    if let Some(mut cb) = cb {
        cb(key);
        ON_KEY.with(|c| {
            let mut slot = c.borrow_mut();
            if slot.is_none() && GRABBED.with(Cell::get) {
                *slot = Some(cb);
            }
        });
    }
    match key {
        StackKey::Paste => super::clip_paste::inject_ctrl_v(),
        StackKey::Escape => super::clip_paste::inject_key(u32::from(VK_ESCAPE.0)),
    }
    if GRABBED.with(Cell::get) {
        // SAFETY: a timer on our own window.
        unsafe { SetTimer(Some(hwnd), TIMER_REARM, REARM_MS, None) };
    }
}

/// Put `data` on the clipboard from any thread: it is handed to the UI
/// thread, which owns the listener window (the clipboard needs an owner
/// window for `SetClipboardData`). Fails when nothing is being watched.
pub fn write_clipboard_later(data: ClipData) -> Result<()> {
    let h = SHARED_HWND.load(Ordering::SeqCst);
    if h == 0 {
        return Err(PlatformError::Os(
            "clipboard listener is not running".into(),
        ));
    }
    if let Ok(mut q) = QUEUED.lock() {
        *q = Some(data);
    }
    // SAFETY: posting to a window of this process; a stale handle fails.
    unsafe {
        PostMessageW(
            Some(HWND(h as *mut _)),
            WM_WRITE_QUEUED,
            WPARAM(0),
            LPARAM(0),
        )
    }
    .map_err(os_err)
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            let id = wparam.0 as i32;
            if (id == HK_PASTE || id == HK_ESCAPE) && GRABBED.with(Cell::get) {
                on_stack_hotkey(hwnd, id);
            }
            LRESULT(0)
        }
        WM_WRITE_QUEUED => {
            let data = QUEUED.lock().ok().and_then(|mut q| q.take());
            if let Some(d) = data
                && let Err(e) = super::clip_formats::write_clipboard(&d)
            {
                tracing::warn!("clipboard: queued write failed: {e}");
            }
            LRESULT(0)
        }
        WM_RUN_QUEUED => {
            // Taken out first: a task may post more.
            let tasks = UI_TASKS
                .lock()
                .map(|mut q| std::mem::take(&mut *q))
                .unwrap_or_default();
            for t in tasks {
                t();
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_REARM => {
            // SAFETY: our own timer.
            let _ = unsafe { KillTimer(Some(hwnd), TIMER_REARM) };
            if GRABBED.with(Cell::get) {
                for id in [HK_PASTE, HK_ESCAPE] {
                    // Already registered ids fail harmlessly.
                    if let Err(e) = register(hwnd, id) {
                        tracing::debug!("paste stack rearm: {e}");
                    }
                }
            }
            LRESULT(0)
        }
        // SAFETY: forwarding unhandled messages with the original arguments.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::time::Duration;

    use super::*;

    /// One test: the watcher state is process-wide, so parallel tests
    /// would see each other's watcher.
    #[test]
    fn watcher_and_window_lifecycle() {
        // Nothing exists until used.
        assert!(window().is_none());
        assert!(!is_watching() && !stack_keys_grabbed());
        stop_watching();
        release_stack_keys();
        assert!(window().is_none());
        assert!(post_to_ui(Box::new(|| {})).is_err(), "no UI window");

        // Watching: a thread with its own window, plus the UI window.
        start_watching(Box::new(|| {})).expect("watch");
        assert!(is_watching() && window().is_some());
        let watcher_hwnd = WATCHER.lock().expect("lock").as_ref().map(|w| w.hwnd);
        assert!(watcher_hwnd.is_some_and(|h| h != 0));
        assert_ne!(watcher_hwnd, window().map(|h| h.0 as isize));
        assert!(
            clipboard_owner() == window(),
            "UI thread opens the clipboard with the UI window"
        );
        // Replacing the callback keeps the same thread.
        start_watching(Box::new(|| {})).expect("again");
        assert_eq!(
            WATCHER.lock().expect("lock").as_ref().map(|w| w.hwnd),
            watcher_hwnd
        );

        // Work posted from another thread runs on this (UI) thread, in order.
        let ui = std::thread::current().id();
        let order = Arc::new(Mutex::new(Vec::new()));
        let on_ui = Arc::new(AtomicBool::new(true));
        let poster = {
            let order = Arc::clone(&order);
            let on_ui = Arc::clone(&on_ui);
            std::thread::spawn(move || {
                for i in 0..3 {
                    let order = Arc::clone(&order);
                    let on_ui = Arc::clone(&on_ui);
                    post_to_ui(Box::new(move || {
                        if std::thread::current().id() != ui {
                            on_ui.store(false, Ordering::SeqCst);
                        }
                        order.lock().expect("lock").push(i);
                    }))
                    .expect("post");
                }
            })
        };
        poster.join().expect("poster");
        pump_messages(Duration::from_millis(50));
        assert_eq!(*order.lock().expect("lock"), [0, 1, 2]);
        assert!(on_ui.load(Ordering::SeqCst));

        stop_watching();
        assert!(!is_watching());
        assert!(window().is_none(), "window destroyed when unused");
        assert!(post_to_ui(Box::new(|| {})).is_err());
    }

    /// Copies its own text (as another app would) and checks the callback
    /// runs on the watcher thread, not the caller's; restores the previous
    /// text. `cargo test -p samtix-platform clip_watch_live -- --ignored`.
    #[test]
    #[ignore = "uses the real clipboard"]
    fn clip_watch_live() {
        use crate::clipboard_tool::ReadRequest;
        let before = super::super::clip_formats::read_clipboard(&ReadRequest {
            text: true,
            max_bytes: 4 << 20,
            ..Default::default()
        })
        .ok()
        .and_then(|d| d.text);
        let me = std::thread::current().id();
        let calls = Arc::new(AtomicUsize::new(0));
        let off_thread = Arc::new(AtomicBool::new(true));
        {
            let calls = Arc::clone(&calls);
            let off_thread = Arc::clone(&off_thread);
            start_watching(Box::new(move || {
                if std::thread::current().id() == me {
                    off_thread.store(false, Ordering::SeqCst);
                }
                calls.fetch_add(1, Ordering::SeqCst);
            }))
            .expect("watch");
        }
        super::super::clip_formats::write_clipboard(&ClipData {
            text: Some("Samtix watcher test".into()),
            unmarked: true,
            ..Default::default()
        })
        .expect("write");
        // Nothing is pumped on this thread: the watcher has its own loop.
        let end = std::time::Instant::now() + Duration::from_secs(2);
        while calls.load(Ordering::SeqCst) == 0 && std::time::Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
        }
        stop_watching();
        let n = calls.load(Ordering::SeqCst);
        if let Some(t) = before {
            let _ = super::super::clip_formats::write_clipboard(&ClipData {
                text: Some(t),
                ..Default::default()
            });
        }
        assert!(n >= 1, "change seen");
        assert!(
            off_thread.load(Ordering::SeqCst),
            "callback off the caller's thread"
        );
    }
}
