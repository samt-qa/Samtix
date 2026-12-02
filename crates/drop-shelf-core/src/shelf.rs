//! The list of parked items.
//!
//! An item is either a **reference** to a file or folder the user dropped
//! (the original stays where it is and is never moved or deleted by the
//! shelf), or a **stored** file the shelf wrote into its own folder because
//! the dropped thing was not a file yet (text, a link, an image from a
//! browser, an e-mail attachment) or because "copy files" is on.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: u64,
    pub path: PathBuf,
    /// Written by the shelf into its own folder (may be cleaned up later).
    #[serde(default)]
    pub stored: bool,
    /// Unix seconds when the item was added.
    #[serde(default)]
    pub added: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shelf {
    #[serde(default)]
    next_id: u64,
    #[serde(default)]
    items: Vec<Item>,
}

/// Paths compare without case on Windows-style file systems, and ignore a
/// trailing separator.
fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        p.to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .replace('/', "\\")
            .to_lowercase()
    };
    norm(a) == norm(b)
}

impl Shelf {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, id: u64) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    /// Add `path` unless it is already on the shelf. Returns the new id.
    pub fn add(&mut self, path: PathBuf, stored: bool, now: u64) -> Option<u64> {
        if self.items.iter().any(|i| same_path(&i.path, &path)) {
            return None;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.items.push(Item {
            id,
            path,
            stored,
            added: now,
        });
        Some(id)
    }

    /// Point item `id` at a new location (after it was copied into the
    /// shelf folder).
    pub fn replace_path(&mut self, id: u64, path: PathBuf, stored: bool) -> bool {
        match self.items.iter_mut().find(|i| i.id == id) {
            Some(i) => {
                i.path = path;
                i.stored = stored;
                true
            }
            None => false,
        }
    }

    /// Take `ids` off the shelf; returns what was removed.
    pub fn remove(&mut self, ids: &[u64]) -> Vec<Item> {
        let (gone, keep) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|i| ids.contains(&i.id));
        self.items = keep;
        gone
    }

    /// Empty the shelf; returns what was on it.
    pub fn clear(&mut self) -> Vec<Item> {
        std::mem::take(&mut self.items)
    }

    /// Drop items whose file no longer exists (moved or deleted elsewhere).
    pub fn retain_existing(&mut self, exists: impl Fn(&Path) -> bool) -> Vec<Item> {
        let (keep, gone) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|i| exists(&i.path));
        self.items = keep;
        gone
    }

    /// `(id, path)` of every item, for checking the files without holding
    /// whatever guards the shelf (see [`Shelf::remove_missing`]).
    pub fn snapshot(&self) -> Vec<(u64, PathBuf)> {
        self.items.iter().map(|i| (i.id, i.path.clone())).collect()
    }

    /// Drop the items found missing in a [`Shelf::snapshot`], unless they
    /// changed since (removed, or pointed at a copy meanwhile). Returns what
    /// was removed.
    pub fn remove_missing(&mut self, missing: &[(u64, PathBuf)]) -> Vec<Item> {
        let (gone, keep) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|i| missing.iter().any(|(id, p)| *id == i.id && *p == i.path));
        self.items = keep;
        gone
    }

    /// Ids of all items, in shelf order.
    pub fn ids(&self) -> Vec<u64> {
        self.items.iter().map(|i| i.id).collect()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_owned())
    }

    /// Lenient: a broken file gives an empty shelf.
    pub fn from_json(s: &str) -> Self {
        let mut shelf: Self = serde_json::from_str(s).unwrap_or_default();
        // Repair ids from an edited file: unique and below `next_id`.
        let mut seen = std::collections::BTreeSet::new();
        shelf.items.retain(|i| seen.insert(i.id));
        let max = shelf.items.iter().map(|i| i.id).max().unwrap_or(0);
        shelf.next_id = shelf.next_id.max(max);
        shelf
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_skips_duplicates() {
        let mut s = Shelf::new();
        assert_eq!(s.add(PathBuf::from(r"C:\a\b.txt"), false, 1), Some(1));
        assert_eq!(s.add(PathBuf::from(r"c:\A\B.TXT"), false, 2), None);
        assert_eq!(s.add(PathBuf::from(r"C:\a\dir\"), false, 3), Some(2));
        assert_eq!(s.add(PathBuf::from(r"C:\a\dir"), false, 4), None);
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn remove_and_clear() {
        let mut s = Shelf::new();
        for n in ["a", "b", "c"] {
            s.add(PathBuf::from(n), false, 0);
        }
        let gone = s.remove(&[2, 9]);
        assert_eq!(gone.len(), 1);
        assert_eq!(gone[0].path, PathBuf::from("b"));
        assert_eq!(s.ids(), [1, 3]);
        // Ids are never reused.
        assert_eq!(s.add(PathBuf::from("d"), true, 0), Some(4));
        assert_eq!(s.clear().len(), 3);
        assert!(s.is_empty());
    }

    #[test]
    fn missing_files_leave_the_shelf() {
        let mut s = Shelf::new();
        s.add(PathBuf::from("keep"), false, 0);
        s.add(PathBuf::from("gone"), false, 0);
        let gone = s.retain_existing(|p| p == Path::new("keep"));
        assert_eq!(gone.len(), 1);
        assert_eq!(s.len(), 1);
    }

    #[test]
    fn missing_from_a_snapshot_leave_unless_changed() {
        let mut s = Shelf::new();
        let keep = s.add(PathBuf::from("keep"), false, 0).expect("keep");
        let gone = s.add(PathBuf::from("gone"), false, 0).expect("gone");
        let copied = s.add(PathBuf::from("copied"), false, 0).expect("copied");
        let snap = s.snapshot();
        assert_eq!(snap.len(), 3);
        // Checked without the lock; meanwhile one item got its copy.
        let missing: Vec<(u64, PathBuf)> = snap
            .into_iter()
            .filter(|(_, p)| p != Path::new("keep"))
            .collect();
        assert!(s.replace_path(copied, PathBuf::from("store\\copied"), true));
        let removed = s.remove_missing(&missing);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].id, gone);
        assert_eq!(s.ids(), [keep, copied]);
        // Already removed items are simply not found.
        assert!(s.remove_missing(&missing).is_empty());
    }

    #[test]
    fn replace_path_marks_stored() {
        let mut s = Shelf::new();
        let id = s.add(PathBuf::from("orig"), false, 0).expect("id");
        assert!(s.replace_path(id, PathBuf::from("copy"), true));
        assert!(!s.replace_path(99, PathBuf::from("x"), true));
        let i = s.get(id).expect("item");
        assert!(i.stored);
        assert_eq!(i.path, PathBuf::from("copy"));
    }

    #[test]
    fn json_round_trip_and_repair() {
        let mut s = Shelf::new();
        s.add(PathBuf::from(r"C:\x.txt"), false, 5);
        s.add(PathBuf::from(r"D:\y"), true, 6);
        let back = Shelf::from_json(&s.to_json());
        assert_eq!(back, s);

        assert!(Shelf::from_json("not json").is_empty());
        let fixed =
            Shelf::from_json(r#"{"next_id":0,"items":[{"id":7,"path":"a"},{"id":7,"path":"b"}]}"#);
        assert_eq!(fixed.len(), 1);
        let mut fixed = fixed;
        assert_eq!(fixed.add(PathBuf::from("c"), false, 0), Some(8));
    }
}
