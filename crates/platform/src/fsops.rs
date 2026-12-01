//! File operations the standard library does not offer (Bulk Rename).

use std::io;
use std::path::Path;

/// Rename `from` to `to` in one system call, failing with
/// [`io::ErrorKind::AlreadyExists`] instead of replacing an existing `to`.
/// A case-only change of the same entry (`a.txt` → `A.txt`) works on
/// case-insensitive file systems.
///
/// `std::fs::rename` replaces existing files on Windows and Unix, which a
/// bulk renamer must never do.
pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    imp::rename_no_replace(from, to)
}

/// Move a file or folder to the Recycle Bin. Windows itself asks before an
/// item is deleted for good instead (too large for the bin, network drive).
/// `ErrorKind::Interrupted` when the user cancelled that question.
pub fn move_to_recycle_bin(path: &Path) -> io::Result<()> {
    imp::move_to_recycle_bin(path)
}

/// Open the file manager with `path` selected.
pub fn reveal(path: &Path) -> io::Result<()> {
    imp::reveal(path)
}

/// A drive the user can scan (Disk space map).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drive {
    /// Root path, e.g. `C:\`.
    pub path: String,
    /// Volume label; may be empty.
    pub label: String,
    pub total: u64,
    pub free: u64,
    /// Removable or network drive.
    pub removable: bool,
}

/// Fixed, removable and network drives that are ready (have media).
pub fn drives() -> Vec<Drive> {
    imp::drives()
}

#[cfg(windows)]
use crate::windows::fsops as imp;

#[cfg(not(windows))]
mod imp {
    use std::io;
    use std::path::Path;

    /// Check-then-rename (no `renameat2` without a libc dependency). The
    /// case-only rule follows the file system: on a case-insensitive one
    /// `to` "exists" as `from` itself.
    pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
        if let (Ok(a), Ok(b)) = (
            std::fs::symlink_metadata(from),
            std::fs::symlink_metadata(to),
        ) && !same_entry(&a, &b)
        {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        std::fs::rename(from, to)
    }

    #[cfg(unix)]
    fn same_entry(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
        use std::os::unix::fs::MetadataExt;
        a.dev() == b.dev() && a.ino() == b.ino()
    }

    #[cfg(not(unix))]
    fn same_entry(_a: &std::fs::Metadata, _b: &std::fs::Metadata) -> bool {
        false
    }

    pub fn move_to_recycle_bin(_path: &Path) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no Recycle Bin support on this system yet",
        ))
    }

    pub fn reveal(_path: &Path) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "not supported on this system yet",
        ))
    }

    pub fn drives() -> Vec<super::Drive> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn never_replaces_and_allows_case_change() {
        let dir = std::env::temp_dir().join(format!("samtix-fsops-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("mkdir");
        let a = dir.join("a.txt");
        let b = dir.join("b.txt");
        fs::write(&a, "a").expect("write");
        fs::write(&b, "b").expect("write");

        let e = rename_no_replace(&a, &b).expect_err("must not replace");
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read_to_string(&b).expect("read"), "b");

        // Folders too.
        let d1 = dir.join("d1");
        let d2 = dir.join("d2");
        fs::create_dir(&d1).expect("mkdir");
        fs::create_dir(&d2).expect("mkdir");
        let e = rename_no_replace(&d1, &d2).expect_err("must not replace a folder");
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);

        rename_no_replace(&a, &dir.join("c.txt")).expect("plain rename");
        assert!(dir.join("c.txt").exists());
        if cfg!(windows) {
            rename_no_replace(&dir.join("c.txt"), &dir.join("C.TXT")).expect("case-only");
            let names: Vec<String> = fs::read_dir(&dir)
                .expect("read_dir")
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect();
            assert!(names.contains(&"C.TXT".to_owned()), "{names:?}");
        }
        let missing = rename_no_replace(&dir.join("nope"), &dir.join("x")).expect_err("missing");
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
        let _ = fs::remove_dir_all(&dir);
    }
}
