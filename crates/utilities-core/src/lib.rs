//! Pure logic of four Samtix utilities. Nothing here touches the OS: the
//! platform layer (`samtix-platform`) gathers data and performs actions, the
//! apps decide what to show, and this crate holds the rules in between so
//! they can be unit-tested on every system.
//!
//! - [`closed`] — Undo Close Window: history of recently closed windows,
//!   exclusions, how to reopen an entry and where to put it back.
//! - [`diskmap`] — Disk space map: folder tree aggregation with bounded
//!   memory, largest files/folders, totals by extension.
//! - [`ports`] — Port Inspector: socket rows, search, sorting, process risk.
//! - [`timer`] — Floating timers: countdown, stopwatch and Pomodoro state
//!   machine, clock formatting with Latin or Arabic-Indic digits.
#![forbid(unsafe_code)]

pub mod closed;
pub mod digits;
pub mod diskmap;
pub mod ports;
pub mod timer;

use serde::{Deserialize, Serialize};

/// A rectangle in physical screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.width)
    }

    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height)
    }

    /// Area of the overlap with `other` (0 when they do not touch).
    pub fn overlap_area(&self, other: &Rect) -> i64 {
        let w = i64::from(self.right().min(other.right())) - i64::from(self.x.max(other.x));
        let h = i64::from(self.bottom().min(other.bottom())) - i64::from(self.y.max(other.y));
        if w <= 0 || h <= 0 { 0 } else { w * h }
    }
}

/// Executable file name in lower case (`C:\X\Code.exe` → `code.exe`).
pub fn exe_file_name(path: &str) -> String {
    let lower = path.to_lowercase();
    lower
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(&lower)
        .to_owned()
}

/// Whether `process_path` matches an entry of an exclusion list. An entry
/// matches the file name with or without `.exe`, ignoring case; entries with
/// a path separator match anywhere in the full path. Same rules as Always on
/// Top's excluded apps.
pub fn matches_app_list(process_path: &str, list: &[String]) -> bool {
    if process_path.is_empty() {
        return false;
    }
    let path = process_path.to_lowercase();
    let file = exe_file_name(&path);
    let stem = file.strip_suffix(".exe").unwrap_or(&file);
    list.iter().any(|entry| {
        let entry = entry.trim().to_lowercase();
        if entry.is_empty() {
            false
        } else if entry.contains(['\\', '/']) {
            path.contains(&entry)
        } else {
            file == entry || stem == entry.strip_suffix(".exe").unwrap_or(&entry)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlap() {
        let a = Rect::new(0, 0, 100, 100);
        assert_eq!(a.overlap_area(&Rect::new(50, 50, 100, 100)), 2500);
        assert_eq!(a.overlap_area(&Rect::new(100, 0, 10, 10)), 0);
        assert_eq!(a.overlap_area(&Rect::new(-500, -500, 10, 10)), 0);
        assert_eq!(a.right(), 100);
        assert_eq!(a.bottom(), 100);
    }

    #[test]
    fn app_list() {
        let list = vec![
            "Game.exe".to_owned(),
            "obs64".into(),
            "\\steamapps\\".into(),
            " ".into(),
        ];
        assert!(matches_app_list("C:\\Games\\GAME.EXE", &list));
        assert!(matches_app_list("C:\\obs\\obs64.exe", &list));
        assert!(matches_app_list(
            "D:\\Steam\\steamapps\\common\\x.exe",
            &list
        ));
        assert!(!matches_app_list("C:\\Games\\endgame.exe", &list));
        assert!(!matches_app_list("", &list));
        assert_eq!(exe_file_name("C:\\X\\Code.exe"), "code.exe");
        assert_eq!(exe_file_name("plain"), "plain");
    }
}
