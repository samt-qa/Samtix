//! Undo Close Window: the history of recently closed windows and how to
//! bring one back.
//!
//! The platform layer watches top-level windows and reports each one that is
//! destroyed as a [`ClosedWindow`]. This module decides which of those are
//! worth remembering ([`Policy`]), keeps the most recent ones ([`History`]),
//! and turns an entry into a [`LaunchPlan`] plus the place to put the new
//! window ([`restore_rect`]).

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::{Rect, exe_file_name, matches_app_list};

/// Saved position of a window, as `GetWindowPlacement` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Placement {
    /// Restored (non-maximized) rectangle, physical pixels.
    pub rect: Rect,
    pub maximized: bool,
}

/// A window that was closed, with what is needed to open it again.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ClosedWindow {
    /// Increasing number given by the history (unique per runner session).
    pub id: u64,
    pub title: String,
    /// Window class (`CabinetWClass` for File Explorer).
    pub class_name: String,
    /// Full path of the executable; empty when it could not be read.
    pub exe: String,
    /// Full command line of the process (best effort).
    pub command_line: Option<String>,
    /// Application User Model ID of a packaged (Store / MSIX) app.
    pub app_id: Option<String>,
    /// For File Explorer windows: the folder that was shown (a file-system
    /// path or a shell parsing name such as `::{20D04FE0-…}`).
    pub folder: Option<String>,
    pub placement: Placement,
    /// The process ran as administrator (or could not be inspected because
    /// it is more privileged than Samtix).
    pub elevated: bool,
    /// How long the window existed, in milliseconds.
    pub lifetime_ms: u64,
}

impl ClosedWindow {
    pub fn is_explorer_folder(&self) -> bool {
        self.class_name == EXPLORER_CLASS && self.folder.is_some()
    }

    /// Short text for a menu: `Title — app.exe`, truncated to `max` chars.
    pub fn label(&self, max: usize) -> String {
        let app = exe_file_name(&self.exe);
        let title = self.title.trim();
        let text = if self.is_explorer_folder() {
            if title.is_empty() {
                self.folder.clone().unwrap_or_default()
            } else {
                title.to_owned()
            }
        } else {
            match (title.is_empty(), app.is_empty()) {
                (false, false) => format!("{title} — {app}"),
                (false, true) => title.to_owned(),
                (true, _) => app,
            }
        };
        truncate(&text, max)
    }
}

/// File Explorer folder window class.
pub const EXPLORER_CLASS: &str = "CabinetWClass";

/// Shell and system windows that are never remembered: the desktop,
/// taskbars, Start, Search, Task View, notification flyouts.
const SYSTEM_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "ForegroundStaging",
    "Windows.UI.Core.CoreWindow",
    "#32770",
    "ConsoleWindowClass",
];

/// Processes whose windows are part of Windows itself, or hosts that cannot
/// be started again by path.
const SYSTEM_PROCESSES: &[&str] = &[
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "shellhost.exe",
    "lockapp.exe",
    "textinputhost.exe",
    "applicationframehost.exe",
    "systemsettings.exe",
    "taskmgr.exe",
    "consent.exe",
    "logonui.exe",
    "dwm.exe",
    "csrss.exe",
    "winlogon.exe",
    "rundll32.exe",
    "dllhost.exe",
    "werfault.exe",
    "openwith.exe",
    "pickerhost.exe",
];

/// Windows that lived shorter than this are splash screens or dialogs that
/// flashed by, not windows the user closed.
pub const MIN_LIFETIME_MS: u64 = 1500;

/// What to remember, from the module settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    pub max_entries: usize,
    pub include_explorer: bool,
    pub include_apps: bool,
    pub excluded_apps: Vec<String>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            max_entries: 10,
            include_explorer: true,
            include_apps: true,
            excluded_apps: Vec::new(),
        }
    }
}

/// Allowed range of [`Policy::max_entries`].
pub const MAX_ENTRIES_RANGE: (usize, usize) = (1, 50);

/// Why a closed window was not remembered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    System,
    ExplorerOff,
    AppsOff,
    Excluded,
    TooShort,
    NoWayBack,
}

impl Policy {
    /// `Ok(())` when `w` should be remembered.
    pub fn check(&self, w: &ClosedWindow) -> Result<(), Skip> {
        if is_system(&w.class_name, &w.exe) {
            return Err(Skip::System);
        }
        if w.lifetime_ms < MIN_LIFETIME_MS {
            return Err(Skip::TooShort);
        }
        if w.class_name == EXPLORER_CLASS {
            if !self.include_explorer {
                return Err(Skip::ExplorerOff);
            }
            if w.folder.is_none() {
                return Err(Skip::NoWayBack);
            }
            return Ok(());
        }
        if !self.include_apps {
            return Err(Skip::AppsOff);
        }
        if matches_app_list(&w.exe, &self.excluded_apps) {
            return Err(Skip::Excluded);
        }
        if plan(w).is_none() {
            return Err(Skip::NoWayBack);
        }
        Ok(())
    }
}

