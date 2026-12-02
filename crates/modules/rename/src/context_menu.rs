//! Explorer context-menu entries of the module:
//! - "Rename with Samtix" on files and folders (`context_menu` setting);
//! - "Create folders here…" on folders and on the background of an open
//!   folder (Quick Folders: `quick_folders` and `folders_context_menu`).
//!
//! An entry exists while the module is enabled and its settings are on.
//! Both the runner (module lifecycle) and the settings window (right after
//! saving, so it also works while the runner is not running) call [`sync`];
//! registering is idempotent. Shutting the runner down does not remove
//! them: the windows work on their own.

use std::path::{Path, PathBuf};

use samtix_core::i18n::Localizer;
use samtix_core::settings::SettingsStore;
use samtix_platform::shell_menu::{self, FILES_AND_FOLDERS, ShellTarget, ShellVerb};

/// Where "Create folders here…" appears: on a folder, and on the empty
/// area inside an open folder.
const FOLDER_TARGETS: &[ShellTarget] = &[ShellTarget::Folders, ShellTarget::FolderBackground];
use serde_json::Value;

use crate::{ID, default_settings};

/// Registry key of the rename verb (`HKCU\Software\Classes\*\shell\SamtixRename`).
pub const VERB_KEY: &str = "SamtixRename";

/// Registry key of the Quick Folders verb (`...\Directory\shell\SamtixNewFolders`).
pub const FOLDERS_VERB_KEY: &str = "SamtixNewFolders";

/// Command-line flag that opens the Quick Folders window for a folder.
pub const NEW_FOLDERS_FLAG: &str = "--new-folders";

/// File name of the rename window, next to the runner and settings exes.
pub const UI_EXE: &str = if cfg!(windows) {
    "samtix-rename.exe"
} else {
    "samtix-rename"
};

/// The rename window next to the current executable.
pub fn ui_exe() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(UI_EXE))
}

fn flag(settings: &Value, key: &str) -> bool {
    settings.get(key).and_then(Value::as_bool).unwrap_or(true)
}

/// Which entries the settings ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Wanted {
    pub rename: bool,
    pub folders: bool,
}

impl Wanted {
    /// Nothing (uninstall, module off).
    pub const NONE: Wanted = Wanted {
        rename: false,
        folders: false,
    };
}

/// Whether the settings ask for the rename entry.
pub fn wanted(module_enabled: bool, settings: &Value) -> bool {
    module_enabled && flag(settings, "context_menu")
}

/// Whether the settings ask for the "Create folders here" entry.
pub fn wanted_folders(module_enabled: bool, settings: &Value) -> bool {
    module_enabled && flag(settings, "quick_folders") && flag(settings, "folders_context_menu")
}

fn register(
    targets: &[ShellTarget],
    key: &str,
    label_id: &str,
    args: Vec<String>,
    language: &str,
) -> samtix_platform::Result<()> {
    let exe = ui_exe().ok_or_else(|| {
        samtix_platform::PlatformError::Os("cannot locate the rename window".into())
    })?;
    if !exe.exists() {
        tracing::warn!("{} not found; the menu entry will not work", exe.display());
    }
    let verb = ShellVerb {
        key: key.into(),
        label: Localizer::new(language).t(label_id),
        exe,
        args,
        multi_select: key == VERB_KEY,
    };
    shell_menu::register_for(&verb, targets)
}

/// Add or remove the entries. `language` picks the menu text.
pub fn apply(want: Wanted, language: &str) -> samtix_platform::Result<()> {
    let rename = if want.rename {
        register(
            FILES_AND_FOLDERS,
            VERB_KEY,
            "rename-shell-verb",
            Vec::new(),
            language,
        )
    } else {
        shell_menu::unregister(VERB_KEY)
    };
    let folders = if want.folders {
        register(
            FOLDER_TARGETS,
            FOLDERS_VERB_KEY,
            "folders-shell-verb",
            vec![NEW_FOLDERS_FLAG.to_owned()],
            language,
        )
    } else {
        shell_menu::unregister_for(FOLDERS_VERB_KEY, FOLDER_TARGETS)
    };
    rename.and(folders)
}

/// Read `general.json` and `rename.json` from `config_dir` and make the
/// menu entries match. Returns what is wanted.
pub fn sync(config_dir: &Path) -> samtix_platform::Result<Wanted> {
    if !cfg!(windows) {
        return Ok(Wanted::NONE); // no file-manager integration elsewhere yet
    }
    let store = SettingsStore::new(config_dir);
    let general = store.load_general().unwrap_or_default();
    let defaults = default_settings();
    let settings = store.load_module(ID, &defaults, &[]).unwrap_or(defaults);
    let on = general.is_enabled(ID);
    let want = Wanted {
        rename: wanted(on, &settings),
        folders: wanted_folders(on, &settings),
    };
    apply(want, &general.language)?;
    Ok(want)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn wanted_follows_settings() {
        assert!(wanted(true, &json!({"context_menu": true})));
        assert!(wanted(true, &json!({})));
        assert!(!wanted(true, &json!({"context_menu": false})));
        assert!(!wanted(false, &json!({"context_menu": true})));
    }

    #[test]
    fn folders_entry_needs_both_switches() {
        assert!(wanted_folders(true, &json!({})));
        assert!(wanted_folders(true, &default_settings()));
        assert!(!wanted_folders(true, &json!({"quick_folders": false})));
        assert!(!wanted_folders(
            true,
            &json!({"folders_context_menu": false})
        ));
        assert!(!wanted_folders(false, &json!({})));
        // Independent of the rename entry.
        assert!(wanted_folders(true, &json!({"context_menu": false})));
    }

    #[test]
    fn label_is_translated() {
        assert_eq!(
            Localizer::new("en").t("rename-shell-verb"),
            "Rename with Samtix"
        );
        assert_ne!(
            Localizer::new("ar").t("rename-shell-verb"),
            "rename-shell-verb"
        );
        assert_eq!(
            Localizer::new("en").t("folders-shell-verb"),
            "Create folders here…"
        );
        assert_ne!(
            Localizer::new("ar").t("folders-shell-verb"),
            "folders-shell-verb"
        );
    }
}
