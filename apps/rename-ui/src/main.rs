//! Samtix Bulk Rename window (Tauri 2 + React + TypeScript).
//!
//! Started by the Explorer context menu (`samtix-rename.exe "<path>"`), once
//! per selected item when Explorer decides so. The first process owns the
//! window; later launches forward their paths to it (single-instance plugin)
//! and exit, and the window merges paths that arrive close together into one
//! list. PowerToys equivalent: `src/modules/powerrename/PowerRenameUILib/`
//! and the shell extension in `src/modules/powerrename/dll/`.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod commands;
mod session;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::Context;
use tauri::{Emitter, Manager};

use crate::commands::Shared;
use crate::session::Session;

/// How long to wait for more forwarded launches before re-listing.
const MERGE_WINDOW: Duration = Duration::from_millis(150);

/// Paths in a command line (everything after the exe that is not a flag),
/// made absolute against the launching process's folder.
fn paths_from_args(args: &[String], cwd: &Path) -> Vec<PathBuf> {
    args.iter()
        .skip(1)
        .filter(|a| !a.starts_with("--") && !a.is_empty())
        .map(|a| {
            let p = PathBuf::from(a);
            if p.is_absolute() { p } else { cwd.join(p) }
        })
        .collect()
}

fn main() -> anyhow::Result<()> {
    let dir = samtix_platform::config_dir().context("no settings folder")?;
    let args: Vec<String> = std::env::args().collect();
    let cwd = std::env::current_dir().unwrap_or_default();
    let (tx, rx) = mpsc::channel::<Vec<PathBuf>>();

    tauri::Builder::default()
        // Must be the first plugin: a second launch hands over its paths
        // and exits before anything else runs.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let paths = paths_from_args(&argv, Path::new(&cwd));
            if let Some(fwd) = app.try_state::<Forward>()
                && let Ok(tx) = fwd.0.lock()
            {
                let _ = tx.send(paths);
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(Shared {
            session: Mutex::new(Session::new(dir, paths_from_args(&args, &cwd))),
        })
        .manage(Forward(Mutex::new(tx)))
        .invoke_handler(tauri::generate_handler![
            commands::startup,
            commands::preview,
            commands::apply,
            commands::undo,
            commands::add_paths,
            commands::items,
            commands::remember,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            std::thread::spawn(move || merge_forwarded(&handle, &rx));
            // The window starts hidden and the UI shows it after the first
            // themed paint. Safety net if that never happens.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(2000));
                if let Some(w) = handle.get_webview_window("main")
                    && !w.is_visible().unwrap_or(true)
                {
                    let _ = w.show();
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .context("rename window failed")
}

/// Sender for paths from forwarded launches.
struct Forward(Mutex<mpsc::Sender<Vec<PathBuf>>>);

/// Collect forwarded paths until launches stop for [`MERGE_WINDOW`], then
/// add them in one go and tell the UI.
fn merge_forwarded(app: &tauri::AppHandle, rx: &mpsc::Receiver<Vec<PathBuf>>) {
    while let Ok(first) = rx.recv() {
        let mut batch = first;
        while let Ok(more) = rx.recv_timeout(MERGE_WINDOW) {
            batch.extend(more);
        }
        let changed = app
            .state::<Shared>()
            .session
            .lock()
            .map(|mut s| s.add_paths(batch))
            .unwrap_or(false);
        if changed {
            let _ = app.emit("items-changed", ());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_to_paths() {
        let a = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let (cwd, abs) = if cfg!(windows) {
            (Path::new(r"C:\work"), r"C:\x\a.txt")
        } else {
            (Path::new("/work"), "/x/a.txt")
        };
        assert_eq!(
            paths_from_args(&a(&["exe", abs, "--flag", "rel.txt"]), cwd),
            [PathBuf::from(abs), cwd.join("rel.txt")]
        );
        assert!(paths_from_args(&a(&["exe"]), cwd).is_empty());
    }
}
