//! Samtix Bulk Rename window (Tauri 2 + React + TypeScript), and the Quick
//! Folders window ("Create folders") served by the same exe.
//!
//! Started by the Explorer context menu (`samtix-rename.exe "<path>"`), once
//! per selected item when Explorer decides so. The first process owns the
//! windows; later launches forward their arguments to it (single-instance
//! plugin) and exit, and the rename window merges paths that arrive close
//! together into one list. `samtix-rename.exe --new-folders "<folder>"`
//! ("Create folders here…") opens the Quick Folders window instead.
//! PowerToys equivalent: `src/modules/powerrename/PowerRenameUILib/` and the
//! shell extension in `src/modules/powerrename/dll/`.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod commands;
mod folders;
mod session;
mod webview_mem;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::Context;
use samtix_module_rename::context_menu::NEW_FOLDERS_FLAG;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::commands::{FoldersState, Shared};
use crate::session::Session;

/// How long to wait for more forwarded launches before re-listing.
const MERGE_WINDOW: Duration = Duration::from_millis(150);

/// Window labels (also listed in `capabilities/default.json`).
const MAIN: &str = "main";
const FOLDERS: &str = "folders";

fn absolute(p: PathBuf, cwd: &Path) -> PathBuf {
    if p.is_absolute() { p } else { cwd.join(p) }
}

/// Paths in a command line (everything after the exe that is not a flag or
/// the folder after `--new-folders`), made absolute against the launching
/// process's folder.
fn paths_from_args(args: &[String], cwd: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == NEW_FOLDERS_FLAG {
            it.next();
        } else if !a.starts_with("--") && !a.is_empty() {
            out.push(absolute(PathBuf::from(a), cwd));
        }
    }
    out
}

/// `None` without `--new-folders`; otherwise the folder after it, if any.
fn folders_target(args: &[String], cwd: &Path) -> Option<Option<PathBuf>> {
    let i = args.iter().position(|a| a == NEW_FOLDERS_FLAG)?;
    Some(
        args.get(i + 1)
            .filter(|a| !a.starts_with("--") && !a.trim().is_empty())
            .map(|a| absolute(folders::clean_target(a), cwd)),
    )
}

/// The window is created hidden and the page shows it after its first
/// themed paint. Safety net if that never happens.
fn show_later(app: &AppHandle, label: &'static str) {
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(2000));
        if let Some(w) = handle.get_webview_window(label)
            && !w.is_visible().unwrap_or(true)
        {
            let _ = w.show();
        }
    });
}

fn focus(w: &tauri::WebviewWindow) {
    let _ = w.unminimize();
    let _ = w.set_focus();
}

/// Open (or focus) the rename window.
fn show_main(app: &AppHandle) -> anyhow::Result<()> {
    if let Some(w) = app.get_webview_window(MAIN) {
        focus(&w);
        return Ok(());
    }
    let w = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("rename.html".into()))
        .title("Samtix")
        .inner_size(1180.0, 740.0)
        .min_inner_size(860.0, 560.0)
        .center()
        .visible(false)
        .additional_browser_args(webview_mem::BROWSER_ARGS)
        .build()
        .context("creating the rename window")?;
    webview_mem::trim_when_minimized(&w);
    show_later(app, MAIN);
    Ok(())
}

