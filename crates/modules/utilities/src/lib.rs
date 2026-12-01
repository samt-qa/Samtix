//! Runner side of the on-demand utilities: Disk space map, Port Inspector
//! and Timers. Each is a [`Module`] that only owns a shortcut and a tray
//! entry; the windows live in `apps/utilities-ui` (`samtix-utilities.exe`),
//! which is started on demand and exits when its window closes. While a
//! module is enabled it costs one registered hotkey and nothing else.
//!
//! The Disk space map also owns the "Analyze space with Samtix" Explorer
//! entry ([`context_menu`]).

pub mod context_menu;

use std::path::PathBuf;

use samtix_core::module::{HotkeyBinding, Module, ModuleContext, Os, Result, TrayAction};
use samtix_core::settings::SettingsStore;
use serde_json::{Value, json};

/// The utilities window, next to the runner and settings executables.
pub const UI_EXE: &str = if cfg!(windows) {
    "samtix-utilities.exe"
} else {
    "samtix-utilities"
};

pub const ACTION_OPEN: &str = "open";

/// The utilities window next to the current executable.
pub fn ui_exe() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join(UI_EXE))
}

/// Pages of the utilities window (`samtix-utilities --page <page>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    DiskMap,
    Ports,
    Timers,
}

impl Page {
    pub const ALL: [Page; 3] = [Page::DiskMap, Page::Ports, Page::Timers];

    pub fn as_str(self) -> &'static str {
        match self {
            Page::DiskMap => "disk-map",
            Page::Ports => "ports",
            Page::Timers => "timers",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == s)
    }

    /// Settings id of the module that owns the page.
    pub fn module_id(self) -> &'static str {
        match self {
            Page::DiskMap => disk_map::ID,
            Page::Ports => port_inspector::ID,
            Page::Timers => timers::ID,
        }
    }
}

/// Command-line arguments that open `page`, optionally on `path`.
pub fn launch_args(page: Page, path: Option<&str>) -> Vec<String> {
    let mut args = vec!["--page".to_owned(), page.as_str().to_owned()];
    if let Some(p) = path {
        args.push(p.to_owned());
    }
    args
}

/// Start (or, through single-instance forwarding, focus) the window.
pub fn launch(page: Page) -> std::io::Result<()> {
    let exe = ui_exe()
        .filter(|e| e.is_file())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, UI_EXE))?;
    std::process::Command::new(exe)
        .args(launch_args(page, None))
        .spawn()
        .map(drop)
}

fn bool_or(s: &Value, key: &str, default: bool) -> bool {
    s.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn hotkey(settings: &Value, default: &str) -> Vec<HotkeyBinding> {
    settings
        .get("hotkey")
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .or_else(|| default.parse().ok())
        .map(|hotkey| HotkeyBinding {
            action: ACTION_OPEN,
            hotkey,
        })
        .into_iter()
        .collect()
}

fn tray(settings: &Value, label: &'static str) -> Vec<TrayAction> {
    if bool_or(settings, "tray_entry", true) {
        vec![TrayAction {
            action: ACTION_OPEN,
            label,
        }]
    } else {
        Vec::new()
    }
}

/// A tool that opens a page of the utilities window.
#[derive(Debug)]
struct Launcher {
    page: Page,
    default_hotkey: &'static str,
    tray_label: &'static str,
    enabled: bool,
}

impl Launcher {
    const fn new(page: Page, default_hotkey: &'static str, tray_label: &'static str) -> Self {
        Self {
            page,
            default_hotkey,
            tray_label,
            enabled: false,
        }
    }

    fn open(&self) {
        if !self.enabled {
            return;
        }
        match launch(self.page) {
            Ok(()) => tracing::info!(page = self.page.as_str(), "utilities window started"),
            Err(e) => tracing::error!("cannot start {UI_EXE} ({}): {e}", self.page.as_str()),
        }
    }
}

macro_rules! launcher_module {
    ($ty:ident, $id:expr, $defaults:path) => {
        impl Module for $ty {
            fn id(&self) -> &'static str {
                $id
            }

            fn default_settings(&self) -> Value {
                $defaults()
            }

            fn enable(&mut self, ctx: &ModuleContext, settings: &Value) -> Result<()> {
                self.launcher.enabled = true;
                self.after_enable(ctx, settings);
                Ok(())
            }

            fn disable(&mut self) -> Result<()> {
                self.launcher.enabled = false;
                self.after_disable();
                Ok(())
            }

            fn on_settings_changed(&mut self, settings: &Value) -> Result<()> {
                self.after_settings(settings);
                Ok(())
            }

            fn on_hotkey(&mut self, action: &str) -> Result<()> {
                if action == ACTION_OPEN {
                    self.launcher.open();
                }
                Ok(())
            }

            fn supported_on(&self) -> &'static [Os] {
                &[Os::Windows]
            }

            fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
                hotkey(settings, self.launcher.default_hotkey)
            }

            fn tray_actions(&self, settings: &Value) -> Vec<TrayAction> {
                tray(settings, self.launcher.tray_label)
            }
        }
    };
}

