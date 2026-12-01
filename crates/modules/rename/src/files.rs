//! The file-system side of the rename engine: listing the selection,
//! applying a plan with `std::fs`, and the undo journal on disk.
//!
//! PowerToys reference: `src/modules/powerrename/lib/PowerRenameEnum.cpp`
//! (walk selected folders recursively, depth per item) and
//! `PowerRenameManager.cpp` (`_PerformFileOperation`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::{Datelike, Local, Timelike};
use samtix_rename_core::{
    Item, Journal, Limits, LocalDateTime, Outcome, Preview, RenameFs, RenameOp, execute,
    ops_from_preview,
};

#[derive(Debug, thiserror::Error)]
pub enum FilesError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("undo journal is unreadable: {0}")]
    Journal(#[from] serde_json::Error),
}

fn io_err(path: &Path) -> impl FnOnce(io::Error) -> FilesError + '_ {
    move |source| FilesError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Most items listed from one selection (deep trees are cut off here).
pub const MAX_ITEMS: usize = 200_000;

/// Deepest folder level walked below a selected folder (like PowerRename's
/// `MAX_PATH / 2` guard).
pub const MAX_DEPTH: u32 = 130;

pub fn local_time(t: SystemTime) -> LocalDateTime {
    let dt: chrono::DateTime<Local> = t.into();
    LocalDateTime {
        year: dt.year(),
        month: u8::try_from(dt.month()).unwrap_or(1),
        day: u8::try_from(dt.day()).unwrap_or(1),
        hour: u8::try_from(dt.hour()).unwrap_or(0),
        minute: u8::try_from(dt.minute()).unwrap_or(0),
        second: u8::try_from(dt.second()).unwrap_or(0),
        millis: u16::try_from(dt.timestamp_subsec_millis().min(999)).unwrap_or(0),
    }
}

fn item_for(path: &Path, meta: &fs::Metadata, depth: u32) -> Option<Item> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let parent = path.parent()?.to_path_buf();
    let mut item = Item::new(parent, name, meta.is_dir());
    item.depth = depth;
    item.created = meta.created().ok().map(local_time);
    item.modified = meta.modified().ok().map(local_time);
    Some(item)
}

/// What [`scan_limited`] found.
#[derive(Debug, Default)]
pub struct Scan {
    pub items: Vec<Item>,
    /// More items existed than the limit allowed; the rest was left out.
    pub truncated: bool,
}

/// [`scan_limited`] with the [`MAX_ITEMS`] limit.
pub fn scan(selection: &[PathBuf]) -> Vec<Item> {
    scan_limited(selection, MAX_ITEMS).items
}

/// List the selected paths and, for folders, everything inside them
/// (depth 1+), at most `limit` items. Order: each selection followed by its
/// content, folder entries sorted by name. Unreadable entries are skipped.
/// Duplicated selections are listed once.
pub fn scan_limited(selection: &[PathBuf], limit: usize) -> Scan {
    let mut scan = Scan::default();
    let mut seen = HashSet::new();
    for path in selection {
        if scan.items.len() >= limit {
            scan.truncated = true;
            break;
        }
        let Ok(meta) = fs::symlink_metadata(path) else {
            tracing::warn!("cannot read {}", path.display());
            continue;
        };
        let key = path.to_string_lossy().to_lowercase();
        if !seen.insert(key) {
            continue;
        }
        let Some(item) = item_for(path, &meta, 0) else {
            continue; // a drive root has no name to rename
        };
        let is_dir = item.is_dir;
        scan.items.push(item);
        if is_dir && !meta.file_type().is_symlink() {
            walk(path, 1, limit, &mut scan);
        }
    }
    scan
}

fn walk(dir: &Path, depth: u32, limit: usize, scan: &mut Scan) {
    if depth > MAX_DEPTH {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    for e in entries {
        if scan.items.len() >= limit {
            scan.truncated = true;
            return;
        }
        let path = e.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let Some(item) = item_for(&path, &meta, depth) else {
            continue;
        };
        let recurse = item.is_dir && !meta.file_type().is_symlink();
        scan.items.push(item);
        if recurse {
            walk(&path, depth + 1, limit, scan);
        }
    }
}

/// Paths in pasted text, one per line (surrounding spaces and quotes, as
/// in File Explorer's "Copy as path", are removed). Only absolute paths that
/// exist are kept, so ordinary text pastes nothing.
pub fn paths_in_text(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(|l| l.trim().trim_matches('"').trim())
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_absolute() && fs::symlink_metadata(p).is_ok())
        .collect()
}

/// Names already present in folders, for conflict checks without a disk
/// query per item. Filled lazily, one directory listing per folder.
#[derive(Debug, Default)]
pub struct NameCache {
    dirs: HashMap<PathBuf, HashSet<String>>,
}

impl NameCache {
    pub fn clear(&mut self) {
        self.dirs.clear();
    }

