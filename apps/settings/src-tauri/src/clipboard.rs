//! Clipboard sync pairing and paired devices. Pairing runs here (the
//! settings app is open while the user pairs); the runner reads the result
//! from the encrypted key file.

use std::path::Path;
use std::sync::Mutex;

use samtix_clipboard_core::config::Config;
use samtix_core::module::Module;
use samtix_core::settings::SettingsStore;
use samtix_module_clipboard::sync::pair::{self, DeviceInfo, PairHost, PairState};
use samtix_module_clipboard::{Clipboard, ID, device_name};
use serde::Serialize;
use tauri::State;

use crate::commands::Shared;

type CmdResult<T> = Result<T, String>;

/// The code currently shown, if any.
static HOST: Mutex<Option<PairHost>> = Mutex::new(None);

fn this_device(dir: &Path) -> String {
    let defaults = Clipboard::new().default_settings();
    let settings = SettingsStore::new(dir)
        .load_module(ID, &defaults, &[])
        .unwrap_or(defaults);
    device_name(&Config::from_settings(&settings))
}

#[derive(Debug, Serialize)]
pub struct Devices {
    /// The name other PCs see.
    pub this_device: String,
    pub devices: Vec<DeviceInfo>,
}

#[tauri::command(async)]
pub fn clipboard_devices(s: State<'_, Shared>) -> CmdResult<Devices> {
    let dir = s.backend.config_dir();
    Ok(Devices {
        this_device: this_device(dir),
        devices: pair::devices(dir).map_err(|e| e.to_string())?,
    })
}

#[tauri::command(async)]
pub fn clipboard_unpair(s: State<'_, Shared>, id: String) -> CmdResult<bool> {
    pair::unpair(s.backend.config_dir(), &id).map_err(|e| e.to_string())
}

/// Show a new pairing code (replacing any previous one).
#[tauri::command(async)]
pub fn clipboard_pair_host(s: State<'_, Shared>) -> CmdResult<PairState> {
    let dir = s.backend.config_dir();
    let mut slot = HOST.lock().map_err(|_| "busy".to_owned())?;
    if let Some(old) = slot.take() {
        old.cancel();
    }
    let host = pair::host_in(dir, this_device(dir)).map_err(|e| e.to_string())?;
    let state = host.state();
    *slot = Some(host);
    Ok(state)
}

#[tauri::command(async)]
pub fn clipboard_pair_status() -> PairState {
    HOST.lock()
        .ok()
        .and_then(|h| h.as_ref().map(PairHost::state))
        .unwrap_or(PairState::Cancelled)
}

#[tauri::command(async)]
pub fn clipboard_pair_cancel() {
    if let Some(h) = HOST.lock().ok().and_then(|mut h| h.take()) {
        h.cancel();
    }
}

/// Pair with the PC showing `code`; returns its name.
#[tauri::command(async)]
pub fn clipboard_pair_join(s: State<'_, Shared>, code: String) -> CmdResult<String> {
    let dir = s.backend.config_dir();
    pair::join_in(dir, &code, &this_device(dir)).map_err(|e| e.to_string())
}