pub mod disk_map {
    //! Disk space map ("خريطة المساحة").
    use super::*;

    pub const ID: &str = "disk_map";
    pub const DEFAULT_HOTKEY: &str = "Win+Ctrl+Shift+E";

    pub fn default_settings() -> Value {
        json!({
            "hotkey": DEFAULT_HOTKEY,
            "tray_entry": true,
            "context_menu": true,
            "chart": "treemap",
            "show_hidden": true
        })
    }

    #[derive(Debug)]
    pub struct DiskMap {
        pub(crate) launcher: Launcher,
        config_dir: Option<PathBuf>,
    }

    impl Default for DiskMap {
        fn default() -> Self {
            Self {
                launcher: Launcher::new(Page::DiskMap, DEFAULT_HOTKEY, "dm-tray-open"),
                config_dir: None,
            }
        }
    }

    impl DiskMap {
        pub fn new() -> Self {
            Self::default()
        }

        fn sync_menu(&self) {
            let Some(dir) = &self.config_dir else { return };
            if let Err(e) = crate::context_menu::sync(dir) {
                tracing::warn!("disk map: context menu update failed: {e}");
            }
        }

        fn after_enable(&mut self, ctx: &ModuleContext, _settings: &Value) {
            self.config_dir = Some(ctx.config_dir.clone());
            self.sync_menu();
        }

        /// Also called when the runner exits; the entry is removed only
        /// when the module was really turned off (it works without the
        /// runner).
        fn after_disable(&mut self) {
            if let Some(dir) = &self.config_dir {
                let general = SettingsStore::new(dir).load_general().unwrap_or_default();
                if !general.is_enabled(ID) {
                    self.sync_menu();
                }
            }
        }

        fn after_settings(&mut self, _settings: &Value) {
            if self.launcher.enabled {
                self.sync_menu();
            }
        }
    }

    launcher_module!(DiskMap, ID, default_settings);
}

pub mod port_inspector {
    //! Port Inspector ("من يحتل هذا المنفذ؟").
    use super::*;

    pub const ID: &str = "port_inspector";
    pub const DEFAULT_HOTKEY: &str = "Win+Ctrl+Shift+P";

    pub fn default_settings() -> Value {
        json!({
            "hotkey": DEFAULT_HOTKEY,
            "tray_entry": true,
            "auto_refresh": true,
            "refresh_seconds": 3,
            "show_tcp": true,
            "show_udp": true,
            "listening_only": false
        })
    }

    #[derive(Debug)]
    pub struct PortInspector {
        pub(crate) launcher: Launcher,
    }

    impl Default for PortInspector {
        fn default() -> Self {
            Self {
                launcher: Launcher::new(Page::Ports, DEFAULT_HOTKEY, "pi-tray-open"),
            }
        }
    }

    impl PortInspector {
        pub fn new() -> Self {
            Self::default()
        }
        fn after_enable(&mut self, _ctx: &ModuleContext, _settings: &Value) {}
        fn after_disable(&mut self) {}
        fn after_settings(&mut self, _settings: &Value) {}
    }