/// Open (or focus) the Quick Folders window for `target`.
pub(crate) fn show_folders(app: &AppHandle, target: Option<PathBuf>) -> anyhow::Result<()> {
    if let Some(state) = app.try_state::<FoldersState>()
        && let Ok(mut t) = state.target.lock()
        && target.is_some()
    {
        t.clone_from(&target);
    }
    if let Some(w) = app.get_webview_window(FOLDERS) {
        if let Some(t) = &target {
            let _ = w.emit("folders-target", t.to_string_lossy());
        }
        focus(&w);
        return Ok(());
    }
    let w = WebviewWindowBuilder::new(app, FOLDERS, WebviewUrl::App("folders.html".into()))
        .title("Samtix")
        .inner_size(1060.0, 720.0)
        .min_inner_size(780.0, 540.0)
        .center()
        .visible(false)
        .additional_browser_args(webview_mem::BROWSER_ARGS)
        .build()
        .context("creating the folders window")?;
    webview_mem::trim_when_minimized(&w);
    show_later(app, FOLDERS);
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let dir = samtix_platform::config_dir().context("no settings folder")?;
    let args: Vec<String> = std::env::args().collect();
    let cwd = std::env::current_dir().unwrap_or_default();
    let (tx, rx) = mpsc::channel::<Vec<PathBuf>>();
    let start_folders = folders_target(&args, &cwd);

    tauri::Builder::default()
        // Must be the first plugin: a second launch hands over its arguments
        // and exits before anything else runs.
        .plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
            let cwd = Path::new(&cwd);
            if let Some(target) = folders_target(&argv, cwd) {
                if let Err(e) = show_folders(app, target) {
                    tracing::warn!("{e:#}");
                }
                return;
            }
            let paths = paths_from_args(&argv, cwd);
            if let Some(fwd) = app.try_state::<Forward>()
                && let Ok(tx) = fwd.0.lock()
            {
                let _ = tx.send(paths);
            }
            if let Err(e) = show_main(app) {
                tracing::warn!("{e:#}");
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(Shared {
            session: Mutex::new(Session::new(dir.clone(), paths_from_args(&args, &cwd))),
        })
        .manage(FoldersState {
            config_dir: dir,
            target: Mutex::new(start_folders.clone().flatten()),
        })
        .manage(Forward(Mutex::new(tx)))
        .invoke_handler(tauri::generate_handler![
            commands::startup,
            commands::preview,
            commands::apply,
            commands::undo,
            commands::add_paths,
            commands::paste_paths,
            commands::prefs,
            commands::items,
            commands::remember,
            commands::qf_startup,
            commands::qf_prefs,
            commands::qf_preview,
            commands::qf_create,
            commands::qf_undo,
            commands::qf_structure,
            commands::qf_clipboard_text,
            commands::qf_save_templates,
            commands::qf_snippet,
            commands::open_folders,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            std::thread::spawn(move || merge_forwarded(&handle, &rx));
            match start_folders {
                Some(target) => show_folders(app.handle(), target)?,
                None => show_main(app.handle())?,
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .context("rename window failed")
}

/// Sender for paths from forwarded launches.
struct Forward(Mutex<mpsc::Sender<Vec<PathBuf>>>);

/// Collect forwarded paths until launches stop for [`MERGE_WINDOW`], then
/// add them in one go and tell the UI.
fn merge_forwarded(app: &AppHandle, rx: &mpsc::Receiver<Vec<PathBuf>>) {
    while let Ok(first) = rx.recv() {
        let mut batch = first;
        while let Ok(more) = rx.recv_timeout(MERGE_WINDOW) {
            batch.extend(more);
        }
        let changed = app.state::<Shared>().add(batch).is_ok_and(|r| r.added > 0);
        if changed {
            let _ = app.emit("items-changed", ());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    fn fixture() -> (&'static Path, &'static str) {
        if cfg!(windows) {
            (Path::new(r"C:\work"), r"C:\x\a.txt")
        } else {
            (Path::new("/work"), "/x/a.txt")
        }
    }

    #[test]
    fn args_to_paths() {
        let (cwd, abs) = fixture();
        assert_eq!(
            paths_from_args(&a(&["exe", abs, "--flag", "rel.txt"]), cwd),
            [PathBuf::from(abs), cwd.join("rel.txt")]
        );
        assert!(paths_from_args(&a(&["exe"]), cwd).is_empty());
        // The folder after --new-folders is not a rename selection.
        assert!(paths_from_args(&a(&["exe", "--new-folders", abs]), cwd).is_empty());
    }

    #[test]
    fn new_folders_flag() {
        let (cwd, abs) = fixture();
        assert_eq!(folders_target(&a(&["exe", abs]), cwd), None);
        assert_eq!(
            folders_target(&a(&["exe", "--new-folders", abs]), cwd),
            Some(Some(PathBuf::from(abs)))
        );
        assert_eq!(
            folders_target(&a(&["exe", "--new-folders"]), cwd),
            Some(None)
        );
        assert_eq!(
            folders_target(&a(&["exe", "--new-folders", "sub"]), cwd),
            Some(Some(cwd.join("sub")))
        );
    }
}