/// Shell/system windows (never remembered, never reopened).
pub fn is_system(class_name: &str, exe: &str) -> bool {
    if class_name == EXPLORER_CLASS {
        return false;
    }
    if SYSTEM_CLASSES.contains(&class_name) {
        return true;
    }
    let file = exe_file_name(exe);
    // explorer.exe windows other than folder windows are shell surfaces.
    file == "explorer.exe" || SYSTEM_PROCESSES.contains(&file.as_str())
}

/// The most recent closed windows, newest first.
#[derive(Debug, Default)]
pub struct History {
    entries: VecDeque<ClosedWindow>,
    next_id: u64,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// Remember `w` if the policy allows it. Returns its id.
    pub fn push(&mut self, mut w: ClosedWindow, policy: &Policy) -> Option<u64> {
        policy.check(&w).ok()?;
        // Closing the same folder twice in a row keeps one entry.
        if w.is_explorer_folder()
            && let Some(first) = self.entries.front()
            && first.is_explorer_folder()
            && first.folder == w.folder
        {
            self.entries.pop_front();
        }
        self.next_id += 1;
        w.id = self.next_id;
        self.entries.push_front(w);
        self.entries.truncate(policy.max_entries.max(1));
        Some(self.next_id)
    }

    /// Remove and return the most recently closed window.
    pub fn pop_latest(&mut self) -> Option<ClosedWindow> {
        self.entries.pop_front()
    }

    /// Remove and return the entry with `id`.
    pub fn take(&mut self, id: u64) -> Option<ClosedWindow> {
        let i = self.entries.iter().position(|e| e.id == id)?;
        self.entries.remove(i)
    }

    /// Put an entry back on top (reopening failed).
    pub fn restore(&mut self, w: ClosedWindow, policy: &Policy) {
        self.entries.push_front(w);
        self.entries.truncate(policy.max_entries.max(1));
    }

    pub fn entries(&self) -> impl Iterator<Item = &ClosedWindow> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Apply a changed policy: drop entries it no longer allows and trim.
    pub fn apply(&mut self, policy: &Policy) {
        self.entries.retain(|e| policy.check(e).is_ok());
        self.entries.truncate(policy.max_entries.max(1));
    }
}

/// How to open a closed window again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchPlan {
    /// `explorer.exe <folder>`.
    OpenFolder { folder: String },
    /// A packaged app, started through its AppUserModelID.
    Packaged { app_id: String },
    /// Start `exe` with `args` (the original command line without the
    /// program name). `elevated` processes are only restarted elevated
    /// (UAC prompt) and only after the user confirms.
    Process {
        exe: String,
        args: String,
        elevated: bool,
    },
}

/// Paths of packaged apps cannot be started directly.
fn is_packaged_path(exe: &str) -> bool {
    exe.to_lowercase().contains("\\windowsapps\\")
}

/// The plan for `w`, or `None` if it cannot be reopened.
pub fn plan(w: &ClosedWindow) -> Option<LaunchPlan> {
    if w.class_name == EXPLORER_CLASS {
        return w
            .folder
            .clone()
            .filter(|f| !f.trim().is_empty())
            .map(|folder| LaunchPlan::OpenFolder { folder });
    }
    if let Some(app_id) = w.app_id.clone().filter(|a| !a.trim().is_empty()) {
        return Some(LaunchPlan::Packaged { app_id });
    }
    if w.exe.is_empty() || is_packaged_path(&w.exe) {
        return None;
    }
    let args = w
        .command_line
        .as_deref()
        .map(|c| split_command_line(c).1.to_owned())
        .unwrap_or_default();
    Some(LaunchPlan::Process {
        exe: w.exe.clone(),
        args,
        elevated: w.elevated,
    })
}

/// Split a Windows command line into the program part and the rest, using
/// the rules `CommandLineToArgvW` applies to the first argument: quoted up
/// to the next quote, otherwise up to the first space or tab.
pub fn split_command_line(cmd: &str) -> (&str, &str) {
    let cmd = cmd.trim_start();
    let (program, rest) = if let Some(inner) = cmd.strip_prefix('"') {
        match inner.find('"') {
            Some(end) => (&inner[..end], &inner[end + 1..]),
            None => (inner, ""),
        }
    } else {
        match cmd.find([' ', '\t']) {
            Some(end) => (&cmd[..end], &cmd[end..]),
            None => (cmd, ""),
        }
    };
    (program, rest.trim_start_matches([' ', '\t']).trim_end())
}