    launcher_module!(PortInspector, ID, default_settings);
}

pub mod timers {
    //! Floating timers and Pomodoro ("المؤقتات").
    use super::*;

    pub const ID: &str = "timers";
    pub const DEFAULT_HOTKEY: &str = "Win+Ctrl+Shift+K";

    pub fn default_settings() -> Value {
        json!({
            "hotkey": DEFAULT_HOTKEY,
            "tray_entry": true,
            "presets": [1, 5, 10, 15, 25, 45],
            "work_min": 25,
            "short_break_min": 5,
            "long_break_min": 15,
            "cycles": 4,
            "auto_start": false,
            "sound": true,
            "notification": true,
            "always_on_top": true,
            "click_through": false,
            "digits": "auto"
        })
    }

    #[derive(Debug)]
    pub struct Timers {
        pub(crate) launcher: Launcher,
    }

    impl Default for Timers {
        fn default() -> Self {
            Self {
                launcher: Launcher::new(Page::Timers, DEFAULT_HOTKEY, "tm-tray-open"),
            }
        }
    }

    impl Timers {
        pub fn new() -> Self {
            Self::default()
        }
        fn after_enable(&mut self, _ctx: &ModuleContext, _settings: &Value) {}
        fn after_disable(&mut self) {}
        fn after_settings(&mut self, _settings: &Value) {}
    }

    launcher_module!(Timers, ID, default_settings);
}

pub use disk_map::DiskMap;
pub use port_inspector::PortInspector;
pub use timers::Timers;

#[cfg(test)]
mod tests {
    use super::*;
    use samtix_core::i18n::Localizer;

    fn modules() -> Vec<Box<dyn Module>> {
        vec![
            Box::new(DiskMap::new()),
            Box::new(PortInspector::new()),
            Box::new(Timers::new()),
        ]
    }

    #[test]
    fn pages_round_trip() {
        for p in Page::ALL {
            assert_eq!(Page::parse(p.as_str()), Some(p));
        }
        assert_eq!(Page::parse("nope"), None);
        assert_eq!(
            launch_args(Page::DiskMap, Some("D:\\")),
            ["--page", "disk-map", "D:\\"]
        );
        let ids: Vec<&str> = Page::ALL.iter().map(|p| p.module_id()).collect();
        let mods: Vec<&str> = modules().iter().map(|m| m.id()).collect();
        assert_eq!(ids, mods);
    }

    #[test]
    fn default_hotkeys_and_tray_entries() {
        let keys: Vec<String> = modules()
            .iter()
            .map(|m| m.hotkeys(&m.default_settings())[0].hotkey.to_string())
            .collect();
        assert_eq!(
            keys,
            ["Win+Ctrl+Shift+E", "Win+Ctrl+Shift+P", "Win+Ctrl+Shift+K"]
        );
        for m in modules() {
            let d = m.default_settings();
            assert_eq!(m.tray_actions(&d).len(), 1, "{}", m.id());
            assert!(m.tray_actions(&json!({"tray_entry": false})).is_empty());
            // A broken hotkey falls back to the default one.
            assert_eq!(m.hotkeys(&json!({"hotkey": "??"})), m.hotkeys(&d));
            assert_eq!(
                m.hotkeys(&json!({"hotkey": "Ctrl+Alt+F9"}))[0]
                    .hotkey
                    .to_string(),
                "Ctrl+Alt+F9"
            );
        }
    }

    #[test]
    fn disabled_launchers_start_nothing() {
        for mut m in modules() {
            // Not enabled: the action is ignored (no process is started).
            m.on_hotkey(ACTION_OPEN).expect("hotkey");
        }
    }

    #[test]
    fn tray_labels_exist_in_both_languages() {
        for lang in ["en", "ar"] {
            let loc = Localizer::new(lang);
            for m in modules() {
                for a in m.tray_actions(&m.default_settings()) {
                    assert_ne!(loc.t(a.label), a.label, "{lang}");
                }
            }
        }
    }
}
