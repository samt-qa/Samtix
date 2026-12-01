//! Window tracking and reopening for Undo Close Window.
//!
//! While [`start`]ed, out-of-context WinEvent hooks follow top-level app
//! windows (shown, moved, focused, destroyed). Facts that are gone once a
//! window closes — the executable, its command line, the window position and
//! for File Explorer the folder — are cached while the window is open, and a
//! [`ClosedWindow`] is queued when it is destroyed. The module collects them
//! with [`take_closed`] and decides what to keep (`samtix_utilities_core::closed`).
//!
//! Like `pin`, everything runs on the event-loop thread: the hooks deliver
//! through its message loop and the state is thread-local. [`stop`] removes
//! every hook; nothing is installed before [`start`].

use samtix_utilities_core::Rect;
pub use samtix_utilities_core::closed::{ClosedWindow, LaunchPlan, Placement};

#[cfg(windows)]
pub use crate::windows::closed_windows::{
    active_hooks, beep, confirm, is_running, monitors, popup_menu, reopen, start, stop,
    take_closed, tracked_windows,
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
    pub fn reopen(_plan: &LaunchPlan, _class: &str, _placement: Option<Placement>) -> Result<()> {
        Err(PlatformError::Unsupported)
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
