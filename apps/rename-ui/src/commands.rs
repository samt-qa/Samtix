//! Tauri commands: thin wrappers over [`crate::session::Session`]. They run
//! off the UI thread (`async`) because listing and renaming touch the disk.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use samtix_module_rename::files::{self, MAX_ITEMS};
use samtix_rename_core::Options;
use samtix_rename_core::folders::{BUILTIN_TEMPLATES, BuiltinTemplate, ParseOptions, Snippet};
use tauri::State;

use crate::folders;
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

// ---------------------------------------------------------------------------
// Quick Folders (the `folders` window)

/// Settings folder and the folder the Quick Folders window was opened for.
pub struct FoldersState {
    pub config_dir: PathBuf,
    pub target: Mutex<Option<PathBuf>>,
}

fn err(e: &anyhow::Error) -> String {
    format!("{e:#}")
}

#[derive(serde::Serialize)]
pub struct QfStartup {
    language: String,
    theme: samtix_core::settings::Theme,
    target: Option<PathBuf>,
    prefs: folders::QfPrefs,
    templates: Vec<folders::Template>,
    builtins: &'static [BuiltinTemplate],
    can_undo: bool,
}

#[tauri::command(async)]
pub fn qf_startup(f: State<'_, FoldersState>) -> CmdResult<QfStartup> {
    let general = samtix_core::settings::SettingsStore::new(&f.config_dir)
        .load_general()
        .unwrap_or_default();
    Ok(QfStartup {
        language: general.language,
        theme: general.theme,
        target: f.target.lock().map_err(|_| poisoned())?.clone(),
        prefs: folders::prefs(&f.config_dir),
        templates: folders::templates(&f.config_dir),
        builtins: BUILTIN_TEMPLATES,
        can_undo: folders::can_undo(&f.config_dir),
    })
}

#[tauri::command(async)]
pub fn qf_prefs(f: State<'_, FoldersState>) -> folders::QfPrefs {
    folders::prefs(&f.config_dir)
}

/// Series are expanded only when both the window and the settings say so.
fn parse_opts(f: &FoldersState, series: bool) -> ParseOptions {
    ParseOptions {
        series: series && folders::prefs(&f.config_dir).series,
    }
}

#[tauri::command(async)]
pub fn qf_preview(
    f: State<'_, FoldersState>,
    target: PathBuf,
    text: String,
    series: bool,
) -> folders::FolderPreview {
    folders::preview(&target, &text, parse_opts(&f, series))
}

#[tauri::command(async)]
pub fn qf_create(
    f: State<'_, FoldersState>,
    target: PathBuf,
    text: String,
    series: bool,
    open_after: bool,
) -> CmdResult<folders::CreateResult> {
    let r = folders::create(&f.config_dir, &target, &text, parse_opts(&f, series))
        .map_err(|e| err(&e))?;
    if open_after
        && r.created > 0
        && let Err(e) = samtix_platform::open_path(&target)
    {
        tracing::warn!("cannot open {}: {e}", target.display());
    }
    Ok(r)
}

#[tauri::command(async)]
pub fn qf_undo(f: State<'_, FoldersState>) -> CmdResult<folders::UndoResult> {
    folders::undo(&f.config_dir).map_err(|e| err(&e))
}

#[tauri::command(async)]
pub fn qf_structure(f: State<'_, FoldersState>, source: PathBuf) -> CmdResult<folders::Structure> {
    if !folders::prefs(&f.config_dir).copy_structure {
        return Err("copying a structure is turned off in Settings".to_owned());
    }
    folders::structure(&source).map_err(|e| err(&e))
}

/// Plain text on the clipboard (a list copied from Excel, Notepad...).
#[tauri::command(async)]
pub fn qf_clipboard_text() -> Option<String> {
    samtix_platform::clipboard::text()
}

#[tauri::command(async)]
pub fn qf_save_templates(
    f: State<'_, FoldersState>,
    templates: Vec<folders::Template>,
) -> CmdResult<Vec<folders::Template>> {
    folders::save_templates(&f.config_dir, templates).map_err(|e| err(&e))
}

#[tauri::command(async)]
pub fn qf_snippet(kind: Snippet, arabic: bool) -> String {
    let now = files::local_time(std::time::SystemTime::now());
    samtix_rename_core::folders::snippet(kind, arabic, (now.year, now.month, now.day))
}

/// Open (or focus) the Quick Folders window for `target`.
#[tauri::command(async)]
pub fn open_folders(app: tauri::AppHandle, target: Option<PathBuf>) -> CmdResult<()> {
    crate::show_folders(&app, target).map_err(|e| err(&e))
}
