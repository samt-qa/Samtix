//! Reading the clipboard (Bulk Rename's "Paste"): files and folders copied in
//! File Explorer (`CF_HDROP`) and plain text.
//!
//! Writing text goes through the [`crate::Clipboard`] trait of the runner's
//! platform; these are free functions because the rename window has no
//! runner platform object.

use std::path::PathBuf;

/// Files and folders on the clipboard, as copied (Ctrl+C) or cut in File
/// Explorer. Empty when there are none or the clipboard is busy.
pub fn file_list() -> Vec<PathBuf> {
    imp::file_list()
}

/// Plain text on the clipboard, if any.
pub fn text() -> Option<String> {
    imp::text()
}

#[cfg(windows)]
use crate::windows::clipboard as imp;

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;

    pub fn file_list() -> Vec<PathBuf> {
        Vec::new()
    }

    pub fn text() -> Option<String> {
        None
    }
}
