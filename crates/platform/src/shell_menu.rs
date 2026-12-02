//! File-manager context-menu entries ("Rename with Samtix", "Analyze space
//! with Samtix").
//!
//! Windows: a classic per-user shell verb under
//! `HKCU\Software\Classes\<class>\shell\<key>` (no admin rights), plus a
//! Samtix-owned list that the Windows 11 menu handler reads; see
//! [`modern_menu`] and `docs/explorer-integration.md`. Other systems:
//! `Unsupported`.

use std::path::PathBuf;

use crate::Result;

/// One context-menu verb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellVerb {
    /// Registry key name, e.g. `SamtixRename`. ASCII letters/digits only.
    pub key: String,
    /// Menu text.
    pub label: String,
    /// Program started with the selected path as its last argument.
    pub exe: PathBuf,
    /// Extra arguments placed before the path.
    pub args: Vec<String>,
    /// The Windows 11 handler passes the whole selection to one launch
    /// (`exe args "p1" "p2" ...`); otherwise it starts one per item.
    pub multi_select: bool,
}

/// Where a verb appears in Explorer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellTarget {
    /// Any file.
    Files,
    /// A folder icon.
    Folders,
    /// The empty area inside an open folder.
    FolderBackground,
    /// A drive in This PC.
    Drives,
}

/// Files and folders (the Bulk Rename entry).
pub const FILES_AND_FOLDERS: &[ShellTarget] = &[ShellTarget::Files, ShellTarget::Folders];

/// Add or update the verb on files and folders for the current user.
pub fn register(verb: &ShellVerb) -> Result<()> {
    imp::register(verb, FILES_AND_FOLDERS)
}

/// Remove the verb from files and folders. Removing a verb that is not
/// there is not an error.
pub fn unregister(key: &str) -> Result<()> {
    imp::unregister(key, FILES_AND_FOLDERS)
}

/// Whether the verb is registered on files and folders.
pub fn is_registered(key: &str) -> Result<bool> {
    imp::is_registered(key, FILES_AND_FOLDERS)
}

/// Add or update the verb on `targets`.
pub fn register_for(verb: &ShellVerb, targets: &[ShellTarget]) -> Result<()> {
    imp::register(verb, targets)
}

/// Remove the verb from `targets`. Missing entries are not an error.
pub fn unregister_for(key: &str, targets: &[ShellTarget]) -> Result<()> {
    imp::unregister(key, targets)
}

/// Whether the verb is registered on every one of `targets`.
pub fn is_registered_for(key: &str, targets: &[ShellTarget]) -> Result<bool> {
    imp::is_registered(key, targets)
}

/// The Windows 11 short-menu handler (`samtix_shell.dll` in a sparse
/// package). Windows only; elsewhere [`sync`](modern_menu::sync) reports
/// `Unavailable` and the rest is `Unsupported`.
pub mod modern_menu {
    use std::path::Path;

    use crate::Result;

    /// Outcome of [`sync`].
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Status {
        /// Turned off: classic verbs only.
        Off,
        /// The "Samtix" submenu is in the Windows 11 menu.
        Active,
        /// Wanted but not possible here (reason); classic verbs stay.
        Unavailable(String),
    }

    /// Whether the handler currently replaces the classic verbs.
    pub fn active() -> bool {
        imp::active()
    }

    /// Register (or update) the package for the Samtix folder `dir` and
    /// switch to its submenu, or remove it and restore the classic verbs.
    /// Talks to the deployment service: can take seconds, keep it off the
    /// UI thread.
    pub fn sync(want: bool, dir: &Path) -> Result<Status> {
        imp::sync(want, dir)
    }

    /// Version of the registered package, if any.
    pub fn installed_version() -> Result<Option<String>> {
        imp::installed_version()
    }

    /// Remove the package and restore the classic verbs (uninstall).
    pub fn remove() -> Result<()> {
        imp::sync(false, Path::new("")).map(|_| ())
    }

    #[cfg(windows)]
    mod imp {
        pub use crate::windows::modern_menu::{installed_version, sync};
        pub use crate::windows::shell_menu::modern as active;
    }

    #[cfg(not(windows))]
    mod imp {
        use std::path::Path;

        use super::Status;
        use crate::{PlatformError, Result};

        pub fn active() -> bool {
            false
        }
        pub fn sync(want: bool, _dir: &Path) -> Result<Status> {
            Ok(if want {
                Status::Unavailable("Windows 11 only".into())
            } else {
                Status::Off
            })
        }
        pub fn installed_version() -> Result<Option<String>> {
            Err(PlatformError::Unsupported)
        }
    }
}

#[cfg(windows)]
use crate::windows::shell_menu as imp;

#[cfg(not(windows))]
mod imp {
    use super::{ShellTarget, ShellVerb};
    use crate::{PlatformError, Result};

    pub fn register(_verb: &ShellVerb, _targets: &[ShellTarget]) -> Result<()> {
        Err(PlatformError::Unsupported)
    }

    pub fn unregister(_key: &str, _targets: &[ShellTarget]) -> Result<()> {
        Err(PlatformError::Unsupported)
    }

    pub fn is_registered(_key: &str, _targets: &[ShellTarget]) -> Result<bool> {
        Err(PlatformError::Unsupported)
    }
}