    /// Whether `path` exists (case-insensitively on Windows).
    pub fn exists(&mut self, path: &Path) -> bool {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return path.exists();
        };
        let ci = Limits::native().case_insensitive;
        let set = self.dirs.entry(parent.to_path_buf()).or_insert_with(|| {
            fs::read_dir(parent)
                .map(|rd| {
                    rd.filter_map(Result::ok)
                        .map(|e| fold(&e.file_name().to_string_lossy(), ci))
                        .collect()
                })
                .unwrap_or_default()
        });
        set.contains(&fold(&name.to_string_lossy(), ci))
    }
}

fn fold(s: &str, ci: bool) -> String {
    if ci { s.to_lowercase() } else { s.to_owned() }
}

/// The real file system behind the engine's trait. Never replaces an
/// existing target (`std::fs::rename` would).
#[derive(Debug, Default)]
pub struct StdFs;

impl RenameFs for StdFs {
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        samtix_platform::fsops::rename_no_replace(from, to)
    }

    fn exists(&self, path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok()
    }
}

/// Apply the `Rename` rows of a preview and return what happened.
pub fn apply(items: &[Item], previews: &[Preview]) -> Outcome {
    let ops = ops_from_preview(items, previews);
    execute(&mut StdFs, &ops, Limits::native().case_insensitive)
}

pub fn load_journal(path: &Path) -> Result<Option<Journal>, FilesError> {
    match fs::read(path) {
        Ok(bytes) => {
            let j: Journal = serde_json::from_slice(&bytes)?;
            Ok((!j.is_empty()).then_some(j))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_err(path)(e)),
    }
}

/// Save the journal (atomically), or delete the file when it is empty.
pub fn save_journal(path: &Path, journal: &Journal) -> Result<(), FilesError> {
    if journal.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(io_err(path)(e)),
            _ => Ok(()),
        };
    }
    let value = serde_json::to_value(journal)?;
    samtix_core::settings::write_json_atomic(path, &value).map_err(|e| FilesError::Io {
        path: path.to_owned(),
        source: io::Error::other(e.to_string()),
    })
}

/// Undo the journal at `path`. What could not be restored stays in the
/// journal for another try.
pub fn undo(path: &Path) -> Result<Option<Outcome>, FilesError> {
    let Some(journal) = load_journal(path)? else {
        return Ok(None);
    };
    let ops: Vec<RenameOp> = journal.undo_ops();
    let outcome = execute(&mut StdFs, &ops, Limits::native().case_insensitive);
    save_journal(path, &journal.remaining_after_undo(&outcome))?;
    Ok(Some(outcome))
}

#[cfg(test)]
mod tests {
    use super::*;
    use samtix_rename_core::{ApplyTo, Options, Status, TextCase, preview};

    fn touch(p: &Path, content: &str) {
        fs::write(p, content).expect("write");
    }

    /// Sorted relative paths with file contents.
    fn snapshot(root: &Path) -> Vec<(String, Option<String>)> {
        fn rec(root: &Path, dir: &Path, out: &mut Vec<(String, Option<String>)>) {
            for e in fs::read_dir(dir).expect("read_dir").flatten() {
                let p = e.path();
                let rel = p
                    .strip_prefix(root)
                    .expect("prefix")
                    .to_string_lossy()
                    .into_owned();
                if p.is_dir() {
                    out.push((rel, None));
                    rec(root, &p, out);
                } else {
                    out.push((rel, Some(fs::read_to_string(&p).expect("read"))));
                }
            }
        }
        let mut out = Vec::new();
        rec(root, root, &mut out);
        out.sort();
        out
    }

    #[test]
    fn scan_lists_selection_and_content() {
        let t = tempfile::tempdir().expect("tempdir");
        let d = t.path().join("Album");
        fs::create_dir_all(d.join("sub")).expect("mkdir");
        touch(&d.join("b.jpg"), "b");
        touch(&d.join("a.jpg"), "a");
        touch(&d.join("sub").join("c.jpg"), "c");
        let lone = t.path().join("lone.txt");
        touch(&lone, "x");
        let items = scan(&[d.clone(), lone.clone(), lone.clone()]);
        let names: Vec<(&str, u32)> = items.iter().map(|i| (i.name.as_str(), i.depth)).collect();
        assert_eq!(
            names,
            [
                ("Album", 0),
                ("a.jpg", 1),
                ("b.jpg", 1),
                ("sub", 1),
                ("c.jpg", 2),
                ("lone.txt", 0)
            ]
        );
        assert!(items[0].is_dir);
        assert!(items[1].modified.is_some());
    }

    #[test]
    fn scan_walks_deep_trees_and_respects_the_limit() {
        let t = tempfile::tempdir().expect("tempdir");
        let root = t.path().join("root");
        // root/l1/l2/l3/l4/l5 with one file per level.
        let mut dir = root.clone();
        for level in 1..=5 {
            dir = dir.join(format!("l{level}"));
            fs::create_dir_all(&dir).expect("mkdir");
            touch(&dir.join(format!("f{level}.txt")), "x");
        }
        let all = scan_limited(std::slice::from_ref(&root), MAX_ITEMS);
        assert!(!all.truncated);
        assert_eq!(all.items.len(), 11); // root + 5 folders + 5 files
        // l5 is at depth 5, the file inside it at depth 6.
        assert_eq!(all.items.iter().map(|i| i.depth).max(), Some(6));
        let deepest = all.items.iter().find(|i| i.name == "f5.txt").expect("f5");
        assert_eq!(deepest.depth, 6);

        let cut = scan_limited(std::slice::from_ref(&root), 4);
        assert!(cut.truncated);
        assert_eq!(cut.items.len(), 4);
        let exact = scan_limited(std::slice::from_ref(&root), 11);
        assert!(!exact.truncated, "nothing was left out");
    }

