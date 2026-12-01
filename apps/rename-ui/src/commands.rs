//! Tauri commands: thin wrappers over [`crate::session::Session`]. They run
//! off the UI thread (`async`) because listing and renaming touch the disk.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use samtix_rename_core::Options;
use tauri::State;

use crate::session::{ItemRow, PreviewResult, RunResult, Session, Startup};

pub struct Shared {
    pub session: Mutex<Session>,
}

type CmdResult<T> = Result<T, String>;

fn lock<'a>(s: &'a State<'_, Shared>) -> CmdResult<MutexGuard<'a, Session>> {
    s.session
        .lock()
        .map_err(|_| "internal state poisoned".to_owned())
}

#[tauri::command(async)]
pub fn startup(s: State<'_, Shared>) -> CmdResult<Startup> {
    Ok(lock(&s)?.startup())
}

#[tauri::command(async)]
pub fn items(s: State<'_, Shared>) -> CmdResult<Vec<ItemRow>> {
    Ok(lock(&s)?.rows())
}

#[tauri::command(async)]
pub fn add_paths(s: State<'_, Shared>, paths: Vec<PathBuf>) -> CmdResult<Vec<ItemRow>> {
    let mut session = lock(&s)?;
    session.add_paths(paths);
    Ok(session.rows())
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
