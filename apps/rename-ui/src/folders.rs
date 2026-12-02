//! Quick Folders, file-system side: preview against the target folder,
//! create, undo, and copy the folder structure of an existing folder. The
//! text parsing and name checks are `samtix_rename_core::folders` (pure).
//! No Tauri types here, so it is unit-tested directly.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::Context;
use samtix_core::settings::{MODULE_VERSION, SettingsStore, write_json_atomic};
use samtix_module_rename::files::MAX_DEPTH;
use samtix_module_rename::{ID, default_settings};
use samtix_rename_core::Limits;
use samtix_rename_core::folders::{
    self, FolderError, FolderPath, MAX_FOLDERS, ParseOptions, Problem,
};
use samtix_rename_core::validate::utf16_len;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What the last "Create" made, for one-click undo.
pub const UNDO_FILE: &str = "quick-folders-undo.json";

/// Most saved templates, and the longest template text kept.
const MAX_TEMPLATES: usize = 100;
const MAX_TEMPLATE_CHARS: usize = 100_000;

/// Quick Folders switches from the rename settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct QfPrefs {
    pub enabled: bool,
    pub series: bool,
    pub templates: bool,
    pub paste: bool,
    pub copy_structure: bool,
    pub open_after: bool,
}

impl QfPrefs {
    pub fn from_settings(v: &Value) -> Self {
        let flag = |key: &str| v.get(key).and_then(Value::as_bool).unwrap_or(true);
        Self {
            enabled: flag("quick_folders"),
            series: flag("folders_series"),
            templates: flag("folders_templates"),
            paste: flag("folders_paste"),
            copy_structure: flag("folders_copy_structure"),
            open_after: flag("folders_open_after"),
        }
    }
}

/// A saved template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    pub name: String,
    pub text: String,
}

