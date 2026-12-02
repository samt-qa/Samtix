//! Samtix settings window (Tauri 2 + React + TypeScript).
//!
//! Started on demand by the runner (`samtix-settings --page <id>`) and gone for
//! good when its window closes, like PowerToys `src/settings-ui/` which the
//! page layout follows (`Settings.UI/SettingsXAML/Views/GeneralPage.xaml`,
//! `ShellPage.xaml` navigation). A second launch focuses the open window and
//! switches to the requested page instead of opening another one.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod backend;
mod clipboard;
mod color;
mod commands;
mod webview_mem;

use std::sync::Mutex;
use std::time::Duration;

use anyhow::Context;
use samtix_core::settings::SettingsStore;
use tauri::{Emitter, Manager};

/// `--page <id>` from an argument list.
fn page_arg(args: &[String]) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == "--page")
        .map(|w| w[1].clone())
}

fn main() -> anyhow::Result<()> {
    let dir = samtix_platform::config_dir().context("no settings folder")?;
    let args: Vec<String> = std::env::args().collect();
    let shared = commands::Shared {
        backend: backend::Backend::new(
            SettingsStore::new(dir),
            backend::builtin_modules(),
            backend::IpcRunner,
        ),
        initial_page: Mutex::new(page_arg(&args)),
    };

    tauri::Builder::default()
        // Must be the first plugin: a second launch exits before anything else runs.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            if let Some(page) = page_arg(&argv) {
                let _ = app.emit("navigate", page);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(shared)
        .invoke_handler(tauri::generate_handler![
            commands::load_state,
            commands::load_runtime,
            commands::save_general,
            commands::save_module,
            commands::check_hotkey,
            commands::open_config_dir,
            commands::export_settings,
            commands::import_settings,
            commands::preview_import,
            commands::start_runner,
            commands::run_action,
            commands::open_rename,
            color::color_history,
            color::color_history_edit,
            color::color_info,
            color::color_from_hsl,
            color::color_preview,
            color::color_contrast,
            color::copy_text,
            clipboard::clipboard_devices,
            clipboard::clipboard_unpair,
            clipboard::clipboard_pair_host,
            clipboard::clipboard_pair_status,
            clipboard::clipboard_pair_cancel,
            clipboard::clipboard_pair_join,
        ])
        .setup(|app| {
            // The window starts hidden and the UI shows it after the first
            // themed paint (no white flash). Safety net if that never happens.
            if let Some(w) = app.get_webview_window("main") {
                webview_mem::trim_when_minimized(&w);
            }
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
        .context("settings window failed")
}

#[cfg(test)]
mod tests {
    use super::page_arg;

    #[test]
    fn reads_page_argument() {
        let a = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            page_arg(&a(&["x", "--page", "rename"])).as_deref(),
            Some("rename")
        );
        assert_eq!(page_arg(&a(&["x", "--page"])), None);
        assert_eq!(page_arg(&a(&["x"])), None);
    }
}