    #[test]
    fn pasted_text_keeps_existing_absolute_paths() {
        let t = tempfile::tempdir().expect("tempdir");
        let a = t.path().join("a b.txt");
        touch(&a, "a");
        let d = t.path().join("dir");
        fs::create_dir_all(&d).expect("mkdir");
        let text = format!(
            "  \"{}\"  \r\n{}\r\n\r\nhello world\nrelative.txt\n{}",
            a.display(),
            d.display(),
            t.path().join("missing.txt").display()
        );
        assert_eq!(paths_in_text(&text), [a, d]);
        assert!(paths_in_text("").is_empty());
    }

    #[test]
    fn name_cache_matches_disk() {
        let t = tempfile::tempdir().expect("tempdir");
        touch(&t.path().join("Here.txt"), "");
        let mut c = NameCache::default();
        assert!(c.exists(&t.path().join("Here.txt")));
        // Case-insensitive on Windows and macOS (APFS default), not on Linux.
        assert_eq!(
            c.exists(&t.path().join("here.TXT")),
            Limits::native().case_insensitive
        );
        assert!(!c.exists(&t.path().join("gone.txt")));
    }

    #[test]
    fn std_fs_never_replaces() {
        let t = tempfile::tempdir().expect("tempdir");
        let a = t.path().join("a.txt");
        let b = t.path().join("b.txt");
        touch(&a, "a");
        touch(&b, "b");
        let e = StdFs.rename(&a, &b).expect_err("must refuse");
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&b).expect("read"), "b");
        if cfg!(windows) {
            StdFs
                .rename(&a, &t.path().join("A.TXT"))
                .expect("case-only");
            let names: Vec<_> = fs::read_dir(t.path())
                .expect("read_dir")
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            assert!(names.contains(&"A.TXT".to_owned()), "{names:?}");
        }
    }

    #[test]
    fn apply_and_undo_restore_exactly() {
        let t = tempfile::tempdir().expect("tempdir");
        let root = t.path().join("root");
        let photos = root.join("Photos");
        fs::create_dir_all(photos.join("2024")).expect("mkdir");
        touch(&photos.join("IMG_1.jpg"), "one");
        touch(&photos.join("IMG_2.jpg"), "two");
        touch(&photos.join("2024").join("IMG_3.jpg"), "three");
        touch(&root.join("img_notes.txt"), "notes");
        // Swap inside a folder: x ↔ y.
        touch(&root.join("x.txt"), "x");
        touch(&root.join("y.txt"), "y");
        let before = snapshot(&root);

        let items = scan(&[photos.clone(), root.join("img_notes.txt")]);
        let opts = Options {
            search: "img_".into(),
            replace: "pic-".into(),
            apply_to: ApplyTo::NameOnly,
            text_case: TextCase::Upper,
            ..Options::default()
        };
        let mut cache = NameCache::default();
        let p =
            preview(&items, &opts, &Limits::native(), |path| cache.exists(path)).expect("preview");
        assert!(p.iter().filter(|p| p.status == Status::Rename).count() >= 5);
        let out = apply(&items, &p);
        assert!(out.failed.is_empty(), "{:?}", out.failed);
        assert!(root.join("PHOTOS").join("2024").join("PIC-3.jpg").exists());
        assert!(root.join("PIC-NOTES.txt").exists());

        // Swap x and y with two explicit ops.
        let swap = vec![
            RenameOp::new(root.clone(), "x.txt", "y.txt"),
            RenameOp::new(root.clone(), "y.txt", "x.txt"),
        ];
        let out2 = execute(&mut StdFs, &swap, Limits::native().case_insensitive);
        assert!(out2.failed.is_empty(), "{:?}", out2.failed);
        assert_eq!(fs::read_to_string(root.join("x.txt")).expect("read"), "y");

        // Journal of both runs, saved to disk, undone in one go.
        let mut entries = out.done;
        entries.extend(out2.done);
        let jpath = t.path().join("journal.json");
        save_journal(&jpath, &Journal::new(entries)).expect("save");
        let undone = undo(&jpath).expect("undo").expect("had a journal");
        assert!(undone.failed.is_empty(), "{:?}", undone.failed);
        assert_eq!(snapshot(&root), before);
        // Exact names, including case.
        assert!(
            fs::read_dir(&root)
                .expect("read_dir")
                .flatten()
                .any(|e| e.file_name() == "Photos")
        );
        assert!(!jpath.exists(), "journal removed after a full undo");
        assert!(undo(&jpath).expect("undo").is_none());
    }
}
