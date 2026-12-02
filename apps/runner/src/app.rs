//! Runner state: module lifecycle, hotkeys, tray menu, live settings reload.
//!
//! Behaviour derived from PowerToys `src/runner/powertoy_module.cpp`,
//! `src/runner/general_settings.cpp` (`apply_general_settings`: diff enabled
//! states, enable/disable modules, update autostart) and
//! `src/runner/hotkey_conflict_detector.cpp` (record conflicts for the UI).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use samtix_core::hotkey::Hotkey;
use samtix_core::i18n::{Direction, Localizer};
use samtix_core::ipc::IpcMessage;
use samtix_core::module::{Module, ModuleContext};
use samtix_core::settings::{GeneralSettings, SettingsError, SettingsStore, write_json_atomic};
use samtix_platform::shell_menu::modern_menu::Status as MenuStatus;
use samtix_platform::{
    Autostart, Event, ExplorerMenu, Flow, HotkeyId, Hotkeys, Menu, MenuId, Notifier, NotifyKind,
    PlatformError, Tray,
};
use serde_json::{Value, json};

/// Everything the runner needs from the OS.
pub trait RunnerPlatform: Hotkeys + Tray + Notifier + Autostart + ExplorerMenu {}
impl<T: Hotkeys + Tray + Notifier + Autostart + ExplorerMenu> RunnerPlatform for T {}

/// Written for the settings window: what the runner is doing right now.
const RUNTIME_FILE: &str = "runtime_state.json";

const MENU_OPEN_SETTINGS: MenuId = MenuId(1);
const MENU_EXIT: MenuId = MenuId(2);
const MENU_LANG_AR: MenuId = MenuId(10);
const MENU_LANG_EN: MenuId = MenuId(11);
const MENU_MODULE_BASE: u32 = 100;
/// Tool entries modules add while enabled (`Module::tray_actions`).
const MENU_ACTION_BASE: u32 = 1000;

const SETTINGS_EXE: &str = if cfg!(windows) {
    "samtix-settings.exe"
} else {
    "samtix-settings"
};

pub fn builtin_modules() -> Vec<Box<dyn Module>> {
    vec![
        Box::new(samtix_module_color_picker::ColorPicker::new()),
        Box::new(samtix_module_always_on_top::AlwaysOnTop::new()),
        Box::new(samtix_module_rename::Rename::new()),
        Box::new(samtix_module_text_tools::TextTools::new()),
        Box::new(samtix_module_snippets::Snippets::new()),
        Box::new(samtix_module_screenshot::Screenshot::new()),
        Box::new(samtix_module_clipboard::Clipboard::new()),
        Box::new(samtix_module_undo_close::UndoClose::new()),
        Box::new(samtix_module_utilities::DiskMap::new()),
        Box::new(samtix_module_utilities::PortInspector::new()),
        Box::new(samtix_module_utilities::Timers::new()),
        Box::new(samtix_module_utilities::SystemInfo::new()),
        Box::new(samtix_module_recipes::Recipes::new()),
        Box::new(samtix_module_drop_shelf::DropShelf::new()),
    ]
}

struct Slot {
    module: Box<dyn Module>,
    settings: Value,
    active: bool,
    /// Registered hotkeys: id → action.
    hotkeys: Vec<(HotkeyId, Cow<'static, str>)>,
    conflicts: Vec<Hotkey>,
}

pub struct App {
    store: SettingsStore,
    general: GeneralSettings,
    loc: Localizer,
    slots: Vec<Slot>,
    next_hotkey: u32,
    /// Tray tool entries of the current menu: (slot, action), indexed by
    /// `MenuId - MENU_ACTION_BASE`.
    tray: Vec<(usize, &'static str)>,
    /// Last outcome of the Windows 11 menu sync, for `runtime_state.json`
    /// (`{"state": "pending"|"active"|"off"|"unavailable", "detail": ...}`).
    explorer_menu: Arc<Mutex<Value>>,
}

impl App {
    pub fn new(
        store: SettingsStore,
        general: GeneralSettings,
        modules: Vec<Box<dyn Module>>,
    ) -> Self {
        let slots = modules
            .into_iter()
            .map(|module| {
                let defaults = module.default_settings();
                let settings = store
                    .load_module(module.id(), &defaults, &[])
                    .unwrap_or_else(|e| {
                        tracing::error!(
                            "{}: settings unreadable, using defaults: {e}",
                            module.id()
                        );
                        defaults
                    });
                Slot {
                    module,
                    settings,
                    active: false,
                    hotkeys: Vec::new(),
                    conflicts: Vec::new(),
                }
            })
            .collect();
        Self {
            loc: Localizer::new(&general.language),
            store,
            general,
            slots,
            next_hotkey: 1,
            tray: Vec::new(),
            explorer_menu: Arc::new(Mutex::new(json!({"state": "pending"}))),
        }
    }

