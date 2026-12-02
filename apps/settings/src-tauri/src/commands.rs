//! Tauri commands: thin wrappers over [`crate::backend`]. Every command runs
//! off the UI thread (`async`) because the IPC ping and file I/O may block.

use std::path::PathBuf;
use std::sync::Mutex;

use samtix_core::settings::GeneralSettings;
use serde_json::Value;
use tauri::State;

use crate::backend::{
    self, AppState, Backend, HotkeyCheck, ImportPreview, IpcRunner, RuntimeState,
};

pub struct Shared {
    pub backend: Backend<IpcRunner>,
    /// `--page` from the command line, handed to the UI once.
    pub initial_page: Mutex<Option<String>>,
}

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn err_chain(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[tauri::command(async)]
pub fn load_state(s: State<'_, Shared>) -> AppState {
    let page = s.initial_page.lock().ok().and_then(|mut p| p.take());
    s.backend.state(page)
}

#[tauri::command(async)]
pub fn load_runtime(s: State<'_, Shared>) -> RuntimeState {
    s.backend.runtime()
}

#[tauri::command(async)]
pub fn save_general(s: State<'_, Shared>, general: GeneralSettings) -> CmdResult<()> {
    s.backend.save_general(&general).map_err(err_chain)?;
    sync_rename_menu(&s);
    sync_disk_map_menu(&s);
    Ok(())
}

#[tauri::command(async)]
pub fn save_module(s: State<'_, Shared>, id: String, settings: Value) -> CmdResult<()> {
    s.backend.save_module(&id, &settings).map_err(err_chain)?;
    if id == samtix_module_rename::ID {
        sync_rename_menu(&s);
    }
    if id == samtix_module_utilities::disk_map::ID {
        sync_disk_map_menu(&s);
    }
    Ok(())
}

/// Same for "Analyze space with Samtix" (Disk space map).
fn sync_disk_map_menu(s: &Shared) {
    if let Err(e) = samtix_module_utilities::context_menu::sync(s.backend.config_dir()) {
        tracing::warn!("disk map context menu: {e}");
    }
}

/// Keep the Explorer "Rename with Samtix" entry in line with the settings,
/// also when the runner is not running (Bulk Rename, Phase 4).
fn sync_rename_menu(s: &Shared) {
    if let Err(e) = samtix_module_rename::context_menu::sync(s.backend.config_dir()) {
        tracing::warn!("rename context menu: {e}");
    }
}

#[tauri::command(async)]
pub fn check_hotkey(hotkey: String) -> HotkeyCheck {
    backend::check_hotkey(&hotkey, samtix_platform::hotkey_available)
}

#[tauri::command(async)]
pub fn open_config_dir(s: State<'_, Shared>) -> CmdResult<()> {
    let dir = s.backend.config_dir();
    std::fs::create_dir_all(dir).map_err(err)?;
    samtix_platform::open_path(dir).map_err(err)
}

#[tauri::command(async)]
pub fn export_settings(s: State<'_, Shared>, path: PathBuf) -> CmdResult<()> {
    backend::check_settings_path(&path).map_err(err_chain)?;
    s.backend.export(&path).map_err(err_chain)
}

/// Privacy-relevant changes an import of `path` would make, asked before
/// [`import_settings`].
#[tauri::command(async)]
pub fn preview_import(s: State<'_, Shared>, path: PathBuf) -> CmdResult<ImportPreview> {
    backend::check_settings_path(&path).map_err(err_chain)?;
    s.backend.preview_import(&path).map_err(err_chain)
}

#[tauri::command(async)]
pub fn import_settings(s: State<'_, Shared>, path: PathBuf) -> CmdResult<AppState> {
    backend::check_settings_path(&path).map_err(err_chain)?;
    s.backend.import(&path).map_err(err_chain)?;
    // The import may have changed the context-menu switches too.
    sync_rename_menu(&s);
    sync_disk_map_menu(&s);
    Ok(s.backend.state(None))
}

/// Run a tool action in the runner (Home page, quick access). `false` when
/// the runner is not running; an error for an unknown module or a malformed
/// action name.
#[tauri::command(async)]
pub fn run_action(s: State<'_, Shared>, module: String, action: String) -> CmdResult<bool> {
    s.backend.run_action(&module, &action).map_err(err_chain)
}

/// Open the Bulk Rename window (it is not a runner action: the window works
/// on its own).
#[tauri::command(async)]
pub fn open_rename() -> CmdResult<()> {
    let exe = samtix_module_rename::context_menu::ui_exe()
        .filter(|p| p.is_file())
        .ok_or_else(|| "samtix-rename not found".to_owned())?;
    std::process::Command::new(exe).spawn().map_err(err)?;
    Ok(())
}

/// Start the runner when the user asks for it from the "not running" banner.
#[tauri::command(async)]
pub fn start_runner() -> CmdResult<()> {
    let exe = backend::runner_exe().ok_or_else(|| "samtix not found".to_owned())?;
    std::process::Command::new(exe).spawn().map_err(err)?;
    Ok(())
}