/// Saved templates from the settings (bad entries are skipped).
pub fn templates_from(v: &Value) -> Vec<Template> {
    v.get("folder_templates")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|t| serde_json::from_value::<Template>(t.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Trimmed names, no empty or duplicate names, capped sizes.
pub fn clean_templates(list: Vec<Template>) -> Vec<Template> {
    let mut seen = HashSet::new();
    list.into_iter()
        .filter_map(|t| {
            let name = t.name.trim().to_owned();
            let text: String = t.text.chars().take(MAX_TEMPLATE_CHARS).collect();
            (!name.is_empty() && seen.insert(name.to_lowercase()))
                .then_some(Template { name, text })
        })
        .take(MAX_TEMPLATES)
        .collect()
}

fn module_settings(config_dir: &Path) -> Value {
    let d = default_settings();
    SettingsStore::new(config_dir)
        .load_module(ID, &d, &[])
        .unwrap_or(d)
}

pub fn prefs(config_dir: &Path) -> QfPrefs {
    QfPrefs::from_settings(&module_settings(config_dir))
}

pub fn templates(config_dir: &Path) -> Vec<Template> {
    templates_from(&module_settings(config_dir))
}

/// Store the templates in the rename settings (other keys are kept).
pub fn save_templates(config_dir: &Path, list: Vec<Template>) -> anyhow::Result<Vec<Template>> {
    let list = clean_templates(list);
    let mut settings = module_settings(config_dir);
    settings["folder_templates"] = serde_json::to_value(&list)?;
    SettingsStore::new(config_dir)
        .save_module(ID, &settings, MODULE_VERSION)
        .context("saving the templates")?;
    Ok(list)
}

// ---------------------------------------------------------------------------
// Preview

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowStatus {
    Create,
    Exists,
    Invalid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderRow {
    pub name: String,
    /// 0 = directly in the target folder.
    pub depth: u32,
    /// Relative path, `\`-separated.
    pub path: String,
    pub status: RowStatus,
    pub problem: Option<Problem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
pub struct FolderPreview {
    pub rows: Vec<FolderRow>,
    pub create: usize,
    pub exists: usize,
    pub invalid: usize,
    pub error: Option<FolderError>,
    /// The target folder exists.
    pub target_ok: bool,
}

fn rel_path(f: &FolderPath) -> PathBuf {
    f.iter().collect()
}

fn target_len(target: &Path) -> usize {
    utf16_len(target.to_string_lossy().trim_end_matches(['\\', '/']))
}

/// What creating `text` in `target` would do.
pub fn preview(target: &Path, text: &str, opts: ParseOptions) -> FolderPreview {
    let parsed = match folders::parse(text, opts) {
        Ok(p) => p,
        Err(e) => {
            return FolderPreview {
                error: Some(e),
                target_ok: target.is_dir(),
                ..FolderPreview::default()
            };
        }
    };
    let target_ok = target.is_dir();
    let tlen = target_len(target);
    let limits = Limits::native();
    let mut blocked: HashSet<FolderPath> = HashSet::new();
    let mut out = FolderPreview {
        target_ok,
        ..FolderPreview::default()
    };
    for f in parsed {
        let parent_blocked = f.len() > 1 && blocked.contains(&f[..f.len() - 1]);
        let mut problem = if parent_blocked {
            Some(Problem::ParentInvalid)
        } else {
            folders::check_folder(&f, tlen, &limits)
        };
        let mut status = if problem.is_some() {
            RowStatus::Invalid
        } else {
            RowStatus::Create
        };
        if status == RowStatus::Create && target_ok {
            match fs::metadata(target.join(rel_path(&f))) {
                Ok(m) if m.is_dir() => status = RowStatus::Exists,
                Ok(_) => {
                    status = RowStatus::Invalid;
                    problem = Some(Problem::FileExists);
                }
                Err(_) => {}
            }
        }
        match status {
            RowStatus::Create => out.create += 1,
            RowStatus::Exists => out.exists += 1,
            RowStatus::Invalid => {
                out.invalid += 1;
                blocked.insert(f.clone());
            }
        }
        out.rows.push(FolderRow {
            name: f.last().cloned().unwrap_or_default(),
            depth: u32::try_from(f.len().saturating_sub(1)).unwrap_or(u32::MAX),
            path: f.join("\\"),
            status,
            problem,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Create and undo

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FailedFolder {
    pub path: String,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreateResult {
    pub created: usize,
    pub failed: Vec<FailedFolder>,
    pub can_undo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UndoResult {
    pub removed: usize,
    /// Folders left in place (no longer empty, or locked).
    pub kept: usize,
    pub can_undo: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Journal {
    /// Created folders, parents first.
    created: Vec<PathBuf>,
}

fn journal_path(config_dir: &Path) -> PathBuf {
    config_dir.join(UNDO_FILE)
}

pub fn can_undo(config_dir: &Path) -> bool {
    load_journal(config_dir).is_some_and(|j| !j.created.is_empty())
}

fn load_journal(config_dir: &Path) -> Option<Journal> {
    let bytes = fs::read(journal_path(config_dir)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Create the folders `text` describes in `target`. Existing folders are
/// left alone; invalid names are skipped (the preview shows why).
pub fn create(
    config_dir: &Path,
    target: &Path,
    text: &str,
    opts: ParseOptions,
) -> anyhow::Result<CreateResult> {
    anyhow::ensure!(target.is_dir(), "{} is not a folder", target.display());
    let plan = preview(target, text, opts);
    if let Some(e) = plan.error {
        anyhow::bail!("{e}");
    }
    let mut created = Vec::new();
    let mut failed = Vec::new();
    let mut gone: HashSet<String> = HashSet::new();
    for row in plan.rows.iter().filter(|r| r.status == RowStatus::Create) {
        // Skip children of a folder that could not be made.
        if let Some((parent, _)) = row.path.rsplit_once('\\')
            && gone.contains(parent)
        {
            gone.insert(row.path.clone());
            continue;
        }
        let path = target.join(&row.path);
        match fs::create_dir(&path) {
            Ok(()) => created.push(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && path.is_dir() => {}
            Err(e) => {
                gone.insert(row.path.clone());
                failed.push(FailedFolder {
                    path: row.path.clone(),
                    error: e.to_string(),
                });
            }
        }
    }
    if !created.is_empty() {
        let j = Journal {
            created: created.clone(),
        };
        write_json_atomic(&journal_path(config_dir), &serde_json::to_value(&j)?)
            .context("saving the undo list")?;
    }
    Ok(CreateResult {
        created: created.len(),
        failed,
        can_undo: can_undo(config_dir),
    })
}

/// Remove the folders the last "Create" made, deepest first, but only those
/// that are still empty.
pub fn undo(config_dir: &Path) -> anyhow::Result<UndoResult> {
    let Some(j) = load_journal(config_dir) else {
        return Ok(UndoResult {
            removed: 0,
            kept: 0,
            can_undo: false,
        });
    };
    let (mut removed, mut kept) = (0, 0);
    for path in j.created.iter().rev() {
        match fs::remove_dir(path) {
            Ok(()) => removed += 1,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(_) => kept += 1,
        }
    }
    match fs::remove_file(journal_path(config_dir)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(e).context("removing the undo list");
        }
        _ => {}
    }
    Ok(UndoResult {
        removed,
        kept,
        can_undo: false,
    })
}

// ---------------------------------------------------------------------------
// Copy a structure

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Structure {
    pub text: String,
    pub count: usize,
    /// More folders existed than [`MAX_FOLDERS`].
    pub truncated: bool,
}

/// The folders (not files) inside `source`, as editor text.
pub fn structure(source: &Path) -> anyhow::Result<Structure> {
    anyhow::ensure!(source.is_dir(), "{} is not a folder", source.display());
    let mut out: Vec<FolderPath> = Vec::new();
    let mut truncated = false;
    walk_dirs(source, &mut Vec::new(), 1, &mut out, &mut truncated);
    Ok(Structure {
        text: folders::to_text(&out),
        count: out.len(),
        truncated,
    })
}

fn walk_dirs(
    dir: &Path,
    prefix: &mut FolderPath,
    depth: u32,
    out: &mut Vec<FolderPath>,
    truncated: &mut bool,
) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut subdirs: Vec<(String, PathBuf)> = rd
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()))
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    subdirs.sort_by_key(|(n, _)| n.to_lowercase());
    for (name, path) in subdirs {
        if out.len() >= MAX_FOLDERS {
            *truncated = true;
            return;
        }
        prefix.push(name);
        out.push(prefix.clone());
        walk_dirs(&path, prefix, depth + 1, out, truncated);
        prefix.pop();
    }
}

/// A folder path from the command line. Explorer passes `"C:\"` for a drive
/// root, which arrives as `C:"` (the backslash escapes the quote).
pub fn clean_target(raw: &str) -> PathBuf {
    let t = raw.trim().trim_end_matches('"');
    if t.len() == 2 && t.ends_with(':') {
        PathBuf::from(format!("{t}\\"))
    } else {
        PathBuf::from(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> ParseOptions {
        ParseOptions::default()
    }

    #[cfg(windows)] // Windows path rules: '\' separator, '?' invalid.
    #[test]
    fn preview_marks_existing_and_invalid() {
        let t = tempfile::tempdir().expect("tempdir");
        let target = t.path().join("target");
        fs::create_dir_all(target.join("مشروع").join("صور")).expect("mkdir");
        fs::write(target.join("file"), "x").expect("write");
        let text = "مشروع\n  صور\n    2026\n  فيديو\nfile\n  inside\nbad?\n  child\n";
        let p = preview(&target, text, opts());
        assert!(p.target_ok);
        let st: Vec<(&str, RowStatus, Option<Problem>)> = p
            .rows
            .iter()
            .map(|r| (r.path.as_str(), r.status, r.problem))
            .collect();
        use RowStatus::*;
        assert_eq!(
            st,
            [
                ("مشروع", Exists, None),
                ("مشروع\\صور", Exists, None),
                ("مشروع\\صور\\2026", Create, None),
                ("مشروع\\فيديو", Create, None),
                ("file", Invalid, Some(Problem::FileExists)),
                ("file\\inside", Invalid, Some(Problem::ParentInvalid)),
                ("bad?", Invalid, Some(Problem::InvalidChar)),
                ("bad?\\child", Invalid, Some(Problem::ParentInvalid)),
            ]
        );
        assert_eq!((p.create, p.exists, p.invalid), (2, 2, 4));
        assert_eq!(p.rows[2].depth, 2);
    }

    #[cfg(windows)] // Windows path rules: '\' separator, '?' invalid.
    #[test]
    fn create_and_undo_only_empty_folders() {
        let t = tempfile::tempdir().expect("tempdir");
        let cfg = t.path().join("cfg");
        fs::create_dir_all(&cfg).expect("mkdir");
        let target = t.path().join("target");
        fs::create_dir_all(target.join("Existing")).expect("mkdir");
        let text = "Existing\n  New {1..2}\nفصل {01..03}/صور\n";
        let r = create(&cfg, &target, text, opts()).expect("create");
        assert_eq!(r.created, 2 + 3 + 3);
        assert!(r.failed.is_empty());
        assert!(r.can_undo);
        assert!(target.join("فصل 02").join("صور").is_dir());
        assert!(target.join("Existing").join("New 2").is_dir());

        // Creating again changes nothing.
        let again = preview(&target, text, opts());
        assert_eq!(again.create, 0);

        // A user file inside one created folder keeps it (and its parent).
        fs::write(target.join("فصل 01").join("صور").join("keep.txt"), "x").expect("write");
        let u = undo(&cfg).expect("undo");
        assert_eq!(u.kept, 2);
        assert_eq!(u.removed, 6);
        assert!(!u.can_undo && !can_undo(&cfg));
        assert!(target.join("Existing").is_dir(), "existing folders stay");
        assert!(!target.join("Existing").join("New 1").exists());
        assert!(!target.join("فصل 02").exists());
        assert!(target.join("فصل 01").join("صور").join("keep.txt").exists());
        assert_eq!(undo(&cfg).expect("undo").removed, 0);
    }

    #[test]
    fn create_refuses_missing_target_and_too_many() {
        let t = tempfile::tempdir().expect("tempdir");
        assert!(create(t.path(), &t.path().join("nope"), "a", opts()).is_err());
        assert!(create(t.path(), t.path(), "{1..20000}", opts()).is_err());
        let p = preview(&t.path().join("nope"), "a\n  b", opts());
        assert!(!p.target_ok);
        assert_eq!(p.create, 2);
    }

    #[cfg(windows)] // Windows path rules: '\' separator, '?' invalid.
    #[test]
    fn deep_nesting_is_created() {
        let t = tempfile::tempdir().expect("tempdir");
        let text: String = (0..30)
            .map(|i| format!("{}م{i}\n", "  ".repeat(i)))
            .collect();
        let r = create(t.path(), t.path(), &text, opts()).expect("create");
        assert_eq!(r.created, 30);
        let deepest: PathBuf = (0..30).map(|i| format!("م{i}")).collect();
        assert!(t.path().join(deepest).is_dir());
    }

    #[cfg(windows)] // Windows path rules: '\' separator, '?' invalid.
    #[test]
    fn structure_copies_folders_only() {
        let t = tempfile::tempdir().expect("tempdir");
        let src = t.path().join("src");
        fs::create_dir_all(src.join("B").join("ج")).expect("mkdir");
        fs::create_dir_all(src.join("a")).expect("mkdir");
        fs::write(src.join("a").join("file.txt"), "x").expect("write");
        let s = structure(&src).expect("structure");
        assert_eq!(s.text, "a\nB\n  ج\n");
        assert_eq!(s.count, 3);
        assert!(!s.truncated);
        // Recreated elsewhere from the text.
        let dst = t.path().join("dst");
        fs::create_dir_all(&dst).expect("mkdir");
        let r = create(t.path(), &dst, &s.text, opts()).expect("create");
        assert_eq!(r.created, 3);
        assert!(dst.join("B").join("ج").is_dir());
        assert!(!dst.join("a").join("file.txt").exists());
    }

    #[test]
    fn templates_are_saved_in_the_settings() {
        let t = tempfile::tempdir().expect("tempdir");
        let list = vec![
            Template {
                name: " مشروع ".into(),
                text: "a\n  b".into(),
            },
            Template {
                name: "".into(),
                text: "x".into(),
            },
            Template {
                name: "مشروع".into(),
                text: "dup".into(),
            },
        ];
        let saved = save_templates(t.path(), list).expect("save");
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "مشروع");
        assert_eq!(templates(t.path()), saved);
        // Other settings keep their defaults.
        let p = prefs(t.path());
        assert!(p.enabled && p.series && p.templates);
    }

    #[test]
    fn prefs_follow_switches() {
        let p = QfPrefs::from_settings(&serde_json::json!({
            "quick_folders": false, "folders_series": false, "folders_open_after": false
        }));
        assert!(!p.enabled && !p.series && !p.open_after);
        assert!(p.paste && p.copy_structure && p.templates);
    }

    #[test]
    fn command_line_targets() {
        assert_eq!(clean_target("C:\""), PathBuf::from("C:\\"));
        assert_eq!(clean_target("D:\\Work"), PathBuf::from("D:\\Work"));
        assert_eq!(clean_target(" D:\\مشاريع "), PathBuf::from("D:\\مشاريع"));
    }
}