    fn ctx(&self) -> ModuleContext {
        ModuleContext {
            config_dir: self.store.dir().to_owned(),
            language: self.loc.language().to_owned(),
        }
    }

    pub fn start<P: RunnerPlatform>(&mut self, p: &mut P) {
        for i in 0..self.slots.len() {
            if self.should_run(i) {
                self.activate(p, i);
            }
        }
        self.sync_autostart(p);
        self.sync_explorer_menu(p);
        self.refresh_tray(p);
        self.write_state();
    }

    pub fn shutdown<P: RunnerPlatform>(&mut self, p: &mut P) {
        for i in 0..self.slots.len() {
            self.deactivate(p, i);
        }
    }

    fn should_run(&self, i: usize) -> bool {
        let m = &self.slots[i].module;
        m.is_supported() && self.general.is_enabled(m.id())
    }

    // ----- module lifecycle -------------------------------------------------

    fn activate<P: RunnerPlatform>(&mut self, p: &mut P, i: usize) {
        if self.slots[i].active {
            return;
        }
        let ctx = self.ctx();
        let slot = &mut self.slots[i];
        let id = slot.module.id();
        if let Err(e) = slot.module.enable(&ctx, &slot.settings) {
            tracing::error!("{id}: enable failed: {e}");
            return;
        }
        slot.active = true;
        tracing::info!("{id}: enabled");
        self.register_hotkeys(p, i);
    }

    fn deactivate<P: RunnerPlatform>(&mut self, p: &mut P, i: usize) {
        if !self.slots[i].active {
            return;
        }
        self.unregister_hotkeys(p, i);
        let slot = &mut self.slots[i];
        if let Err(e) = slot.module.disable() {
            tracing::error!("{}: disable failed: {e}", slot.module.id());
        }
        slot.active = false;
        tracing::info!("{}: disabled", slot.module.id());
    }

    fn register_hotkeys<P: RunnerPlatform>(&mut self, p: &mut P, i: usize) {
        let bindings = self.slots[i].module.hotkeys(&self.slots[i].settings);
        let mut newly_conflicting = Vec::new();
        for b in bindings {
            let hid = HotkeyId(self.next_hotkey);
            self.next_hotkey += 1;
            let slot = &mut self.slots[i];
            match p.register_hotkey(hid, &b.hotkey) {
                Ok(()) => {
                    tracing::info!("{}: hotkey {} -> {}", slot.module.id(), b.hotkey, b.action);
                    slot.hotkeys.push((hid, b.action));
                }
                Err(PlatformError::HotkeyInUse(hk)) => {
                    tracing::warn!(
                        "{}: hotkey {hk} is taken by another program",
                        slot.module.id()
                    );
                    slot.conflicts.push(hk);
                    newly_conflicting.push(hk);
                }
                Err(PlatformError::Unsupported) => {
                    tracing::debug!("global hotkeys unsupported on this OS");
                }
                Err(e) => {
                    tracing::error!("{}: cannot register {}: {e}", slot.module.id(), b.hotkey)
                }
            }
        }
        for hk in newly_conflicting {
            let body = self.loc.t_args(
                "notify-hotkey-conflict-body",
                &[("hotkey", &hk.to_string())],
            );
            notify(
                p,
                NotifyKind::Warning,
                &self.loc.t("notify-hotkey-conflict-title"),
                &body,
            );
        }
    }

    fn unregister_hotkeys<P: RunnerPlatform>(&mut self, p: &mut P, i: usize) {
        let slot = &mut self.slots[i];
        for (hid, _) in slot.hotkeys.drain(..) {
            if let Err(e) = p.unregister_hotkey(hid) {
                tracing::warn!("{}: unregister failed: {e}", slot.module.id());
            }
        }
        slot.conflicts.clear();
    }

    // ----- events -----------------------------------------------------------

    pub fn handle<P: RunnerPlatform>(&mut self, p: &mut P, event: Event) -> Flow {
        match event {
            Event::Hotkey(hid) => self.on_hotkey(hid),
            Event::TrayActivated => self.open_settings(p, None),
            Event::Menu(id) => return self.on_menu(p, id),
            Event::Ipc(msg) => return self.on_ipc(p, msg),
        }
        Flow::Continue
    }

    fn on_hotkey(&mut self, hid: HotkeyId) {
        for slot in &mut self.slots {
            if let Some((_, action)) = slot.hotkeys.iter().find(|(h, _)| *h == hid) {
                if let Err(e) = slot.module.on_hotkey(action) {
                    tracing::error!("{}: hotkey action failed: {e}", slot.module.id());
                }
                return;
            }
        }
    }

