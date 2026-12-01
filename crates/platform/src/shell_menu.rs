//! File-manager context-menu entries ("Rename with Samtix").
//!
//! Windows: a classic per-user shell verb under
//! `HKCU\Software\Classes\{*,Directory}\shell\<key>` (no admin rights). The
//! Windows 11 modern menu (`IExplorerCommand`) is future work, see
//! `docs/explorer-integration.md`. Other systems: `Unsupported`.

use std::path::PathBuf;

use crate::Result;

/// Where a verb appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VerbTarget {
    /// Right-click on files and folders (several at once).
    #[default]
    FilesAndFolders,
    /// Right-click on one folder, or on the empty background of an open
    /// folder (the path passed is that folder).
    Folders,
}

/// One context-menu verb.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellVerb {
    pub target: VerbTarget,
    /// Registry key name, e.g. `SamtixRename`. ASCII letters/digits only.
    pub key: String,
    /// Menu text.
    pub label: String,
    /// Program started with the selected path as its last argument.
    pub exe: PathBuf,
    /// Extra arguments placed before the path.
    pub args: Vec<String>,
}

/// Add or update the verb for the current user.
pub fn register(verb: &ShellVerb) -> Result<()> {
    imp::register(verb)
}

/// Remove the verb. Removing a verb that is not there is not an error.
pub fn unregister(key: &str) -> Result<()> {
    imp::unregister(key)
}

/// Whether the verb is registered for the current user.
pub fn is_registered(key: &str) -> Result<bool> {
    imp::is_registered(key)
}

#[cfg(windows)]
use crate::windows::shell_menu as imp;

#[cfg(not(windows))]
mod imp {
    use super::ShellVerb;
    use crate::{PlatformError, Result};

    pub fn register(_verb: &ShellVerb) -> Result<()> {
        Err(PlatformError::Unsupported)
    }

    pub fn unregister(_key: &str) -> Result<()> {
        Err(PlatformError::Unsupported)
    }

    pub fn is_registered(_key: &str) -> Result<bool> {
        Err(PlatformError::Unsupported)
    }
}
