//! Runner side of the on-demand utilities: Disk space map, Port Inspector,
//! Timers and System Info (device details and the performance bar). Each is
//! a [`Module`] that only owns a shortcut and a tray entry; the windows live
//! in `apps/utilities-ui` (`samtix-utilities.exe`), which is started on
//! demand and exits when its window closes. While a module is enabled it
//! costs one registered hotkey and nothing else. The performance bar is the
//! exception: it is a small native window inside the runner
//! (`samtix_platform::perf_bar`), whose thread exists only while it is shown.
//!
//! The Disk space map also owns the "Analyze space with Samtix" Explorer
//! entry ([`context_menu`]).

pub mod context_menu;

use std::path::{Path, PathBuf};

use samtix_core::module::{HotkeyBinding, Module, ModuleContext, Os, Result, TrayAction};
use samtix_core::settings::SettingsStore;
use samtix_platform::perf_bar::{self, BarConfig, Metric};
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
    SystemInfo,
}

impl Page {
    pub const ALL: [Page; 4] = [Page::DiskMap, Page::Ports, Page::Timers, Page::SystemInfo];

    pub fn as_str(self) -> &'static str {
        match self {
            Page::DiskMap => "disk-map",
            Page::Ports => "ports",
            Page::Timers => "timers",
            Page::SystemInfo => "system-info",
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
            Page::SystemInfo => system_info::ID,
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
    // Never hand an elevated runner's admin token to the helper.
    let args: Vec<std::ffi::OsString> = launch_args(page, None)
        .into_iter()
        .map(Into::into)
        .collect();
    samtix_platform::spawn_unelevated(&exe, &args)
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
        .map(|hotkey| HotkeyBinding::new(ACTION_OPEN, hotkey))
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

pub mod system_info {
    //! System Info: a window with the device's details (processor, memory,
    //! board, graphics, storage, network), like CPU-Z, and the performance
    //! bar, a small always-on-top strip with live CPU, memory, network, GPU
    //! and disk load. Each part has its own switch, shortcut and tray entry.
    use super::*;

    pub const ID: &str = "system_info";
    pub const DEFAULT_HOTKEY: &str = "Win+Ctrl+Shift+I";
    pub const DEFAULT_BAR_HOTKEY: &str = "Win+Ctrl+Shift+M";
    /// Toggles the performance bar.
    pub const ACTION_BAR: &str = "bar";

    pub fn default_settings() -> Value {
        json!({
            "info_enabled": true,
            "hotkey": DEFAULT_HOTKEY,
            "tray_entry": true,
            "show_serials": false,
            "info_sensors": true,
            "bar_enabled": true,
            "bar_hotkey": DEFAULT_BAR_HOTKEY,
            "bar_tray_entry": true,
            "bar_at_startup": false,
            "bar_cpu": true,
            "bar_memory": true,
            "bar_network": true,
            "bar_gpu": true,
            "bar_gpu_temp": false,
            "bar_disk": false,
            "bar_disk_temp": false,
            "bar_labels": true,
            "bar_refresh_ms": 1000,
            "bar_click_through": false
        })
    }

    /// The bar's settings (`bar_*`) for `samtix_platform::perf_bar`.
    pub fn bar_config(s: &Value, language: &str, state_dir: &Path) -> BarConfig {
        let metrics = Metric::ALL
            .into_iter()
            .filter(|m| bool_or(s, &format!("bar_{}", m.key()), m.on_by_default()))
            .collect();
        let refresh_ms = s.get("bar_refresh_ms").and_then(Value::as_u64).map_or(
            perf_bar::REFRESH_DEFAULT_MS,
            |v| {
                v.clamp(
                    u64::from(perf_bar::REFRESH_MIN_MS),
                    u64::from(perf_bar::REFRESH_MAX_MS),
                ) as u32
            },
        );
        BarConfig {
            metrics,
            labels: bool_or(s, "bar_labels", true),
            refresh_ms,
            click_through: bool_or(s, "bar_click_through", false),
            language: language.to_owned(),
            state_dir: state_dir.to_owned(),
        }
    }

    /// The UI language now: it may have changed since `enable`
    /// (`general.json` is not routed to modules).
    fn current_language(dir: &Path) -> Option<String> {
        SettingsStore::new(dir)
            .load_general()
            .ok()
            .map(|g| g.language)
    }

    #[derive(Debug, Default)]
    pub struct SystemInfo {
        enabled: bool,
        info: bool,
        bar: bool,
        settings: Value,
        config_dir: PathBuf,
        language: String,
    }

    impl SystemInfo {
        pub fn new() -> Self {
            Self::default()
        }

        fn read(&mut self, s: &Value) {
            self.info = bool_or(s, "info_enabled", true);
            self.bar = bool_or(s, "bar_enabled", true);
            self.settings = s.clone();
        }

        fn start(page: Page) {
            match launch(page) {
                Ok(()) => tracing::info!(page = page.as_str(), "utilities window started"),
                Err(e) => tracing::error!("cannot start {UI_EXE} ({}): {e}", page.as_str()),
            }
        }

        fn bar_config(&self) -> BarConfig {
            let lang = current_language(&self.config_dir).unwrap_or_else(|| self.language.clone());
            bar_config(&self.settings, &lang, &self.config_dir)
        }

        fn show_bar(&self) {
            if let Err(e) = perf_bar::show(self.bar_config()) {
                tracing::error!("cannot show the performance bar: {e}");
            }
        }

        fn toggle_bar(&self) {
            match perf_bar::toggle(self.bar_config()) {
                Ok(shown) => tracing::info!(shown, "performance bar toggled"),
                Err(e) => tracing::error!("cannot show the performance bar: {e}"),
            }
        }
    }

    fn binding(s: &Value, key: &str, default: &str, action: &'static str) -> Option<HotkeyBinding> {
        s.get(key)
            .and_then(Value::as_str)
            .and_then(|h| h.parse().ok())
            .or_else(|| default.parse().ok())
            .map(|hotkey| HotkeyBinding::new(action, hotkey))
    }

    impl Module for SystemInfo {
        fn id(&self) -> &'static str {
            ID
        }

        fn default_settings(&self) -> Value {
            default_settings()
        }

        fn enable(&mut self, ctx: &ModuleContext, settings: &Value) -> Result<()> {
            self.enabled = true;
            self.config_dir = ctx.config_dir.clone();
            self.language = ctx.language.clone();
            self.read(settings);
            if self.bar && bool_or(settings, "bar_at_startup", false) {
                self.show_bar();
            }
            Ok(())
        }

        /// Also called when the runner exits: the bar goes with it.
        fn disable(&mut self) -> Result<()> {
            if self.enabled {
                perf_bar::hide();
            }
            self.enabled = false;
            Ok(())
        }

        /// Applied to the bar at once (no polling: the runner forwards
        /// every change of `system_info.json`).
        fn on_settings_changed(&mut self, settings: &Value) -> Result<()> {
            self.read(settings);
            if self.enabled {
                if !self.bar {
                    perf_bar::hide();
                } else if perf_bar::is_shown() {
                    perf_bar::update(self.bar_config());
                }
            }
            Ok(())
        }

        fn on_hotkey(&mut self, action: &str) -> Result<()> {
            if !self.enabled {
                return Ok(());
            }
            match action {
                ACTION_OPEN if self.info => Self::start(Page::SystemInfo),
                // A second press hides the bar.
                ACTION_BAR if self.bar => self.toggle_bar(),
                _ => {}
            }
            Ok(())
        }

        fn supported_on(&self) -> &'static [Os] {
            &[Os::Windows]
        }

        fn hotkeys(&self, s: &Value) -> Vec<HotkeyBinding> {
            let mut out = Vec::new();
            if bool_or(s, "info_enabled", true) {
                out.extend(binding(s, "hotkey", DEFAULT_HOTKEY, ACTION_OPEN));
            }
            if bool_or(s, "bar_enabled", true) {
                out.extend(binding(s, "bar_hotkey", DEFAULT_BAR_HOTKEY, ACTION_BAR));
            }
            out
        }

        fn tray_actions(&self, s: &Value) -> Vec<TrayAction> {
            let mut out = Vec::new();
            if bool_or(s, "info_enabled", true) && bool_or(s, "tray_entry", true) {
                out.push(TrayAction {
                    action: ACTION_OPEN,
                    label: "si-tray-open",
                });
            }
            if bool_or(s, "bar_enabled", true) && bool_or(s, "bar_tray_entry", true) {
                out.push(TrayAction {
                    action: ACTION_BAR,
                    label: "si-tray-bar",
                });
            }
            out
        }
    }
}