    /// A tool action asked for by the settings window (Home, quick access).
    fn run_action(&mut self, module: &str, action: &str) {
        let Some(slot) = self
            .slots
            .iter_mut()
            .find(|s| s.active && s.module.id() == module)
        else {
            tracing::info!("run action {module}/{action}: tool is off");
            return;
        };
        if let Err(e) = slot.module.on_hotkey(action) {
            tracing::error!("{module}: action {action} failed: {e}");
        }
    }

    /// A tool entry of the tray menu: same path as the module's shortcut.
    fn on_tray_action(&mut self, n: u32) {
        let Some(&(i, action)) = self.tray.get((n - MENU_ACTION_BASE) as usize) else {
            return;
        };
        let Some(slot) = self.slots.get_mut(i).filter(|s| s.active) else {
            return;
        };
        if let Err(e) = slot.module.on_hotkey(action) {
            tracing::error!("{}: tray action failed: {e}", slot.module.id());
        }
    }

    fn on_menu<P: RunnerPlatform>(&mut self, p: &mut P, id: MenuId) -> Flow {
        match id {
            MENU_EXIT => return Flow::Exit,
            MENU_OPEN_SETTINGS => self.open_settings(p, None),
            MENU_LANG_AR | MENU_LANG_EN => {
                self.general.language = if id == MENU_LANG_AR { "ar" } else { "en" }.into();
                self.save_general();
                self.loc = Localizer::new(&self.general.language);
                self.refresh_tray(p);
            }
            MenuId(n) if n >= MENU_ACTION_BASE => self.on_tray_action(n),
            MenuId(n) if n >= MENU_MODULE_BASE => {
                let i = (n - MENU_MODULE_BASE) as usize;
                if let Some(slot) = self.slots.get(i) {
                    let id = slot.module.id().to_owned();
                    let enabled = !self.general.is_enabled(&id);
                    self.set_module_enabled(p, &id, enabled);
                }
            }
            _ => {}
        }
        Flow::Continue
    }

    fn on_ipc<P: RunnerPlatform>(&mut self, p: &mut P, msg: IpcMessage) -> Flow {
        // Only the kind: payloads may carry user data (a `Notify` body can be
        // clipboard text) and must not end up in the log files.
        tracing::info!(kind = msg.kind(), "ipc");
        match msg {
            IpcMessage::GeneralSettingsChanged => self.reload_general(p),
            IpcMessage::ModuleSettingsChanged { module } => self.reload_module(p, &module),
            IpcMessage::SetModuleEnabled { module, enabled } => {
                self.set_module_enabled(p, &module, enabled);
            }
            IpcMessage::OpenSettings { page } => self.open_settings(p, page.as_deref()),
            IpcMessage::Quit => return Flow::Exit,
            IpcMessage::Notify { title, body } => notify(p, NotifyKind::Info, &title, &body),
            IpcMessage::RunAction { module, action } => self.run_action(&module, &action),
            IpcMessage::Ping => {}
        }
        Flow::Continue
    }

    fn set_module_enabled<P: RunnerPlatform>(&mut self, p: &mut P, id: &str, enabled: bool) {
        if !self.slots.iter().any(|s| s.module.id() == id) {
            tracing::warn!("unknown module {id}");
            return;
        }
        self.general.modules.insert(id.to_owned(), enabled);
        self.save_general();
        self.apply_enabled_states(p);
        self.refresh_tray(p);
        self.write_state();
    }

    fn apply_enabled_states<P: RunnerPlatform>(&mut self, p: &mut P) {
        for i in 0..self.slots.len() {
            match (self.slots[i].active, self.should_run(i)) {
                (false, true) => self.activate(p, i),
                (true, false) => self.deactivate(p, i),
                _ => {}
            }
        }
    }

    /// `general.json` changed on disk: apply the difference live.
    fn reload_general<P: RunnerPlatform>(&mut self, p: &mut P) {
        let new = match self.store.load_general() {
            Ok(g) => g,
            Err(e) => {
                self.report_invalid_settings(p, &e);
                return;
            }
        };
        let old = std::mem::replace(&mut self.general, new);
        if old.language != self.general.language {
            self.loc = Localizer::new(&self.general.language);
            tracing::info!("language -> {}", self.loc.language());
        }
        if old.run_at_startup != self.general.run_at_startup {
            self.sync_autostart(p);
        }
        if old.windows11_menu != self.general.windows11_menu {
            self.sync_explorer_menu(p);
        }
        if old.run_elevated != self.general.run_elevated {
            tracing::info!(
                "run_elevated -> {} (applies on next start)",
                self.general.run_elevated
            );
        }
        self.apply_enabled_states(p);
        self.refresh_tray(p);
        self.write_state();
    }