/// Where to put the reopened window: its old rectangle if enough of it is
/// still on a connected monitor, else the same size centred on the first
/// monitor (clamped to fit). `monitors` are work areas, primary first.
pub fn restore_rect(old: Rect, monitors: &[Rect]) -> Rect {
    let Some(primary) = monitors.first() else {
        return old;
    };
    let width = old.width.max(1);
    let height = old.height.max(1);
    // The title bar area (top 40 px) must be reachable to move the window.
    let grip = Rect::new(old.x, old.y, width, height.min(40));
    let visible = monitors.iter().map(|m| grip.overlap_area(m)).sum::<i64>();
    if visible >= i64::from(width.min(120)) * i64::from(grip.height.min(20)) {
        return Rect::new(old.x, old.y, width, height);
    }
    let w = width.min(primary.width);
    let h = height.min(primary.height);
    Rect::new(
        primary.x + (primary.width - w) / 2,
        primary.y + (primary.height - h) / 2,
        w,
        h,
    )
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(exe: &str, title: &str) -> ClosedWindow {
        ClosedWindow {
            title: title.into(),
            class_name: "Notepad".into(),
            exe: exe.into(),
            command_line: Some(format!("\"{exe}\" C:\\notes\\a b.txt")),
            lifetime_ms: 60_000,
            placement: Placement {
                rect: Rect::new(100, 100, 800, 600),
                maximized: false,
            },
            ..Default::default()
        }
    }

    fn folder(path: &str) -> ClosedWindow {
        ClosedWindow {
            title: "Docs".into(),
            class_name: EXPLORER_CLASS.into(),
            exe: "C:\\Windows\\explorer.exe".into(),
            folder: Some(path.into()),
            lifetime_ms: 60_000,
            ..Default::default()
        }
    }

    #[test]
    fn history_keeps_newest_first_and_trims() {
        let policy = Policy {
            max_entries: 3,
            ..Default::default()
        };
        let mut h = History::new();
        for i in 0..5 {
            assert!(
                h.push(app(&format!("C:\\a{i}.exe"), &format!("w{i}")), &policy)
                    .is_some()
            );
        }
        assert_eq!(h.len(), 3);
        let titles: Vec<&str> = h.entries().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["w4", "w3", "w2"]);
        let latest = h.pop_latest().expect("latest");
        assert_eq!(latest.title, "w4");
        let id = h.entries().nth(1).map(|e| e.id).expect("id");
        assert_eq!(h.take(id).map(|e| e.title), Some("w2".into()));
        assert_eq!(h.take(9999), None);
        h.restore(latest, &policy);
        assert_eq!(h.entries().next().map(|e| e.title.as_str()), Some("w4"));
        h.clear();
        assert!(h.is_empty());
    }

    #[test]
    fn policy_filters() {
        let mut p = Policy::default();
        assert_eq!(p.check(&app("C:\\x\\notepad.exe", "n")), Ok(()));
        assert_eq!(p.check(&folder("C:\\Users")), Ok(()));

        let mut short = app("C:\\x\\a.exe", "splash");
        short.lifetime_ms = 300;
        assert_eq!(p.check(&short), Err(Skip::TooShort));

        let mut start = app(
            "C:\\Windows\\SystemApps\\x\\StartMenuExperienceHost.exe",
            "s",
        );
        start.class_name = "Windows.UI.Core.CoreWindow".into();
        assert_eq!(p.check(&start), Err(Skip::System));
        let mut taskbar = app("C:\\Windows\\explorer.exe", "");
        taskbar.class_name = "Shell_TrayWnd".into();
        assert_eq!(p.check(&taskbar), Err(Skip::System));
        assert_eq!(
            p.check(&app(
                "C:\\Windows\\System32\\ApplicationFrameHost.exe",
                "Calc"
            )),
            Err(Skip::System)
        );

        let mut no_folder = folder("x");
        no_folder.folder = None;
        assert_eq!(p.check(&no_folder), Err(Skip::NoWayBack));

        p.excluded_apps = vec!["notepad".into()];
        assert_eq!(
            p.check(&app("C:\\x\\Notepad.exe", "n")),
            Err(Skip::Excluded)
        );

        p.include_apps = false;
        assert_eq!(p.check(&app("C:\\x\\b.exe", "b")), Err(Skip::AppsOff));
        p.include_explorer = false;
        assert_eq!(p.check(&folder("C:\\")), Err(Skip::ExplorerOff));

        let p = Policy::default();
        assert_eq!(
            p.check(&app("C:\\Program Files\\WindowsApps\\Pkg\\app.exe", "x")),
            Err(Skip::NoWayBack),
            "packaged app without an AppUserModelID"
        );
        let mut packaged = app("C:\\Program Files\\WindowsApps\\Pkg\\app.exe", "x");
        packaged.app_id = Some("Pkg!App".into());
        assert_eq!(p.check(&packaged), Ok(()));
    }

    #[test]
    fn same_folder_twice_keeps_one() {
        let p = Policy::default();
        let mut h = History::new();
        h.push(folder("C:\\a"), &p);
        h.push(folder("C:\\a"), &p);
        h.push(folder("C:\\b"), &p);
        assert_eq!(h.len(), 2);
    }

    #[test]
    fn apply_changed_policy() {
        let mut h = History::new();
        let p = Policy::default();
        h.push(folder("C:\\a"), &p);
        h.push(app("C:\\x\\a.exe", "a"), &p);
        h.apply(&Policy {
            include_explorer: false,
            ..Default::default()
        });
        assert_eq!(h.len(), 1);
        assert_eq!(h.entries().next().map(|e| e.title.as_str()), Some("a"));
    }

    #[test]
    fn plans() {
        assert_eq!(
            plan(&folder("C:\\Users\\me")),
            Some(LaunchPlan::OpenFolder {
                folder: "C:\\Users\\me".into()
            })
        );
        assert_eq!(
            plan(&app("C:\\x\\notepad.exe", "n")),
            Some(LaunchPlan::Process {
                exe: "C:\\x\\notepad.exe".into(),
                args: "C:\\notes\\a b.txt".into(),
                elevated: false,
            })
        );
        let mut elevated = app("C:\\x\\regedit.exe", "r");
        elevated.elevated = true;
        elevated.command_line = None;
        assert_eq!(
            plan(&elevated),
            Some(LaunchPlan::Process {
                exe: "C:\\x\\regedit.exe".into(),
                args: String::new(),
                elevated: true,
            })
        );
        let mut packaged = app("C:\\Program Files\\WindowsApps\\P\\n.exe", "n");
        packaged.app_id = Some("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App".into());
        assert_eq!(
            plan(&packaged),
            Some(LaunchPlan::Packaged {
                app_id: "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App".into()
            })
        );
        assert_eq!(plan(&app("", "x")), None);
    }

    #[test]
    fn command_line_split() {
        assert_eq!(
            split_command_line(r#""C:\Program Files\App\app.exe" --a "b c""#),
            (r"C:\Program Files\App\app.exe", r#"--a "b c""#)
        );
        assert_eq!(
            split_command_line("notepad.exe  x.txt "),
            ("notepad.exe", "x.txt")
        );
        assert_eq!(split_command_line("app.exe"), ("app.exe", ""));
        assert_eq!(split_command_line(r#""unterminated"#), ("unterminated", ""));
        assert_eq!(split_command_line(""), ("", ""));
        assert_eq!(split_command_line("  a\tb"), ("a", "b"));
    }

    #[test]
    fn restore_rect_keeps_or_recentres() {
        let monitors = [Rect::new(0, 0, 1920, 1040), Rect::new(1920, 0, 1280, 984)];
        let r = Rect::new(2000, 100, 800, 600);
        assert_eq!(restore_rect(r, &monitors), r, "still on the second monitor");
        // The second monitor was unplugged: centred on the primary one.
        let moved = restore_rect(r, &monitors[..1]);
        assert_eq!(moved, Rect::new(560, 220, 800, 600));
        // Bigger than the monitor: clamped.
        let huge = restore_rect(Rect::new(5000, 5000, 4000, 3000), &monitors[..1]);
        assert_eq!(huge, Rect::new(0, 0, 1920, 1040));
        // Title bar barely visible is not enough.
        let edge = restore_rect(Rect::new(1915, -30, 800, 600), &monitors[..1]);
        assert_ne!(edge.x, 1915);
        assert_eq!(restore_rect(r, &[]), r);
    }

    #[test]
    fn labels() {
        assert_eq!(
            app("C:\\x\\Notepad.exe", "a.txt").label(80),
            "a.txt — notepad.exe"
        );
        assert_eq!(folder("C:\\Docs").label(80), "Docs");
        let mut untitled = folder("C:\\Docs");
        untitled.title.clear();
        assert_eq!(untitled.label(80), "C:\\Docs");
        assert_eq!(app("C:\\x\\a.exe", "").label(80), "a.exe");
        let long = app("C:\\x\\a.exe", &"x".repeat(100));
        assert_eq!(long.label(10).chars().count(), 10);
        assert!(long.label(10).ends_with('…'));
    }
}
