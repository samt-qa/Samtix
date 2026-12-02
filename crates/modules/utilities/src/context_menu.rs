//! "Analyze space with Samtix" in the Explorer context menu, on folders,
//! the background of an open folder and drives.
//!
//! The entry exists while the Disk space map is enabled and its
//! `context_menu` setting is on. The runner (module lifecycle) and the
//! settings window (right after saving) both call [`sync`]; registering is
//! idempotent. `samtix --uninstall` removes it with `apply(false, ..)`.

use std::path::Path;

use samtix_core::i18n::Localizer;
use samtix_core::settings::SettingsStore;
use samtix_platform::shell_menu::{self, ShellTarget, ShellVerb};
use serde_json::Value;

use crate::disk_map::{ID, default_settings};
use crate::{Page, launch_args, ui_exe};

/// Registry key of the verb (`HKCU\Software\Classes\Directory\shell\SamtixDiskMap`).
pub const VERB_KEY: &str = "SamtixDiskMap";

/// Where the entry appears.
pub const TARGETS: &[ShellTarget] = &[
    ShellTarget::Folders,
    ShellTarget::FolderBackground,
    ShellTarget::Drives,
];

/// Whether the settings ask for the menu entry.
pub fn wanted(module_enabled: bool, settings: &Value) -> bool {
    module_enabled
        && settings
            .get("context_menu")
            .and_then(Value::as_bool)
            .unwrap_or(true)
}

/// The verb for `language`.
pub fn verb(language: &str) -> Option<ShellVerb> {
    Some(ShellVerb {
        key: VERB_KEY.into(),
        label: Localizer::new(language).t("dm-shell-verb"),
        exe: ui_exe()?,
        args: launch_args(Page::DiskMap, None),
        multi_select: false,
    })
}

/// Add or remove the entry. `language` picks the menu text.
pub fn apply(want: bool, language: &str) -> samtix_platform::Result<()> {
    if !want {
        return shell_menu::unregister_for(VERB_KEY, TARGETS);
    }
    let verb = verb(language).ok_or_else(|| {
        samtix_platform::PlatformError::Os("cannot locate the utilities window".into())
    })?;
    if !verb.exe.exists() {
        tracing::warn!(
            "{} not found; the menu entry will not work",
            verb.exe.display()
        );
    }
    shell_menu::register_for(&verb, TARGETS)
}

/// Read `general.json` and `disk_map.json` from `config_dir` and make the
/// menu entry match. Returns whether the entry is wanted.
pub fn sync(config_dir: &Path) -> samtix_platform::Result<bool> {
    if !cfg!(windows) {
        return Ok(false);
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
    fn verb_opens_the_disk_map_page() {
        let v = verb("en").expect("verb");
        assert_eq!(v.label, "Analyze space with Samtix");
        assert_eq!(v.args, ["--page", "disk-map"]);
        assert!(v.exe.ends_with(crate::UI_EXE));
        let ar = verb("ar").expect("verb");
        assert!(ar.label.contains("Samtix") && ar.label != v.label);
    }
}
