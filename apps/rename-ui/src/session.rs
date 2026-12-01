//! State of one rename window: the selection, the listed items, preview,
//! apply, undo and the remembered options/history. No Tauri types here, so
//! it is unit-tested directly.
//!
//! PowerToys reference: `src/modules/powerrename/PowerRenameUILib/`
//! (`MainWindow`: preview list, "show only renamed items" filter, MRU
//! search/replace lists in `lib/MRUListHandler.cpp`, last-used options in
//! `lib/Settings.cpp`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use anyhow::Context;
use samtix_core::settings::{SettingsStore, Theme, write_json_atomic};
use samtix_module_rename::files::{self, MAX_DEPTH, MAX_ITEMS, NameCache, Scan};
use samtix_module_rename::{ID, JOURNAL_FILE, UI_STATE_FILE, default_settings};
use samtix_rename_core::{
    Item, Journal, Limits, Options, Outcome, Preview, RenameOp, Status, preview,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Remembered between runs (`rename-ui.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiState {
    pub options: Options,
    pub search_history: Vec<String>,
    pub replace_history: Vec<String>,
}

/// Module settings the window honours (edited in the settings app).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Prefs {
    pub remember_last: bool,
    pub max_history: usize,
    /// Dropping files and folders on the window adds them.
    pub drag_drop: bool,
    /// Ctrl+V and the "Paste" button add what the clipboard holds.
    pub paste: bool,
    /// "Subfolder levels" a new rename starts with (0 = all).
    pub subfolder_levels: u32,
    /// The "Create folders" button (Quick Folders is on).
    pub quick_folders: bool,
}

impl Prefs {
    fn from_settings(v: &Value) -> Self {
        let flag = |key: &str| v.get(key).and_then(Value::as_bool).unwrap_or(true);
        Self {
            remember_last: flag("remember_last"),
            max_history: v
                .get("max_history")
                .and_then(Value::as_u64)
                .map_or(20, |n| usize::try_from(n.min(100)).unwrap_or(20)),
            drag_drop: flag("drag_drop"),
            paste: flag("paste"),
            subfolder_levels: v
                .get("subfolder_levels")
                .and_then(Value::as_u64)
                .map_or(0, |n| {
                    u32::try_from(n.min(u64::from(MAX_DEPTH))).unwrap_or(0)
                }),
            quick_folders: flag("quick_folders"),
        }
    }

    /// Options of a fresh rename (nothing remembered).
    fn default_options(self) -> Options {
        Options {
            subfolder_levels: self.subfolder_levels,
            ..Options::default()
        }
    }
}

/// Answer to adding paths (dialog, drop, paste).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AddResult {
    pub items: Vec<ItemRow>,
    /// Paths that were offered (for "nothing to paste").
    pub found: usize,
    /// Items newly listed.
    pub added: usize,
    /// The list reached [`MAX_ITEMS`] and some items were left out.
    pub truncated: bool,
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemRow {
    pub name: String,
    pub parent: String,
    pub is_dir: bool,
    pub depth: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreviewResult {
    pub rows: Vec<Preview>,
    /// Invalid regular expression, etc.
    pub error: Option<String>,
    /// Items that will be renamed.
    pub renamable: usize,
    pub conflicts: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FailedRow {
    pub name: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunResult {
    pub renamed: usize,
    pub failed: Vec<FailedRow>,
    pub can_undo: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Startup {
    pub language: String,
    pub theme: Theme,
    pub prefs: Prefs,
    pub ui: UiState,
    pub can_undo: bool,
    pub items: Vec<ItemRow>,
}

pub struct Session {
    config_dir: PathBuf,
    selection: Vec<PathBuf>,
    items: Vec<Item>,
    names: NameCache,
}

fn dedupe_key(p: &Path) -> String {
    let s = p.to_string_lossy();
    if Limits::native().case_insensitive {
        s.to_lowercase()
    } else {
        s.into_owned()
    }
}

/// Where `path` is after `ops` ran (follows renamed parents too).
fn remap(path: &Path, ops: &[RenameOp]) -> PathBuf {
    let mut p = path.to_path_buf();
    for op in ops {
        let from = op.parent.join(&op.from);
        if p == from {
            p = op.parent.join(&op.to);
        } else if let Ok(rest) = p.strip_prefix(&from) {
            p = op.parent.join(&op.to).join(rest);
        }
    }
    p
}

fn push_history(list: &mut Vec<String>, entry: &str, max: usize) {
    if entry.is_empty() {
        return;
    }
    list.retain(|e| e != entry);
    list.insert(0, entry.to_owned());
    list.truncate(max);
}

impl Session {
    pub fn new(config_dir: PathBuf, selection: Vec<PathBuf>) -> Self {
        let mut s = Self {
            config_dir,
            selection: Vec::new(),
            items: Vec::new(),
            names: NameCache::default(),
        };
        s.add_paths(selection);
        s
    }

    fn store(&self) -> SettingsStore {
        SettingsStore::new(&self.config_dir)
    }

    pub fn prefs(&self) -> Prefs {
        let d = default_settings();
        Prefs::from_settings(&self.store().load_module(ID, &d, &[]).unwrap_or(d))
    }

    fn journal_path(&self) -> PathBuf {
        self.config_dir.join(JOURNAL_FILE)
    }

    fn ui_path(&self) -> PathBuf {
        self.config_dir.join(UI_STATE_FILE)
    }

    pub fn startup(&self) -> Startup {
        let general = self.store().load_general().unwrap_or_default();
        let prefs = self.prefs();
        Startup {
            language: general.language,
            theme: general.theme,
            prefs,
            ui: self.load_ui(prefs),
            can_undo: self.can_undo(),
            items: self.rows(),
        }
    }

    pub fn can_undo(&self) -> bool {
        matches!(files::load_journal(&self.journal_path()), Ok(Some(_)))
    }

    /// The paths in `paths` that are not selected yet (each once).
    pub fn fresh_paths(&self, paths: Vec<PathBuf>) -> Vec<PathBuf> {
        let mut known: HashSet<String> = self.selection.iter().map(|p| dedupe_key(p)).collect();
        paths
            .into_iter()
            .filter(|p| known.insert(dedupe_key(p)))
            .collect()
    }

    /// How many more items the list may hold.
    pub fn room(&self) -> usize {
        MAX_ITEMS.saturating_sub(self.items.len())
    }

    /// Add what [`files::scan_limited`] found for `fresh` (from
    /// [`Self::fresh_paths`]). The scan runs without the session lock, so
    /// paths and items another add listed meanwhile are skipped here.
    /// Returns the number of new items and whether the limit cut the list.
    pub fn merge(&mut self, fresh: Vec<PathBuf>, scan: Scan) -> (usize, bool) {
        let fresh = self.fresh_paths(fresh);
        if fresh.is_empty() {
            return (0, false);
        }
        let listed: HashSet<PathBuf> = self.items.iter().map(Item::path).collect();
        let room = self.room();
        let mut new_items: Vec<Item> = scan
            .items
            .into_iter()
            .filter(|i| !listed.contains(&i.path()))
            .collect();
        let truncated = scan.truncated || new_items.len() > room;
        new_items.truncate(room);
        self.selection.extend(fresh);
        let added = new_items.len();
        self.items.extend(new_items);
        (added, truncated)
    }

    /// Add paths (from the command line or another Explorer launch),
    /// scanning while the session is borrowed. Returns whether anything new
    /// was listed.
    pub fn add_paths(&mut self, paths: Vec<PathBuf>) -> bool {
        let fresh = self.fresh_paths(paths);
        if fresh.is_empty() {
            return false;
        }
        let scan = files::scan_limited(&fresh, self.room());
        self.merge(fresh, scan).0 > 0
    }

    pub fn rows(&self) -> Vec<ItemRow> {
        self.items
            .iter()
            .map(|i| ItemRow {
                name: i.name.clone(),
                parent: i.parent.to_string_lossy().into_owned(),
                is_dir: i.is_dir,
                depth: i.depth,
            })
            .collect()
    }

    fn set_unchecked(&mut self, unchecked: &[u32]) {
        let off: HashSet<u32> = unchecked.iter().copied().collect();
        for (i, item) in self.items.iter_mut().enumerate() {
            item.selected = u32::try_from(i).map_or(true, |i| !off.contains(&i));
        }
    }

    fn compute(&mut self, opts: &Options) -> Result<Vec<Preview>, String> {
        let names = &mut self.names;
        preview(&self.items, opts, &Limits::native(), |p| names.exists(p))
            .map_err(|e| e.to_string())
    }

    pub fn preview(&mut self, opts: &Options, unchecked: &[u32]) -> PreviewResult {
        self.set_unchecked(unchecked);
        match self.compute(opts) {
            Ok(rows) => PreviewResult {
                renamable: rows.iter().filter(|r| r.status == Status::Rename).count(),
                conflicts: rows.iter().filter(|r| r.status == Status::Conflict).count(),
                rows,
                error: None,
            },
            Err(e) => PreviewResult {
                rows: Vec::new(),
                error: Some(e),
                renamable: 0,
                conflicts: 0,
            },
        }
    }

    fn result(&self, out: &Outcome) -> RunResult {
        RunResult {
            renamed: out.done.len(),
            failed: out
                .failed
                .iter()
                .map(|f| FailedRow {
                    name: f.op.from.clone(),
                    error: f.error.clone(),
                })
                .collect(),
            can_undo: self.can_undo(),
        }
    }

    /// Re-list everything after the names changed on disk.
    fn relist(&mut self, ops: &[RenameOp]) {
        let selection: Vec<PathBuf> = self.selection.iter().map(|p| remap(p, ops)).collect();
        self.selection.clear();
        self.items.clear();
        self.names.clear();
        self.add_paths(selection);
    }

    /// Rename, save the undo journal and the history, re-list.
    pub fn apply(&mut self, opts: &Options, unchecked: &[u32]) -> anyhow::Result<RunResult> {
        self.set_unchecked(unchecked);
        self.names.clear(); // fresh view of the disk right before renaming
        let rows = self.compute(opts).map_err(anyhow::Error::msg)?;
        let out = files::apply(&self.items, &rows);
        if !out.done.is_empty() {
            files::save_journal(&self.journal_path(), &Journal::new(out.done.clone()))
                .context("saving the undo journal")?;
        }
        self.remember(opts, true);
        self.relist(&out.done);
        Ok(self.result(&out))
    }

    pub fn undo(&mut self) -> anyhow::Result<RunResult> {
        let out = files::undo(&self.journal_path())
            .context("undo")?
            .unwrap_or_default();
        self.relist(&out.done);
        Ok(self.result(&out))
    }

    fn load_ui(&self, prefs: Prefs) -> UiState {
        let mut ui: UiState = std::fs::read(self.ui_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        if !prefs.remember_last || !self.ui_path().exists() {
            ui.options = prefs.default_options();
        }
        ui.search_history.truncate(prefs.max_history);
        ui.replace_history.truncate(prefs.max_history);
        ui
    }

    /// Save the options (when "remember the last options" is on) and, after
    /// a rename, the search/replace history.
    pub fn remember(&self, opts: &Options, add_history: bool) {
        let prefs = self.prefs();
        let mut ui = self.load_ui(prefs);
        ui.options = if prefs.remember_last {
            opts.clone()
        } else {
            prefs.default_options()
        };
        if add_history {
            push_history(&mut ui.search_history, &opts.search, prefs.max_history);
            push_history(&mut ui.replace_history, &opts.replace, prefs.max_history);
        }
        let saved = serde_json::to_value(&ui)
            .map_err(anyhow::Error::from)
            .and_then(|v| write_json_atomic(&self.ui_path(), &v).map_err(anyhow::Error::from));
        if let Err(e) = saved {
            tracing::warn!("rename: could not save options: {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let t = tempfile::tempdir().expect("tempdir");
        let cfg = t.path().join("cfg");
        let data = t.path().join("data");
        fs::create_dir_all(data.join("Sub")).expect("mkdir");
        fs::write(data.join("a 1.txt"), "a").expect("write");
        fs::write(data.join("b 2.txt"), "b").expect("write");
        fs::write(data.join("Sub").join("c 3.txt"), "c").expect("write");
        (t, cfg, data)
    }

    fn opts(search: &str, replace: &str) -> Options {
        Options {
            search: search.into(),
            replace: replace.into(),
            match_all: true,
            ..Options::default()
        }
    }

    #[test]
    fn forwarded_paths_are_merged_once() {
        let (_t, cfg, data) = setup();
        let mut s = Session::new(cfg, vec![data.join("a 1.txt")]);
        assert_eq!(s.rows().len(), 1);
        assert!(s.add_paths(vec![data.join("b 2.txt"), data.join("a 1.txt")]));
        assert!(!s.add_paths(vec![data.join("b 2.txt")]));
        assert_eq!(s.rows().len(), 2);
        // A folder brings its content.
        assert!(s.add_paths(vec![data.join("Sub")]));
        assert_eq!(s.rows().len(), 4);
    }

    #[test]
    fn preview_apply_undo_and_history() {
        let (_t, cfg, data) = setup();
        let mut s = Session::new(cfg.clone(), vec![data.clone()]);
        // data, Sub, c 3.txt, a 1.txt, b 2.txt (sorted, folders inline)
        assert_eq!(s.rows().len(), 5);
        assert!(!s.can_undo());

        let o = opts(" ", "_");
        let p = s.preview(&o, &[]);
        assert_eq!(p.error, None);
        assert_eq!(p.renamable, 3);
        // Untick one row.
        let a_idx = s
            .rows()
            .iter()
            .position(|r| r.name == "a 1.txt")
            .expect("row");
        let p = s.preview(&o, &[u32::try_from(a_idx).expect("idx")]);
        assert_eq!(p.renamable, 2);
        assert_eq!(p.rows[a_idx].status, Status::Unchecked);

        let r = s.apply(&o, &[]).expect("apply");
        assert_eq!(r.renamed, 3);
        assert!(r.failed.is_empty());
        assert!(r.can_undo);
        assert!(data.join("Sub").join("c_3.txt").exists());
        let names: Vec<String> = s.rows().into_iter().map(|r| r.name).collect();
        assert!(names.contains(&"a_1.txt".to_owned()), "{names:?}");

        let ui: UiState =
            serde_json::from_slice(&fs::read(cfg.join(UI_STATE_FILE)).expect("ui file"))
                .expect("ui json");
        assert_eq!(ui.search_history, [" "]);
        assert_eq!(ui.options.replace, "_");

        let r = s.undo().expect("undo");
        assert_eq!(r.renamed, 3);
        assert!(!r.can_undo);
        assert!(data.join("Sub").join("c 3.txt").exists());
        assert!(data.join("a 1.txt").exists());
        assert!(s.rows().iter().any(|r| r.name == "b 2.txt"));
    }

    #[test]
    fn renamed_selected_folder_is_followed() {
        let (_t, cfg, data) = setup();
        let mut s = Session::new(cfg, vec![data.join("Sub")]);
        let r = s.apply(&opts("Sub", "Folder"), &[]).expect("apply");
        assert_eq!(r.renamed, 1);
        let rows = s.rows();
        assert_eq!(rows[0].name, "Folder");
        assert_eq!(rows[1].name, "c 3.txt");
    }

    #[test]
    fn bad_regex_reports_error() {
        let (_t, cfg, data) = setup();
        let mut s = Session::new(cfg, vec![data]);
        let o = Options {
            use_regex: true,
            ..opts("(", "x")
        };
        let p = s.preview(&o, &[]);
        assert!(p.error.is_some());
        assert!(s.apply(&o, &[]).is_err());
    }

    #[test]
    fn history_is_capped_and_deduped() {
        let mut h = vec!["b".to_owned(), "a".to_owned()];
        push_history(&mut h, "a", 2);
        assert_eq!(h, ["a", "b"]);
        push_history(&mut h, "c", 2);
        assert_eq!(h, ["c", "a"]);
        push_history(&mut h, "", 2);
        assert_eq!(h, ["c", "a"]);
    }

    #[test]
    fn prefs_parse() {
        let p =
            Prefs::from_settings(&serde_json::json!({"remember_last": false, "max_history": 500}));
        assert!(!p.remember_last);
        assert_eq!(p.max_history, 100);
        // New switches default to on, levels to "all".
        assert!(p.drag_drop && p.paste);
        assert_eq!(p.subfolder_levels, 0);
        let p = Prefs::from_settings(&serde_json::json!({
            "drag_drop": false, "paste": false, "subfolder_levels": 9999
        }));
        assert!(!p.drag_drop && !p.paste);
        assert_eq!(p.subfolder_levels, MAX_DEPTH);
        assert_eq!(
            Prefs::from_settings(&default_settings()),
            Prefs {
                remember_last: true,
                max_history: 20,
                drag_drop: true,
                paste: true,
                subfolder_levels: 0,
                quick_folders: true
            }
        );
    }

    #[test]
    fn default_levels_apply_to_fresh_options() {
        let (_t, cfg, data) = setup();
        fs::create_dir_all(&cfg).expect("mkdir");
        let mut settings = default_settings();
        settings["subfolder_levels"] = 2.into();
        SettingsStore::new(&cfg)
            .save_module(ID, &settings, 1)
            .expect("save settings");
        let s = Session::new(cfg.clone(), vec![data]);
        // Nothing remembered yet: the default from the settings window.
        assert_eq!(s.startup().ui.options.subfolder_levels, 2);
        // Once options are remembered, they win.
        let o = Options {
            subfolder_levels: 1,
            ..Options::default()
        };
        s.remember(&o, false);
        assert_eq!(s.startup().ui.options.subfolder_levels, 1);
    }

    #[test]
    fn merge_after_unlocked_scan() {
        let (_t, cfg, data) = setup();
        let mut s = Session::new(cfg, vec![data.join("a 1.txt")]);
        let fresh = s.fresh_paths(vec![data.join("Sub"), data.join("a 1.txt")]);
        assert_eq!(fresh, [data.join("Sub")]);
        let scan = files::scan_limited(&fresh, s.room());
        // Another add listed the same folder meanwhile: merged once.
        assert!(s.add_paths(vec![data.join("Sub")]));
        assert_eq!(s.merge(fresh, scan), (0, false));
        assert_eq!(s.rows().len(), 3);
        // A cut scan is reported.
        let fresh = s.fresh_paths(vec![data.clone()]);
        let scan = files::scan_limited(&fresh, 1);
        assert!(scan.truncated);
        assert_eq!(s.merge(fresh, scan), (1, true));
    }

    #[test]
    fn remap_follows_parents() {
        let ops = vec![
            RenameOp::new("C:/r/dir", "f", "g"),
            RenameOp::new("C:/r", "dir", "new"),
        ];
        assert_eq!(
            remap(Path::new("C:/r/dir/f"), &ops),
            PathBuf::from("C:/r/new/g")
        );
        assert_eq!(
            remap(Path::new("C:/r/dir"), &ops),
            PathBuf::from("C:/r/new")
        );
        assert_eq!(
            remap(Path::new("C:/r/other"), &ops),
            PathBuf::from("C:/r/other")
        );
    }
}
