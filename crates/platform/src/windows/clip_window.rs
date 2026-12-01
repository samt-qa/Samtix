//! Message-only window of the Clipboard tool, on the runner's UI thread.
//!
//! It exists only while it is needed: while the clipboard is watched
//! (`AddClipboardFormatListener`, history / sync / paste-stack collection)
//! or while the paste stack grabs Ctrl+V and Esc. Without either there is no
//! window, no listener and no hotkey.
//!
//! Paste stack keys use `RegisterHotKey` instead of a low-level keyboard
//! hook: Windows delivers `WM_HOTKEY` for Ctrl+V / Esc only while the stack
//! is active, Samtix puts the next item on the clipboard, releases the key
//! for a moment, and re-sends it so the focused app pastes as usual. No
//! hook sees the user's other keys, and nothing runs between key presses.

use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use ::windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HWND_MESSAGE, KillTimer, RegisterClassW,
    SetTimer, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WM_HOTKEY, WM_TIMER, WNDCLASSW,
};
use ::windows::core::{PCWSTR, w};

use super::os_err;
use crate::clipboard_tool::{ClipData, StackKey, StackKeyFn};
use crate::{PlatformError, Result};

const CLASS_NAME: PCWSTR = w!("SamtixClipboardListener");
const HK_PASTE: i32 = 0xC1;
const HK_ESCAPE: i32 = 0xC2;
const TIMER_REARM: usize = 1;
/// Time for the re-sent key to pass the hotkey check before the hotkey is
/// registered again.
const REARM_MS: u32 = 120;
const VK_V: u32 = 0x56;
/// Posted by other threads: write the queued clipboard data.
const WM_WRITE_QUEUED: u32 = ::windows::Win32::UI::WindowsAndMessaging::WM_APP + 41;

/// The listener window, readable from other threads (for posting).
static SHARED_HWND: AtomicIsize = AtomicIsize::new(0);
/// Data other threads want on the clipboard (the newest wins).
static QUEUED: Mutex<Option<ClipData>> = Mutex::new(None);

thread_local! {
    static HWND_: Cell<isize> = const { Cell::new(0) };
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    static GRABBED: Cell<bool> = const { Cell::new(false) };
    static ON_CHANGE: RefCell<Option<Box<dyn FnMut()>>> = const { RefCell::new(None) };
    static ON_KEY: RefCell<Option<StackKeyFn>> = const { RefCell::new(None) };
}

/// The listener window, if it exists (also used as clipboard owner).
pub(crate) fn window() -> Option<HWND> {
    let h = HWND_.with(Cell::get);
    (h != 0).then_some(HWND(h as *mut _))
}

fn ensure_window() -> Result<HWND> {
    if let Some(h) = window() {
        return Ok(h);
    }
    // SAFETY: registering a class with a valid static name and window
    // procedure, then creating a message-only window (HWND_MESSAGE parent)
    // owned by this thread. It is destroyed in `drop_window_if_unused`.
    let hwnd = unsafe {
        let hinstance = GetModuleHandleW(None).map_err(os_err)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinstance.into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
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
        .map_err(os_err)?
    };
    HWND_.with(|c| c.set(hwnd.0 as isize));
    SHARED_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    Ok(hwnd)
}

fn drop_window_if_unused() {
    if WATCHING.with(Cell::get) || GRABBED.with(Cell::get) {
        return;
    }
    if let Some(h) = window() {
        HWND_.with(|c| c.set(0));
        SHARED_HWND.store(0, Ordering::SeqCst);
        // SAFETY: our own window, created on this thread.
        let _ = unsafe { DestroyWindow(h) };
    }
}

// ---------------------------------------------------------------------------
// Clipboard listener
// ---------------------------------------------------------------------------

/// Call `on_change` after every clipboard change until [`stop_watching`].
pub fn start_watching(on_change: Box<dyn FnMut()>) -> Result<()> {
    ON_CHANGE.with(|c| *c.borrow_mut() = Some(on_change));
    if WATCHING.with(Cell::get) {
        return Ok(());
    }
    let hwnd = ensure_window()?;
    // SAFETY: our own window; removed in `stop_watching`.
    if let Err(e) = unsafe { AddClipboardFormatListener(hwnd) } {
        ON_CHANGE.with(|c| c.borrow_mut().take());
        drop_window_if_unused();
        return Err(os_err(e));
    }
    WATCHING.with(|c| c.set(true));
    Ok(())
}

pub fn stop_watching() {
    ON_CHANGE.with(|c| drop(c.borrow_mut().take()));
    if !WATCHING.with(|c| c.replace(false)) {
        return;
    }
    if let Some(h) = window() {
        // SAFETY: the listener was added to this window.
        let _ = unsafe { RemoveClipboardFormatListener(h) };
    }
    drop_window_if_unused();
}

/// Run this thread's messages for `d` (tests and tools that have no event
/// loop of their own).
pub fn pump_messages(d: std::time::Duration) {
    use ::windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
    };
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

pub fn is_watching() -> bool {
    WATCHING.with(Cell::get)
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
        ::windows::Win32::UI::WindowsAndMessaging::PostMessageW(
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
        WM_CLIPBOARDUPDATE => {
            let cb = ON_CHANGE.with(|c| c.borrow_mut().take());
            if let Some(mut cb) = cb {
                cb();
                ON_CHANGE.with(|c| {
                    let mut slot = c.borrow_mut();
                    if slot.is_none() && WATCHING.with(Cell::get) {
                        *slot = Some(cb);
                    }
                });
            }
            LRESULT(0)
        }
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
    use super::*;

    #[test]
    fn nothing_exists_until_used() {
        assert!(window().is_none());
        assert!(!is_watching() && !stack_keys_grabbed());
        stop_watching();
        release_stack_keys();
        assert!(window().is_none());
    }

    #[test]
    fn watcher_window_lifecycle() {
        start_watching(Box::new(|| {})).expect("watch");
        assert!(is_watching() && window().is_some());
        stop_watching();
        assert!(!is_watching());
        assert!(window().is_none(), "window destroyed when unused");
    }
}
