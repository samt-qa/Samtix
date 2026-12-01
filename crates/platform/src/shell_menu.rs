//! File-manager context-menu entries ("Rename with Samtix", "Analyze space
//! with Samtix").
//!
//! Windows: a classic per-user shell verb under
//! `HKCU\Software\Classes\<class>\shell\<key>` (no admin rights). The
//! Windows 11 modern menu (`IExplorerCommand`) is future work, see
//! `docs/explorer-integration.md`. Other systems: `Unsupported`.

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