    /// `<module>.json` changed on disk: re-read, notify the module, rebind keys.
    fn reload_module<P: RunnerPlatform>(&mut self, p: &mut P, id: &str) {
        let Some(i) = self.slots.iter().position(|s| s.module.id() == id) else {
            tracing::warn!("settings changed for unknown module {id}");
            return;
        };
        let defaults = self.slots[i].module.default_settings();
        let settings = match self.store.load_module(id, &defaults, &[]) {
            Ok(s) => s,
            Err(e) => {
                self.report_invalid_settings(p, &e);
                return;
            }
        };
        if settings == self.slots[i].settings {
            tracing::debug!("{id}: settings unchanged");
            return;
        }
        self.slots[i].settings = settings;
        if self.slots[i].active {
            let slot = &mut self.slots[i];
            if let Err(e) = slot.module.on_settings_changed(&slot.settings) {
                tracing::error!("{id}: rejected new settings: {e}");
            }
            self.unregister_hotkeys(p, i);
            self.register_hotkeys(p, i);
        }
        tracing::info!("{id}: settings applied live");
        self.refresh_tray(p);
        self.write_state();
    }

    pub fn report_invalid_settings<P: RunnerPlatform>(&mut self, p: &mut P, e: &SettingsError) {
        tracing::error!("{e}");
        let file = match e {
            SettingsError::Io { path, .. } | SettingsError::Json { path, .. } => path
                .file_name()
                .map(|f| f.to_string_lossy().into_owned())
                .unwrap_or_default(),
            _ => String::new(),
        };
        let body = self
            .loc
            .t_args("notify-settings-invalid-body", &[("file", &file)]);
        notify(
            p,
            NotifyKind::Error,
            &self.loc.t("notify-settings-invalid-title"),
            &body,
        );
    }

    // ----- helpers ----------------------------------------------------------

    fn save_general(&self) {
        if let Err(e) = self.store.save_general(&self.general) {
            tracing::error!("cannot save general settings: {e}");
        }
    }

    fn sync_autostart<P: RunnerPlatform>(&mut self, p: &mut P) {
        let want = self.general.run_at_startup;
        match p.autostart_enabled() {
            Ok(have) if have == want => {}
            Ok(_) => {
                if let Err(e) = p.set_autostart(want) {
                    tracing::error!("cannot update autostart: {e}");
                }
            }
            Err(PlatformError::Unsupported) => {}
            Err(e) => tracing::error!("cannot read autostart state: {e}"),
        }
    }

    /// Register or remove the Windows 11 menu package in the background and
    /// record the outcome in `runtime_state.json` when it is known.
    fn sync_explorer_menu<P: RunnerPlatform>(&mut self, p: &mut P) {
        let want = self.general.windows11_menu;
        if let Ok(mut s) = self.explorer_menu.lock() {
            *s = json!({"state": "pending"});
        }
        let shared = Arc::clone(&self.explorer_menu);
        let path = self.store.dir().join(RUNTIME_FILE);
        p.sync_explorer_menu(
            want,
            Box::new(move |status| {
                let value = match status {
                    MenuStatus::Active => json!({"state": "active"}),
                    MenuStatus::Off => json!({"state": "off"}),
                    MenuStatus::Unavailable(why) => {
                        tracing::warn!("Windows 11 menu not available: {why}");
                        json!({"state": "unavailable", "detail": why})
                    }
                };
                tracing::info!("Windows 11 menu: {value}");
                let Ok(mut s) = shared.lock() else { return };
                *s = value.clone();
                // Patch the file the UI reads; the lock orders this against
                // `write_state` on the UI thread.
                if let Ok(text) = std::fs::read_to_string(&path)
                    && let Ok(mut doc) = serde_json::from_str::<Value>(&text)
                {
                    doc["explorer_menu"] = value;
                    if let Err(e) = write_json_atomic(&path, &doc) {
                        tracing::warn!("cannot write runtime state: {e}");
                    }
                }
            }),
        );
    }

    fn refresh_tray<P: RunnerPlatform>(&mut self, p: &mut P) {
        self.tray.clear();
        let mut tools = Menu::new();
        for (i, slot) in self.slots.iter().enumerate().filter(|(_, s)| s.active) {
            for a in slot.module.tray_actions(&slot.settings) {
                let id = MenuId(MENU_ACTION_BASE + self.tray.len() as u32);
                tools = tools.action(id, self.loc.t(a.label));
                self.tray.push((i, a.action));
            }
        }
        let l = &self.loc;
        let mut modules = Menu::new();
        for (i, slot) in self.slots.iter().enumerate() {
            let id = slot.module.id();
            let mut label = l.t(&format!("module-{id}"));
            if !slot.module.is_supported() {
                label = format!("{label} — {}", l.t("unsupported-os"));
            }
            modules = modules.check(
                MenuId(MENU_MODULE_BASE + i as u32),
                label,
                slot.module.is_supported() && self.general.is_enabled(id),
                slot.module.is_supported(),
            );
        }
        let lang = self.loc.language();
        let languages = Menu::new()
            .check(MENU_LANG_AR, l.t("language-ar"), lang == "ar", true)
            .check(MENU_LANG_EN, l.t("language-en"), lang == "en", true);
        let mut menu = Menu::new()
            .action(MENU_OPEN_SETTINGS, l.t("tray-open-settings"))
            .separator();
        if !self.tray.is_empty() {
            menu = menu.submenu(l.t("tray-tools"), tools);
        }
        let menu = menu
            .submenu(l.t("tray-modules"), modules)
            .submenu(l.t("tray-language"), languages)
            .separator()
            .action(MENU_EXIT, l.t("tray-exit"));
        let rtl = l.direction() == Direction::Rtl;
        for r in [p.set_menu(menu, rtl), p.set_tooltip(&l.t("tray-tooltip"))] {
            match r {
                Ok(()) | Err(PlatformError::Unsupported) => {}
                Err(e) => tracing::error!("tray update failed: {e}"),
            }
        }
    }