pub use disk_map::DiskMap;
pub use port_inspector::PortInspector;
pub use system_info::SystemInfo;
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
        let mut ids: Vec<&str> = Page::ALL.iter().map(|p| p.module_id()).collect();
        ids.dedup();
        let mut mods: Vec<&str> = modules().iter().map(|m| m.id()).collect();
        mods.push(system_info::ID);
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
    fn system_info_parts_have_their_own_switches() {
        let m = SystemInfo::new();
        let d = m.default_settings();
        let keys: Vec<String> = m.hotkeys(&d).iter().map(|b| b.hotkey.to_string()).collect();
        assert_eq!(keys, ["Win+Ctrl+Shift+I", "Win+Ctrl+Shift+M"]);
        assert_eq!(m.tray_actions(&d).len(), 2);
        let mut off = d.clone();
        off["bar_enabled"] = json!(false);
        assert_eq!(m.hotkeys(&off).len(), 1);
        assert_eq!(m.tray_actions(&off)[0].action, ACTION_OPEN);
        off["info_enabled"] = json!(false);
        assert!(m.hotkeys(&off).is_empty());
        assert!(m.tray_actions(&off).is_empty());
        let mut s = SystemInfo::new();
        s.on_hotkey(system_info::ACTION_BAR)
            .expect("disabled: nothing starts");
    }

    #[test]
    fn bar_settings_become_a_bar_config() {
        use samtix_platform::perf_bar::Metric;
        let dir = std::path::Path::new("C:\\x");
        let d = system_info::bar_config(&system_info::default_settings(), "ar", dir);
        assert_eq!(
            d.metrics,
            [Metric::Cpu, Metric::Memory, Metric::Network, Metric::Gpu]
        );
        assert!(d.labels && !d.click_through);
        assert_eq!((d.refresh_ms, d.language.as_str()), (1000, "ar"));
        assert_eq!(d.state_dir, dir);
        let c = system_info::bar_config(
            &json!({
                "bar_cpu": false, "bar_disk": true, "bar_gpu": false,
                "bar_labels": false, "bar_refresh_ms": 50,
                "bar_click_through": true, "bar_disk_temp": true
            }),
            "en",
            dir,
        );
        assert_eq!(
            c.metrics,
            [
                Metric::Memory,
                Metric::Network,
                Metric::Disk,
                Metric::DiskTemp
            ]
        );
        assert!(c.counters().disk_temp && !c.counters().gpu_temp);
        assert!(!c.labels && c.click_through);
        assert_eq!(c.refresh_ms, 500);
        let slow = system_info::bar_config(&json!({"bar_refresh_ms": 60_000}), "en", dir);
        assert_eq!(slow.refresh_ms, 5000);
        // Hidden readings add no counters.
        assert!(!c.counters().cpu && !c.counters().gpu && c.counters().disk);
    }

    #[test]
    fn tray_labels_exist_in_both_languages() {
        for lang in ["en", "ar"] {
            let loc = Localizer::new(lang);
            let mut all = modules();
            all.push(Box::new(SystemInfo::new()));
            for m in all {
                for a in m.tray_actions(&m.default_settings()) {
                    assert_ne!(loc.t(a.label), a.label, "{lang}");
                }
            }
        }
    }
}
