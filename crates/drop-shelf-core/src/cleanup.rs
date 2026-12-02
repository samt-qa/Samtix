//! Which entries of the shelf folder may be deleted.
//!
//! Safety first: the user may point the shelf at a folder that also holds
//! their own files. Cleanup therefore only ever considers entry folders the
//! shelf created itself (`samtix-shelf-<digits>-<digits>`, see
//! [`crate::naming`]); everything else in the folder is never touched, and
//! references to the user's own files are never deleted at all.

use std::collections::BTreeSet;
use std::path::Path;

use crate::naming::ENTRY_PREFIX;

/// Grace period before an entry that left the shelf is deleted: a target
/// such as Explorer may still be copying it in the background after the
/// drop has returned.
pub const GRACE_SECS: u64 = 120;

/// Whether `name` is an entry folder the shelf created.
pub fn is_shelf_entry(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(ENTRY_PREFIX) else {
        return false;
    };
    let mut parts = rest.split('-');
    let ok =
        |p: Option<&str>| p.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

/// The shelf entry (top folder under `store`) that holds `path`, if any.
pub fn entry_of(store: &Path, path: &Path) -> Option<String> {
    // Plain string work (Windows separators), so the rule behaves the same
    // on every OS the tests run on.
    let store = store.to_string_lossy().replace('/', "\\");
    let store = store.trim_end_matches('\\').to_lowercase();
    let path = path.to_string_lossy().replace('/', "\\");
    let rest = path.to_lowercase();
    let rest = rest.strip_prefix(&store)?.strip_prefix('\\')?;
    let first = rest.split('\\').next()?;
    // Entry names are ASCII, so the lowercase form is the name itself.
    is_shelf_entry(first).then(|| first.to_owned())
}

/// An entry found in the shelf folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    /// Seconds since it was last modified.
    pub age_secs: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CleanupRule {
    /// Delete entries older than this, even if still on the shelf.
    pub max_age_secs: Option<u64>,
    /// Delete entries no item refers to any more, once they are older than
    /// this (the grace period).
    pub unreferenced_after_secs: Option<u64>,
}

/// Names of the entries to delete.
pub fn plan(entries: &[DirEntry], referenced: &BTreeSet<String>, rule: CleanupRule) -> Vec<String> {
    entries
        .iter()
        .filter(|e| is_shelf_entry(&e.name))
        .filter(|e| {
            let too_old = rule.max_age_secs.is_some_and(|max| e.age_secs >= max);
            let orphan = rule
                .unreferenced_after_secs
                .is_some_and(|grace| !referenced.contains(&e.name) && e.age_secs >= grace);
            too_old || orphan
        })
        .map(|e| e.name.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, age_secs: u64) -> DirEntry {
        DirEntry {
            name: name.to_owned(),
            age_secs,
        }
    }

    #[test]
    fn only_own_entries_are_candidates() {
        assert!(is_shelf_entry("samtix-shelf-1700000000-1"));
        assert!(!is_shelf_entry("samtix-shelf-"));
        assert!(!is_shelf_entry("samtix-shelf-abc-1"));
        assert!(!is_shelf_entry("samtix-shelf-1-2-3"));
        assert!(!is_shelf_entry("samtix-shelf-1"));
        assert!(!is_shelf_entry("My photos"));
        assert!(!is_shelf_entry("Samtix-Shelf-1-2"));
    }

    #[test]
    fn age_rule() {
        let entries = [
            e("samtix-shelf-1-1", 8 * 86_400),
            e("samtix-shelf-2-2", 86_400),
            e("holiday.jpg", 900 * 86_400),
        ];
        let rule = CleanupRule {
            max_age_secs: Some(7 * 86_400),
            unreferenced_after_secs: None,
        };
        let refs = BTreeSet::from(["samtix-shelf-1-1".to_owned()]);
        // Old entries go even when still referenced; the user's file never.
        assert_eq!(plan(&entries, &refs, rule), ["samtix-shelf-1-1"]);
    }

    #[test]
    fn unreferenced_rule_waits_for_the_grace_period() {
        let entries = [
            e("samtix-shelf-1-1", 10),
            e("samtix-shelf-1-2", GRACE_SECS + 1),
            e("samtix-shelf-1-3", GRACE_SECS + 1),
        ];
        let refs = BTreeSet::from(["samtix-shelf-1-3".to_owned()]);
        let rule = CleanupRule {
            max_age_secs: None,
            unreferenced_after_secs: Some(GRACE_SECS),
        };
        assert_eq!(plan(&entries, &refs, rule), ["samtix-shelf-1-2"]);
        assert!(plan(&entries, &refs, CleanupRule::default()).is_empty());
    }

    #[test]
    fn entry_of_paths() {
        let store = Path::new(r"D:\Shelf");
        assert_eq!(
            entry_of(store, Path::new(r"D:\Shelf\samtix-shelf-5-1\note.txt")),
            Some("samtix-shelf-5-1".to_owned())
        );
        assert_eq!(
            entry_of(
                Path::new(r"d:\shelf\"),
                Path::new(r"D:\Shelf\samtix-shelf-5-1\a")
            ),
            Some("samtix-shelf-5-1".to_owned())
        );
        assert_eq!(entry_of(store, Path::new(r"D:\Shelf\mine.txt")), None);
        assert_eq!(
            entry_of(store, Path::new(r"D:\Other\samtix-shelf-5-1\a")),
            None
        );
        assert_eq!(
            entry_of(store, Path::new(r"D:\Shelfish\samtix-shelf-5-1")),
            None
        );
    }
}
