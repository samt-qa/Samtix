//! Bulk Rename module (runner side): owns the Explorer context-menu entry.
//! The engine is `samtix-rename-core`, the file-system glue is [`files`] and
//! the window is `apps/rename-ui` (`samtix-rename.exe`).
//!
//! Ported behaviour comes from PowerToys `src/modules/powerrename/`
//! (`dll/` for the shell entry, `lib/` for the engine).

pub mod context_menu;
pub mod files;

use std::path::PathBuf;

use samtix_core::module::{Module, ModuleContext, Os, Result};
use samtix_core::settings::SettingsStore;
use serde_json::{Value, json};

pub const ID: &str = "rename";

/// Undo journal of the last rename, in the settings folder.
pub const JOURNAL_FILE: &str = "rename-undo.json";
/// Last options and search/replace history of the rename window.
pub const UI_STATE_FILE: &str = "rename-ui.json";

/// Settings of the rename window, edited on the Bulk Rename page of the
/// settings window:
/// - `drag_drop`: dropping files and folders on the window adds them;
/// - `paste`: Ctrl+V and the "Paste" button add files copied in File
///   Explorer (or paths copied as text);
/// - `subfolder_levels`: the "Subfolder levels" a new rename starts with
///   (0 = all levels, see `samtix_rename_core::Options::subfolder_levels`).
///
/// Quick Folders (the "Create folders" window, same exe):
/// - `quick_folders`: the feature as a whole (window, button, menu entry);
/// - `folders_context_menu`: "Create folders here…" in File Explorer;
/// - `folders_series`: `{1..10}`-style series in the text;
/// - `folders_templates`: built-in and saved templates;
/// - `folder_templates`: the saved templates, `[{ "name", "text" }]`;
/// - `folders_paste`: the "Paste list" button;
/// - `folders_copy_structure`: copying the folders of an existing folder;
/// - `folders_open_after`: "Open the folder after creating" starts on.
pub fn default_settings() -> Value {
    json!({
        "context_menu": true,
        "remember_last": true,
        "max_history": 20,
        "drag_drop": true,
        "paste": true,
        "subfolder_levels": 0,
        "quick_folders": true,
        "folders_context_menu": true,
        "folders_series": true,
        "folders_templates": true,
        "folder_templates": [],
        "folders_paste": true,
        "folders_copy_structure": true,
        "folders_open_after": true
    })
}

#[derive(Debug, Default)]
pub struct Rename {
    enabled: bool,
    config_dir: Option<PathBuf>,
}

impl Rename {
    pub fn new() -> Self {
        Self::default()
    }

    fn sync_menu(&self) {
        let Some(dir) = &self.config_dir else { return };
        if let Err(e) = context_menu::sync(dir) {
            tracing::warn!("rename: context menu update failed: {e}");
        }
    }
}

impl Module for Rename {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        default_settings()
    }

    fn enable(&mut self, ctx: &ModuleContext, _settings: &Value) -> Result<()> {
        self.enabled = true;
        self.config_dir = Some(ctx.config_dir.clone());
        self.sync_menu();
        Ok(())
    }

    /// Called both when the user turns the module off and when the runner
    /// exits. `sync` reads `general.json`, so the entry is removed only in
    /// the first case.
    fn disable(&mut self) -> Result<()> {
        self.enabled = false;
        if let Some(dir) = &self.config_dir {
            let general = SettingsStore::new(dir).load_general().unwrap_or_default();
            if !general.is_enabled(ID) {
                self.sync_menu();
            }
        }
        Ok(())
    }

    fn on_settings_changed(&mut self, _settings: &Value) -> Result<()> {
        if self.enabled {
            self.sync_menu();
        }
        Ok(())
    }

    fn on_hotkey(&mut self, _action: &str) -> Result<()> {
        Ok(())
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }
}