    fn open_settings<P: RunnerPlatform>(&mut self, p: &mut P, page: Option<&str>) {
        let exe = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|d| d.join(SETTINGS_EXE)));
        match exe.filter(|e| e.is_file()) {
            Some(exe) => {
                let mut args: Vec<std::ffi::OsString> = Vec::new();
                if let Some(page) = page {
                    args.push("--page".into());
                    args.push(page.into());
                }
                // Never hand an elevated runner's rights to the settings app:
                // the install folder may be writable by the user.
                if let Err(e) = samtix_platform::spawn_unelevated(&exe, &args) {
                    tracing::error!("cannot start {}: {e}", exe.display());
                }
            }
            None => {
                tracing::warn!("{SETTINGS_EXE} not found next to the runner");
                notify(
                    p,
                    NotifyKind::Warning,
                    &self.loc.t("notify-settings-missing-title"),
                    &self.loc.t("notify-settings-missing-body"),
                );
                // Fall back to the settings folder so JSON can be edited.
                if let Err(e) = samtix_platform::open_path(self.store.dir()) {
                    tracing::warn!("cannot open settings folder: {e}");
                }
            }
        }
    }

    /// Runtime state for the settings UI (e.g. hotkey conflicts shown in red).
    fn write_state(&self) {
        let conflicts: BTreeMap<&str, Vec<String>> = self
            .slots
            .iter()
            .filter(|s| !s.conflicts.is_empty())
            .map(|s| {
                (
                    s.module.id(),
                    s.conflicts.iter().map(Hotkey::to_string).collect(),
                )
            })
            .collect();
        let active: Vec<&str> = self
            .slots
            .iter()
            .filter(|s| s.active)
            .map(|s| s.module.id())
            .collect();
        let Ok(menu) = self.explorer_menu.lock() else {
            return;
        };
        let state = json!({
            "pid": std::process::id(),
            "elevated": samtix_platform::is_elevated(),
            "language": self.loc.language(),
            "active_modules": active,
            "hotkey_conflicts": conflicts,
            "explorer_menu": *menu,
        });
        let path: PathBuf = self.store.dir().join(RUNTIME_FILE);
        if let Err(e) = write_json_atomic(&path, &state) {
            tracing::warn!("cannot write runtime state: {e}");
        }
    }

    #[cfg(test)]
    fn active_ids(&self) -> Vec<&'static str> {
        self.slots
            .iter()
            .filter(|s| s.active)
            .map(|s| s.module.id())
            .collect()
    }
}

fn notify<P: RunnerPlatform>(p: &mut P, kind: NotifyKind, title: &str, body: &str) {
    match p.notify(kind, title, body) {
        Ok(()) | Err(PlatformError::Unsupported) => {}
        Err(e) => tracing::warn!("notification failed: {e}"),
    }
}

#[cfg(test)]
mod tests {
    //! The runner logic is tested against a fake platform, so these tests
    //! run on every OS in CI.
    use super::*;
    use samtix_core::module::{HotkeyBinding, Os, Result as ModResult};
    use std::collections::BTreeMap as Map;

    #[derive(Default)]
    struct FakePlatform {
        hotkeys: Map<HotkeyId, Hotkey>,
        taken: Vec<Hotkey>,
        notifications: Vec<String>,
        menu: Option<Menu>,
        autostart: bool,
        explorer_menu: Vec<bool>,
    }

