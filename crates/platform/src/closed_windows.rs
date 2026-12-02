//! Window tracking and reopening for Undo Close Window.
//!
//! While [`start`]ed, out-of-context WinEvent hooks follow top-level app
//! windows (shown, moved, focused, destroyed). Facts that are gone once a
//! window closes — the executable, its command line, the window position and
//! for File Explorer the folder — are cached while the window is open, and a
//! [`ClosedWindow`] is queued when it is destroyed. The module collects them
//! with [`take_closed`] and decides what to keep (`samtix_utilities_core::closed`).
//!
//! The tracking runs on a thread of its own (hooks, message loop, COM
//! apartment and per-window state all live there), so slow or hung apps and
//! a busy Explorer never hold up the runner's event loop. The functions here
//! are safe to call from the event-loop thread: they read shared data or
//! hand work to other threads. [`reopen`] starts programs on a worker and
//! reports the outcome through [`take_reopened`]. [`stop`] removes every
//! hook and ends the thread; nothing is installed before [`start`], and a
//! stopped tracker can be started again.

use samtix_utilities_core::Rect;
pub use samtix_utilities_core::closed::{ClosedWindow, LaunchPlan, Placement};

#[cfg(windows)]
pub use crate::windows::closed_windows::{
    active_hooks, beep, confirm, is_running, monitors, popup_menu, reopen, start, stop,
    take_closed, take_reopened, tracked_windows,
};

#[cfg(not(windows))]
pub use self::unsupported::*;

/// Most closed windows queued before the module collects them.
pub const QUEUE_LIMIT: usize = 64;

/// Keep the newest [`QUEUE_LIMIT`] entries.
pub fn push_bounded(queue: &mut std::collections::VecDeque<ClosedWindow>, w: ClosedWindow) {
    queue.push_back(w);
    while queue.len() > QUEUE_LIMIT {
        queue.pop_front();
    }
}

/// Work areas of the connected monitors, for `restore_rect`.
pub type Monitors = Vec<Rect>;

#[cfg(not(windows))]
mod unsupported {
    use super::{ClosedWindow, LaunchPlan, Monitors, Placement};
    use crate::{Menu, MenuId, PlatformError, Result};

    pub fn start() -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn stop() {}
    pub fn is_running() -> bool {
        false
    }
    pub fn active_hooks() -> usize {
        0
    }
    pub fn tracked_windows() -> usize {
        0
    }
    pub fn take_closed() -> Vec<ClosedWindow> {
        Vec::new()
    }
    pub fn reopen(
        _plan: &LaunchPlan,
        _class: &str,
        _placement: Option<Placement>,
        _ticket: u64,
    ) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn take_reopened() -> Vec<(u64, std::result::Result<(), String>)> {
        Vec::new()
    }
    pub fn monitors() -> Monitors {
        Vec::new()
    }
    pub fn popup_menu(_menu: &Menu, _rtl: bool) -> Option<MenuId> {
        None
    }
    pub fn confirm(_title: &str, _body: &str, _rtl: bool) -> bool {
        false
    }
    pub fn beep() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_is_bounded() {
        let mut q = std::collections::VecDeque::new();
        for i in 0..(QUEUE_LIMIT as u64 + 10) {
            push_bounded(
                &mut q,
                ClosedWindow {
                    id: i,
                    ..Default::default()
                },
            );
        }
        assert_eq!(q.len(), QUEUE_LIMIT);
        assert_eq!(q.front().map(|w| w.id), Some(10));
    }
}
