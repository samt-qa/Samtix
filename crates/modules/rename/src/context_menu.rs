//! "Rename with Samtix" in the Explorer context menu.
//!
//! The entry exists while the module is enabled and its `context_menu`
//! setting is on. Both the runner (module lifecycle) and the settings window
//! (right after saving, so it also works while the runner is not running)
//! call [`sync`]; registering is idempotent. Shutting the runner down does
//! not remove it: the rename window works on its own.

use std::path::{Path, PathBuf};

use samtix_core::i18n::Localizer;
use samtix_core::settings::SettingsStore;
use samtix_platform::shell_menu::{self, ShellVerb};
use serde_json::Value;

use crate::{ID, default_settings};

/// Registry key of the verb (`HKCU\Software\Classes\*\shell\SamtixRename`).
pub const VERB_KEY: &str = "SamtixRename";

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

/// Whether the settings ask for the menu entry.
pub fn wanted(module_enabled: bool, settings: &Value) -> bool {
    module_enabled
        && settings
            .get("context_menu")
            .and_then(Value::as_bool)
            .unwrap_or(true)
}

/// Add or remove the entry. `language` picks the menu text.
pub fn apply(want: bool, language: &str) -> samtix_platform::Result<()> {
    if !want {
        return shell_menu::unregister(VERB_KEY);
    }
    let exe = ui_exe().ok_or_else(|| {
        samtix_platform::PlatformError::Os("cannot locate the rename window".into())
    })?;
    if !exe.exists() {
        tracing::warn!("{} not found; the menu entry will not work", exe.display());
    }
    let label = Localizer::new(language).t("rename-shell-verb");
    shell_menu::register(&ShellVerb {
        key: VERB_KEY.into(),
        label,
        exe,
        args: Vec::new(),
    })
}

/// Read `general.json` and `rename.json` from `config_dir` and make the
/// menu entry match. Returns whether the entry is wanted.
pub fn sync(config_dir: &Path) -> samtix_platform::Result<bool> {
    if !cfg!(windows) {
        return Ok(false); // no file-manager integration elsewhere yet
    }
    let store = SettingsStore::new(config_dir);
    let general = store.load_general().unwrap_or_default();
    let defaults = default_settings();
    let settings = store.load_module(ID, &defaults, &[]).unwrap_or(defaults);
    let want = wanted(general.is_enabled(ID), &settings);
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
    fn label_is_translated() {
        assert_eq!(
            Localizer::new("en").t("rename-shell-verb"),
            "Rename with Samtix"
        );
        assert_ne!(
            Localizer::new("ar").t("rename-shell-verb"),
            "rename-shell-verb"
        );
    }
}
