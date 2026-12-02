//! Windows side of the Drop Shelf (see `crate::drop_shelf`).
//!
//! - `window`: the shelf window on its own OLE thread, created when the
//!   shelf opens and gone when it closes (no thread, no window, no OLE
//!   apartment in between).
//! - `ole`: the drop target and the data object for dragging items out.
//! - `hook`: the shake watcher (low-level mouse hook), only while
//!   shake-to-open is on.
//!
//! Other threads talk to the window through a small command queue and a
//! posted message.

mod hook;
mod ole;
mod window;

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use crate::drop_shelf::{Sensitivity, ShakeHandler, ShelfHandler, ShelfOptions, ShelfView};
use crate::{PlatformError, Point, Result};

pub(crate) enum Cmd {
    Show {
        options: Box<ShelfOptions>,
        view: ShelfView,
        at: Option<Point>,
        handler: ShelfHandler,
    },
    View(ShelfView),
    Close,
}

struct Shared {
    /// The shelf thread is running (its window may still be starting).
    running: bool,
    /// Its window, once created (0 before).
    hwnd: isize,
    queue: VecDeque<Cmd>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    running: false,
    hwnd: 0,
    queue: VecDeque::new(),
});

/// Set while the shelf runs its own drag-out loop.
pub(crate) static DRAGGING_OUT: AtomicBool = AtomicBool::new(false);

fn lock() -> std::sync::MutexGuard<'static, Shared> {
    SHARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn take_cmds() -> Vec<Cmd> {
    lock().queue.drain(..).collect()
}

fn set_hwnd(hwnd: isize) {
    lock().hwnd = hwnd;
}

/// Called by the shelf thread when its window is gone. Returns `true` when
/// another "show" arrived meanwhile and the thread should make a new window.
fn finished() -> bool {
    let mut s = lock();
    s.hwnd = 0;
    if s.queue.iter().any(|c| matches!(c, Cmd::Show { .. })) {
        return true;
    }
    s.queue.clear();
    s.running = false;
    false
}

fn push(cmd: Cmd) {
    let mut s = lock();
    if !s.running {
        return;
    }
    s.queue.push_back(cmd);
    if s.hwnd != 0 {
        window::wake(s.hwnd);
    }
}

pub fn open(
    options: ShelfOptions,
    view: ShelfView,
    at: Option<Point>,
    handler: ShelfHandler,
) -> Result<()> {
    if dragging_out() {
        // A shake while dragging the shelf's own items out: it is open.
        return Ok(());
    }
    let mut s = lock();
    s.queue.push_back(Cmd::Show {
        options: Box::new(options),
        view,
        at,
        handler,
    });
    if s.running {
        if s.hwnd != 0 {
            window::wake(s.hwnd);
        }
        return Ok(());
    }
    s.running = true;
    drop(s);
    let spawned = std::thread::Builder::new()
        .name("samtix-drop-shelf".into())
        .spawn(window::thread_main);
    if let Err(e) = spawned {
        let mut s = lock();
        s.running = false;
        s.queue.clear();
        return Err(PlatformError::Io(e));
    }
    Ok(())
}

pub fn update(view: ShelfView) {
    push(Cmd::View(view));
}

pub fn close() {
    push(Cmd::Close);
}

pub fn is_open() -> bool {
    lock().running
}

pub fn dragging_out() -> bool {
    DRAGGING_OUT.load(std::sync::atomic::Ordering::SeqCst)
}

pub fn start_shake_watch(
    sensitivity: Sensitivity,
    require_drag: bool,
    on_shake: ShakeHandler,
) -> Result<()> {
    hook::start(sensitivity, require_drag, on_shake)
}

pub fn stop_shake_watch() {
    hook::stop();
}

pub fn shake_watch_active() -> bool {
    hook::active()
}

#[cfg(test)]
mod tests;
