//! Tauri commands: thin wrappers over [`crate::session::Session`]. They run
//! off the UI thread (`async`) because listing and renaming touch the disk.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use samtix_module_rename::files::{self, MAX_ITEMS};
use samtix_rename_core::Options;
use tauri::State;

use crate::session::{AddResult, ItemRow, Prefs, PreviewResult, RunResult, Session, Startup};

pub struct Shared {
    pub session: Mutex<Session>,
}

type CmdResult<T> = Result<T, String>;

fn poisoned() -> String {
    "internal state poisoned".to_owned()
}

fn lock<'a>(s: &'a State<'_, Shared>) -> CmdResult<MutexGuard<'a, Session>> {
    s.session.lock().map_err(|_| poisoned())
}

impl Shared {
    /// Add `paths` (folders with everything inside them). The folder walk
    /// runs without holding the session, so previews keep answering while
    /// a huge tree is listed.
    pub fn add(&self, paths: Vec<PathBuf>) -> CmdResult<AddResult> {
        let found = paths.len();
        let (fresh, room) = {
            let session = self.session.lock().map_err(|_| poisoned())?;
            (session.fresh_paths(paths), session.room())
        };
        let (added, truncated) = if fresh.is_empty() {
            (0, false)
        } else {
            let scan = files::scan_limited(&fresh, room);
            self.session
                .lock()
                .map_err(|_| poisoned())?
                .merge(fresh, scan)
        };
        let session = self.session.lock().map_err(|_| poisoned())?;
        Ok(AddResult {
            items: session.rows(),
            found,
            added,
            truncated: truncated || (added == 0 && found > 0 && session.room() == 0),
            limit: MAX_ITEMS,
        })
    }
}

#[tauri::command(async)]
pub fn startup(s: State<'_, Shared>) -> CmdResult<Startup> {
    Ok(lock(&s)?.startup())
}

/// The module settings again (they may change while the window is open).
#[tauri::command(async)]
pub fn prefs(s: State<'_, Shared>) -> CmdResult<Prefs> {
    Ok(lock(&s)?.prefs())
}

#[tauri::command(async)]
pub fn items(s: State<'_, Shared>) -> CmdResult<Vec<ItemRow>> {
    Ok(lock(&s)?.rows())
}

#[tauri::command(async)]
pub fn add_paths(s: State<'_, Shared>, paths: Vec<PathBuf>) -> CmdResult<AddResult> {
    s.add(paths)
}

/// Add what the clipboard holds: files and folders copied in File Explorer,
/// or else paths copied as text (one per line, existing ones only).
#[tauri::command(async)]
pub fn paste_paths(s: State<'_, Shared>) -> CmdResult<AddResult> {
    let allowed = lock(&s)?.prefs().paste;
    let paths = if allowed {
        clipboard_paths()
    } else {
        Vec::new()
    };
    s.add(paths)
}

fn clipboard_paths() -> Vec<PathBuf> {
    let listed = samtix_platform::clipboard::file_list();
    if !listed.is_empty() {
        return listed;
    }
    samtix_platform::clipboard::text()
        .map(|t| files::paths_in_text(&t))
        .unwrap_or_default()
}

#[tauri::command(async)]
pub fn preview(
    s: State<'_, Shared>,
    options: Options,
    unchecked: Vec<u32>,
) -> CmdResult<PreviewResult> {
    Ok(lock(&s)?.preview(&options, &unchecked))
}

#[tauri::command(async)]
pub fn apply(s: State<'_, Shared>, options: Options, unchecked: Vec<u32>) -> CmdResult<RunResult> {
    lock(&s)?
        .apply(&options, &unchecked)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command(async)]
pub fn undo(s: State<'_, Shared>) -> CmdResult<RunResult> {
    lock(&s)?.undo().map_err(|e| format!("{e:#}"))
}

/// Save the options as "last used" (no history entry).
#[tauri::command(async)]
pub fn remember(s: State<'_, Shared>, options: Options) -> CmdResult<()> {
    lock(&s)?.remember(&options, false);
    Ok(())
}