    impl Hotkeys for FakePlatform {
        fn register_hotkey(&mut self, id: HotkeyId, hk: &Hotkey) -> samtix_platform::Result<()> {
            if self.taken.contains(hk) {
                return Err(PlatformError::HotkeyInUse(*hk));
            }
            self.hotkeys.insert(id, *hk);
            Ok(())
        }
        fn unregister_hotkey(&mut self, id: HotkeyId) -> samtix_platform::Result<()> {
            self.hotkeys.remove(&id);
            Ok(())
        }
    }
    impl Tray for FakePlatform {
        fn set_tooltip(&mut self, _t: &str) -> samtix_platform::Result<()> {
            Ok(())
        }
        fn set_menu(&mut self, m: Menu, _rtl: bool) -> samtix_platform::Result<()> {
            self.menu = Some(m);
            Ok(())
        }
    }
    impl Notifier for FakePlatform {
        fn notify(&mut self, _k: NotifyKind, t: &str, _b: &str) -> samtix_platform::Result<()> {
            self.notifications.push(t.to_owned());
            Ok(())
        }
    }
    impl Autostart for FakePlatform {
        fn autostart_enabled(&self) -> samtix_platform::Result<bool> {
            Ok(self.autostart)
        }
        fn set_autostart(&mut self, e: bool) -> samtix_platform::Result<()> {
            self.autostart = e;
            Ok(())
        }
    }
    impl ExplorerMenu for FakePlatform {
        fn sync_explorer_menu(&mut self, want: bool, report: Box<dyn FnOnce(MenuStatus) + Send>) {
            self.explorer_menu.push(want);
            report(if want {
                MenuStatus::Active
            } else {
                MenuStatus::Off
            });
        }
    }

    /// Supported everywhere, so the test behaves the same on every OS.
    #[derive(Default)]
    struct TestModule {
        hits: std::sync::Arc<std::sync::atomic::AtomicU32>,
        actions: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }
    impl Module for TestModule {
        fn id(&self) -> &'static str {
            "test_mod"
        }
        fn default_settings(&self) -> Value {
            json!({"hotkey": "Win+Shift+C"})
        }
        fn enable(&mut self, _c: &ModuleContext, _s: &Value) -> ModResult<()> {
            Ok(())
        }
        fn disable(&mut self) -> ModResult<()> {
            Ok(())
        }
        fn on_settings_changed(&mut self, _s: &Value) -> ModResult<()> {
            Ok(())
        }
        fn on_hotkey(&mut self, a: &str) -> ModResult<()> {
            self.hits.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if let Ok(mut v) = self.actions.lock() {
                v.push(a.to_owned());
            }
            Ok(())
        }
        fn supported_on(&self) -> &'static [Os] {
            Os::ALL
        }
        fn hotkeys(&self, s: &Value) -> Vec<HotkeyBinding> {
            s["hotkey"]
                .as_str()
                .and_then(|h| h.parse().ok())
                .map(|hotkey| HotkeyBinding::new("go", hotkey))
                .into_iter()
                // `"extra": {"a": "Ctrl+Alt+1"}` adds a run-time action per entry.
                .chain(
                    s["extra"]
                        .as_object()
                        .into_iter()
                        .flatten()
                        .filter_map(|(id, hk)| {
                            let hotkey = hk.as_str()?.parse().ok()?;
                            Some(HotkeyBinding::new(format!("item:{id}"), hotkey))
                        }),
                )
                .collect()
        }
        fn tray_actions(&self, s: &Value) -> Vec<samtix_core::TrayAction> {
            if s["tray"].as_bool() == Some(false) {
                return Vec::new();
            }
            vec![samtix_core::TrayAction {
                action: "go",
                label: "tray-open-settings",
            }]
        }
    }

    fn setup(
        name: &str,
    ) -> (
        App,
        FakePlatform,
        std::sync::Arc<std::sync::atomic::AtomicU32>,
    ) {
        let dir = std::env::temp_dir().join(format!("samtix-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = SettingsStore::new(&dir);
        let m = TestModule::default();
        let hits = std::sync::Arc::clone(&m.hits);
        let app = App::new(store, GeneralSettings::default(), vec![Box::new(m)]);
        (app, FakePlatform::default(), hits)
    }

    #[test]
    fn enable_registers_and_disable_releases_hotkeys() {
        let (mut app, mut p, hits) = setup("lifecycle");
        app.start(&mut p);
        assert_eq!(app.active_ids(), ["test_mod"]);
        assert_eq!(p.hotkeys.len(), 1);
        let hid = *p.hotkeys.keys().next().expect("hotkey");
        app.handle(&mut p, Event::Hotkey(hid));
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);

        app.handle(
            &mut p,
            Event::Ipc(IpcMessage::SetModuleEnabled {
                module: "test_mod".into(),
                enabled: false,
            }),
        );
        assert!(app.active_ids().is_empty());
        assert!(p.hotkeys.is_empty(), "disabled module must hold no hotkey");
        // Persisted.
        assert!(
            !app.store
                .load_general()
                .expect("load")
                .is_enabled("test_mod")
        );
    }

    #[test]
    fn run_time_actions_are_delivered() {
        let dir = std::env::temp_dir().join(format!("samtix-dyn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = SettingsStore::new(&dir);
        let settings = json!({
            "hotkey": "Win+Shift+C",
            "extra": {"a": "Ctrl+Alt+1", "b": "Ctrl+Alt+2"}
        });
        store.save_module("test_mod", &settings, 1).expect("save");
        let m = TestModule::default();
        let actions = std::sync::Arc::clone(&m.actions);
        let mut app = App::new(store, GeneralSettings::default(), vec![Box::new(m)]);
        let mut p = FakePlatform::default();
        app.start(&mut p);
        assert_eq!(p.hotkeys.len(), 3);
        let id_of = |p: &FakePlatform, hk: &str| {
            p.hotkeys
                .iter()
                .find(|(_, h)| h.to_string() == hk)
                .map(|(id, _)| *id)
                .expect("registered")
        };
        let b = id_of(&p, "Ctrl+Alt+2");
        app.handle(&mut p, Event::Hotkey(b));
        let go = id_of(&p, "Win+Shift+C");
        app.handle(&mut p, Event::Hotkey(go));
        assert_eq!(*actions.lock().expect("lock"), ["item:b", "go"]);
    }

    #[test]
    fn json_change_applies_live() {
        let (mut app, mut p, _) = setup("live");
        app.start(&mut p);
        // Another process edits the module file, then notifies via IPC.
        app.store
            .save_module("test_mod", &json!({"hotkey": "Ctrl+Alt+K"}), 1)
            .expect("save");
        app.handle(
            &mut p,
            Event::Ipc(IpcMessage::ModuleSettingsChanged {
                module: "test_mod".into(),
            }),
        );
        let hks: Vec<String> = p.hotkeys.values().map(ToString::to_string).collect();
        assert_eq!(hks, ["Ctrl+Alt+K"]);

        // general.json edited: module disabled + language switched.
        let mut g = app.store.load_general().expect("load");
        g.modules.insert("test_mod".into(), false);
        g.language = "en".into();
        g.run_at_startup = true;
        app.store.save_general(&g).expect("save");
        app.handle(&mut p, Event::Ipc(IpcMessage::GeneralSettingsChanged));
        assert!(p.hotkeys.is_empty());
        assert_eq!(app.loc.language(), "en");
        assert!(p.autostart);
    }

    #[test]
    fn hotkey_conflict_is_reported() {
        let (mut app, mut p, _) = setup("conflict");
        p.taken.push("Win+Shift+C".parse().expect("hk"));
        app.start(&mut p);
        assert!(p.hotkeys.is_empty());
        assert_eq!(p.notifications.len(), 1);
        let state: Value = serde_json::from_slice(
            &std::fs::read(app.store.dir().join("runtime_state.json")).expect("state"),
        )
        .expect("json");
        assert_eq!(state["hotkey_conflicts"]["test_mod"][0], "Win+Shift+C");
    }

    #[test]
    fn menu_exit_and_language() {
        let (mut app, mut p, _) = setup("menu");
        app.start(&mut p);
        assert!(p.menu.is_some());
        assert_eq!(
            app.handle(&mut p, Event::Menu(MENU_LANG_EN)),
            Flow::Continue
        );
        assert_eq!(app.loc.language(), "en");
        assert_eq!(app.handle(&mut p, Event::Menu(MENU_EXIT)), Flow::Exit);
        assert_eq!(app.handle(&mut p, Event::Ipc(IpcMessage::Quit)), Flow::Exit);
    }

    #[test]
    fn tray_actions_follow_enabled_state() {
        let (mut app, mut p, hits) = setup("tray");
        app.start(&mut p);
        assert_eq!(app.tray, [(0, "go")]);
        app.handle(&mut p, Event::Menu(MenuId(MENU_ACTION_BASE)));
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Unknown entries are ignored.
        app.handle(&mut p, Event::Menu(MenuId(MENU_ACTION_BASE + 7)));
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);

        // Settings may drop the entry.
        app.store
            .save_module(
                "test_mod",
                &json!({"hotkey": "Win+Shift+C", "tray": false}),
                1,
            )
            .expect("save");
        app.handle(
            &mut p,
            Event::Ipc(IpcMessage::ModuleSettingsChanged {
                module: "test_mod".into(),
            }),
        );
        assert!(app.tray.is_empty());

        // A disabled module adds nothing and its old ids do nothing.
        app.store
            .save_module("test_mod", &json!({"hotkey": "Win+Shift+C"}), 1)
            .expect("save");
        app.handle(
            &mut p,
            Event::Ipc(IpcMessage::ModuleSettingsChanged {
                module: "test_mod".into(),
            }),
        );
        assert_eq!(app.tray.len(), 1);
        app.handle(
            &mut p,
            Event::Ipc(IpcMessage::SetModuleEnabled {
                module: "test_mod".into(),
                enabled: false,
            }),
        );
        assert!(app.tray.is_empty());
        app.handle(&mut p, Event::Menu(MenuId(MENU_ACTION_BASE)));
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn run_action_reaches_active_modules_only() {
        let (mut app, mut p, hits) = setup("run-action");
        app.start(&mut p);
        let run = |app: &mut App, p: &mut FakePlatform, module: &str| {
            app.handle(
                p,
                Event::Ipc(IpcMessage::RunAction {
                    module: module.into(),
                    action: "go".into(),
                }),
            );
        };
        run(&mut app, &mut p, "test_mod");
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        // Unknown tools are ignored.
        run(&mut app, &mut p, "nope");
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        // A tool that is off does nothing.
        app.handle(
            &mut p,
            Event::Ipc(IpcMessage::SetModuleEnabled {
                module: "test_mod".into(),
                enabled: false,
            }),
        );
        run(&mut app, &mut p, "test_mod");
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    /// Default shortcuts of every module are distinct, and on this machine
    /// free to register (an installed Samtix may hold its own ones).
    /// `cargo test -p samtix -- --ignored default_hotkeys_register --nocapture`
    #[test]
    #[ignore = "registers global hotkeys on the desktop"]
    fn default_hotkeys_register() {
        let mut seen = Vec::new();
        for m in builtin_modules() {
            for b in m.hotkeys(&m.default_settings()) {
                assert!(!seen.contains(&b.hotkey), "{} reused", b.hotkey);
                seen.push(b.hotkey);
                let free = samtix_platform::hotkey_available(&b.hotkey);
                eprintln!("{:<16} {:<22} {free:?}", m.id(), b.hotkey.to_string());
                if !["color_picker", "always_on_top"].contains(&m.id()) {
                    assert!(matches!(free, Ok(true)), "{} {}", m.id(), b.hotkey);
                }
            }
        }
    }

    /// Idle memory of the real event loop with the four utility modules on
    /// or off (`SAMTIX_BENCH=on|off`). The older tools stay off so their
    /// hotkeys never clash with an installed Samtix. Settings live in a temp
    /// folder. Run:
    /// `cargo test -p samtix --release default_idle_memory -- --ignored --nocapture`
    #[test]
    #[ignore = "live: runs the Windows event loop for ~14 s and samples memory"]
    fn default_idle_memory() {
        let on = std::env::var("SAMTIX_BENCH").is_ok_and(|v| v == "on");
        let dir = std::env::temp_dir().join(format!("samtix-bench-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = SettingsStore::new(&dir);
        let mut general = GeneralSettings::default();
        for m in builtin_modules() {
            let new = ["undo_close", "disk_map", "port_inspector", "timers"].contains(&m.id());
            general.modules.insert(m.id().to_owned(), new && on);
        }
        use samtix_platform::EventLoop;
        let mut platform = samtix_platform::NativePlatform::new().expect("platform");
        let proxy = platform.proxy();
        let pid = std::process::id();
        let sampler = std::thread::spawn(move || {
            let sample = || {
                std::process::Command::new("powershell")
                    .args([
                        "-NoProfile",
                        "-Command",
                        &format!(
                            "$p = Get-Process -Id {pid}; '{{0:N1}} MB ws, {{1:N1}} MB private, {{2}} ms cpu, {{3}} threads' -f ($p.WorkingSet64/1MB), ($p.PrivateMemorySize64/1MB), [int]$p.TotalProcessorTime.TotalMilliseconds, $p.Threads.Count"
                        ),
                    ])
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
                    .unwrap_or_default()
            };
            std::thread::sleep(std::time::Duration::from_secs(3));
            let a = sample();
            std::thread::sleep(std::time::Duration::from_secs(10));
            let b = sample();
            let _ = proxy.send(Event::Ipc(IpcMessage::Quit));
            (a, b)
        });
        let mut app = App::new(store, general, builtin_modules());
        app.start(&mut platform);
        eprintln!("active: {:?}", app.active_ids());
        platform
            .run(&mut |p, ev| app.handle(p, ev))
            .expect("event loop");
        app.shutdown(&mut platform);
        let (a, b) = sampler.join().expect("sampler");
        eprintln!(
            "modules {}: after 3 s: {a}\nmodules {}: after 13 s: {b}",
            if on { "on" } else { "off" },
            if on { "on" } else { "off" }
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_hotkeys_are_distinct() {
        let mut seen = Vec::new();
        for m in builtin_modules() {
            for b in m.hotkeys(&m.default_settings()) {
                assert!(!seen.contains(&b.hotkey), "{} reused", b.hotkey);
                seen.push(b.hotkey);
            }
        }
        assert!(seen.len() >= 7);
    }

    #[test]
    fn notify_ipc_shows_a_notification() {
        let (mut app, mut p, _) = setup("notify");
        app.start(&mut p);
        app.handle(
            &mut p,
            Event::Ipc(IpcMessage::Notify {
                title: "Samtix".into(),
                body: "done".into(),
            }),
        );
        assert_eq!(p.notifications, ["Samtix"]);
    }
}
