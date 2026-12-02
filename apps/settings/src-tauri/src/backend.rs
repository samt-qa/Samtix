//! Settings logic, kept free of Tauri so it is unit-tested on every OS.
//!
//! Ported from PowerToys `src/settings-ui/Settings.UI.Library/SettingsUtils.cs`
//! (one JSON file per module, defaults when missing),
//! `Settings.UI/ViewModels/GeneralViewModel.cs` (backup/restore, notifying the
//! runner after every change) and `Settings.UI/Helpers/HotkeySettingsControl`
//! (rejecting shortcuts without a modifier). Samtix exports a single JSON bundle
//! instead of PowerToys' backup folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use samtix_core::brand;
use samtix_core::hotkey::Hotkey;
use samtix_core::i18n;
use samtix_core::ipc::IpcMessage;
use samtix_core::module::{Module, Os};
use samtix_core::settings::{
    GeneralSettings, MODULE_VERSION, SettingsStore, merge_defaults, write_json_atomic,
};
use serde::Serialize;
use serde_json::{Value, json};

/// Version of the export bundle written by [`Backend::export`].
pub const EXPORT_FORMAT: u64 = 1;
const RUNTIME_FILE: &str = "runtime_state.json";

/// What the settings UI needs to know about a module without loading it.
#[derive(Debug, Clone)]
pub struct ModuleInfo {
    pub id: &'static str,
    pub supported: bool,
    pub defaults: Value,
}

/// Same list and order as the runner (`apps/runner/src/app.rs`).
pub fn builtin_modules() -> Vec<ModuleInfo> {
    let modules: [Box<dyn Module>; 14] = [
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
    ];
    modules
        .iter()
        .map(|m| ModuleInfo {
            id: m.id(),
            supported: m.is_supported(),
            defaults: m.default_settings(),
        })
        .collect()
}

/// How the settings app reaches the runner. The real one uses the IPC pipe;
/// tests use a recorder.
pub trait Runner {
    /// Deliver `msg`; `false` when the runner is not running.
    fn send(&self, msg: &IpcMessage) -> bool;
}

/// The runner over `samtix_platform::ipc`.
pub struct IpcRunner;

impl Runner for IpcRunner {
    fn send(&self, msg: &IpcMessage) -> bool {
        match samtix_platform::ipc::send(msg) {
            Ok(()) => true,
            Err(e) => {
                tracing::debug!("runner not reachable: {e}");
                false
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ModuleState {
    pub id: &'static str,
    pub supported: bool,
    pub settings: Value,
    pub defaults: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeState {
    pub runner_running: bool,
    /// Contents of `runtime_state.json` while the runner is up, else `null`.
    pub runner: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppState {
    pub general: GeneralSettings,
    pub modules: Vec<ModuleState>,
    pub runtime: RuntimeState,
    pub os: &'static str,
    pub version: &'static str,
    pub config_dir: String,
    pub repository_url: &'static str,
    pub releases_api_url: &'static str,
    pub initial_page: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum HotkeyCheck {
    /// Not a hotkey we can register (unknown key, no modifier...).
    Invalid,
    Free {
        hotkey: String,
    },
    /// Registered by another program.
    Taken {
        hotkey: String,
    },
    /// This OS cannot tell yet.
    Unknown {
        hotkey: String,
    },
}

/// Parse `text` and ask the OS through `available` whether it is free.
pub fn check_hotkey(
    text: &str,
    available: impl Fn(&Hotkey) -> samtix_platform::Result<bool>,
) -> HotkeyCheck {
    let Ok(hotkey) = text.parse::<Hotkey>() else {
        return HotkeyCheck::Invalid;
    };
    let canonical = hotkey.to_string();
    match available(&hotkey) {
        Ok(true) => HotkeyCheck::Free { hotkey: canonical },
        Ok(false) => HotkeyCheck::Taken { hotkey: canonical },
        Err(_) => HotkeyCheck::Unknown { hotkey: canonical },
    }
}

pub struct Backend<R> {
    store: SettingsStore,
    modules: Vec<ModuleInfo>,
    runner: R,
}

impl<R: Runner> Backend<R> {
    pub fn new(store: SettingsStore, modules: Vec<ModuleInfo>, runner: R) -> Self {
        Self {
            store,
            modules,
            runner,
        }
    }

    pub fn config_dir(&self) -> &Path {
        self.store.dir()
    }

    fn module(&self, id: &str) -> Result<&ModuleInfo> {
        self.modules
            .iter()
            .find(|m| m.id == id)
            .with_context(|| format!("unknown module `{id}`"))
    }

    fn general(&self) -> GeneralSettings {
        self.store.load_general().unwrap_or_else(|e| {
            tracing::warn!("general.json unreadable, using defaults: {e}");
            GeneralSettings::default()
        })
    }

    fn module_settings(&self, m: &ModuleInfo) -> Value {
        self.store
            .load_module(m.id, &m.defaults, &[])
            .unwrap_or_else(|e| {
                tracing::warn!("{}.json unreadable, using defaults: {e}", m.id);
                m.defaults.clone()
            })
    }

    pub fn state(&self, initial_page: Option<String>) -> AppState {
        let modules = self
            .modules
            .iter()
            .map(|m| ModuleState {
                id: m.id,
                supported: m.supported,
                settings: self.module_settings(m),
                defaults: m.defaults.clone(),
            })
            .collect();
        AppState {
            general: self.general(),
            modules,
            runtime: self.runtime(),
            os: os_name(Os::current()),
            version: env!("CARGO_PKG_VERSION"),
            config_dir: self.store.dir().display().to_string(),
            repository_url: brand::REPOSITORY_URL,
            releases_api_url: brand::RELEASES_API_URL,
            initial_page,
        }
    }

    pub fn runtime(&self) -> RuntimeState {
        let running = self.runner.send(&IpcMessage::Ping);
        let runner = if running {
            std::fs::read(self.store.dir().join(RUNTIME_FILE))
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or(Value::Null)
        } else {
            Value::Null
        };
        RuntimeState {
            runner_running: running,
            runner,
        }
    }

    pub fn save_general(&self, general: &GeneralSettings) -> Result<()> {
        let mut general = general.clone();
        general.language = i18n::normalize(&general.language).to_owned();
        self.store.save_general(&general)?;
        self.runner.send(&IpcMessage::GeneralSettingsChanged);
        Ok(())
    }

    /// Ask the runner to run `action` of `module`; `false` when it is not
    /// running.
    pub fn run_action(&self, module: &str, action: &str) -> bool {
        self.runner.send(&IpcMessage::RunAction {
            module: module.to_owned(),
            action: action.to_owned(),
        })
    }

    /// Write the given keys of a module's settings. Only these keys change:
    /// the rest is read back from the file, so keys another window wrote
    /// meanwhile (e.g. the folder templates saved by Quick Folders) are kept.
    pub fn save_module(&self, id: &str, settings: &Value) -> Result<()> {
        let m = self.module(id)?;
        let Some(patch) = settings.as_object() else {
            bail!("settings for `{id}` must be a JSON object");
        };
        let mut current = self.module_settings(m);
        if let Some(obj) = current.as_object_mut() {
            for (k, v) in patch {
                obj.insert(k.clone(), v.clone());
            }
        }
        let merged = merge_defaults(&m.defaults, &current);
        self.store.save_module(m.id, &merged, MODULE_VERSION)?;
        self.runner.send(&IpcMessage::ModuleSettingsChanged {
            module: m.id.to_owned(),
        });
        Ok(())
    }

    /// Write every setting into one JSON file the user can keep or move.
    pub fn export(&self, path: &Path) -> Result<()> {
        let modules: BTreeMap<&str, Value> = self
            .modules
            .iter()
            .map(|m| (m.id, self.module_settings(m)))
            .collect();
        let bundle = json!({
            "app": brand::APP_ID,
            "format": EXPORT_FORMAT,
            "app_version": env!("CARGO_PKG_VERSION"),
            "general": self.general(),
            "modules": modules,
        });
        write_json_atomic(path, &bundle).with_context(|| format!("cannot write {}", path.display()))
    }

    /// Restore a bundle written by [`Self::export`]. Unknown modules are
    /// skipped and missing keys fall back to defaults.
    pub fn import(&self, path: &Path) -> Result<()> {
        let bytes =
            std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
        let bundle: Value = serde_json::from_slice(&bytes).context("not a JSON file")?;
        if bundle.get("app").and_then(Value::as_str) != Some(brand::APP_ID) {
            bail!("not a Samtix settings file");
        }
        let format = bundle.get("format").and_then(Value::as_u64).unwrap_or(0);
        if format == 0 || format > EXPORT_FORMAT {
            bail!("unsupported settings file format {format}");
        }
        if let Some(general) = bundle.get("general") {
            let general: GeneralSettings =
                serde_json::from_value(general.clone()).context("invalid general settings")?;
            self.save_general(&general)?;
        }
        if let Some(modules) = bundle.get("modules").and_then(Value::as_object) {
            for (id, settings) in modules {
                match self.module(id) {
                    Ok(_) => self.save_module(id, settings)?,
                    Err(_) => tracing::warn!("import: skipping unknown module `{id}`"),
                }
            }
        }
        Ok(())
    }
}

pub fn os_name(os: Os) -> &'static str {
    match os {
        Os::Windows => "windows",
        Os::Linux => "linux",
        Os::Macos => "macos",
    }
}

/// `samtix` next to this executable.
pub fn runner_exe() -> Option<PathBuf> {
    let name = format!("samtix{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()?
        .parent()
        .map(|d| d.join(name))
        .filter(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Recorder {
        up: bool,
        sent: Mutex<Vec<IpcMessage>>,
    }

    impl Runner for Recorder {
        fn send(&self, msg: &IpcMessage) -> bool {
            if let Ok(mut s) = self.sent.lock() {
                s.push(msg.clone());
            }
            self.up
        }
    }

    fn backend(dir: &Path) -> Backend<Recorder> {
        Backend::new(
            SettingsStore::new(dir),
            builtin_modules(),
            Recorder {
                up: true,
                ..Default::default()
            },
        )
    }

    fn sent(b: &Backend<Recorder>) -> Vec<IpcMessage> {
        b.runner.sent.lock().map(|s| s.clone()).unwrap_or_default()
    }

    #[test]
    fn fresh_state_uses_defaults() {
        let dir = tempfile::tempdir().expect("tempdir");
        let b = backend(dir.path());
        let s = b.state(Some("general".into()));
        assert_eq!(s.general, GeneralSettings::default());
        assert_eq!(s.modules.len(), 14);
        let cp = s
            .modules
            .iter()
            .find(|m| m.id == "color_picker")
            .expect("cp");
        assert_eq!(cp.settings["hotkey"], "Win+Shift+C");
        assert_eq!(s.initial_page.as_deref(), Some("general"));
        assert!(s.runtime.runner_running);
    }

    #[test]
    fn save_writes_file_and_notifies_runner() {
        let dir = tempfile::tempdir().expect("tempdir");
        let b = backend(dir.path());

        let g = GeneralSettings {
            language: "en-US".into(),
            ..Default::default()
        };
        b.save_general(&g).expect("save general");
        assert_eq!(b.state(None).general.language, "en", "language normalised");

        b.save_module("always_on_top", &json!({"frame_thickness": 9}))
            .expect("save module");
        let s = b.state(None);
        let aot = s
            .modules
            .iter()
            .find(|m| m.id == "always_on_top")
            .expect("aot");
        assert_eq!(aot.settings["frame_thickness"], 9);
        assert_eq!(aot.settings["hotkey"], "Win+Ctrl+T", "defaults merged");

        let msgs = sent(&b);
        assert!(msgs.contains(&IpcMessage::GeneralSettingsChanged));
        assert!(msgs.contains(&IpcMessage::ModuleSettingsChanged {
            module: "always_on_top".into()
        }));
    }

    /// The settings window sends only what it changed, so a key written by
    /// another window in the meantime survives.
    #[test]
    fn saving_keeps_keys_written_elsewhere() {
        let dir = tempfile::tempdir().expect("tempdir");
        let b = backend(dir.path());
        // Quick Folders saves a template while the settings window is open.
        let store = SettingsStore::new(dir.path());
        let mut on_disk = b.module_settings(b.module("rename").expect("rename"));
        on_disk["folder_templates"] = json!([{"name": "Project", "text": "src
  docs"}]);
        store
            .save_module("rename", &on_disk, MODULE_VERSION)
            .expect("quick folders save");
        // The settings window then changes one switch.
        b.save_module("rename", &json!({"folders_series": false}))
            .expect("settings save");
        let after = b.module_settings(b.module("rename").expect("rename"));
        assert_eq!(after["folders_series"], false);
        assert_eq!(after["folder_templates"][0]["name"], "Project");
    }

    #[test]
    fn rejects_unknown_module_and_non_objects() {
        let dir = tempfile::tempdir().expect("tempdir");
        let b = backend(dir.path());
        assert!(b.save_module("nope", &json!({})).is_err());
        assert!(b.save_module("rename", &json!([1, 2])).is_err());
    }

    #[test]
    fn export_import_round_trip() {
        let src = tempfile::tempdir().expect("tempdir");
        let a = backend(src.path());
        a.save_general(&GeneralSettings {
            language: "en".into(),
            run_at_startup: true,
            ..Default::default()
        })
        .expect("save");
        a.save_module("color_picker", &json!({"hotkey": "Ctrl+Alt+F9"}))
            .expect("save");
        let file = src.path().join("backup.json");
        a.export(&file).expect("export");

        let dst = tempfile::tempdir().expect("tempdir");
        let b = backend(dst.path());
        b.import(&file).expect("import");
        let s = b.state(None);
        assert_eq!(s.general.language, "en");
        assert!(s.general.run_at_startup);
        let cp = s
            .modules
            .iter()
            .find(|m| m.id == "color_picker")
            .expect("cp");
        assert_eq!(cp.settings["hotkey"], "Ctrl+Alt+F9");
    }

    #[test]
    fn import_rejects_foreign_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let b = backend(dir.path());
        let f = dir.path().join("x.json");
        std::fs::write(&f, r#"{"app":"Other","format":1}"#).expect("write");
        assert!(b.import(&f).is_err());
        std::fs::write(&f, r#"{"app":"Samtix","format":99}"#).expect("write");
        assert!(b.import(&f).is_err());
        std::fs::write(&f, "not json").expect("write");
        assert!(b.import(&f).is_err());
    }

    #[test]
    fn runtime_is_null_when_runner_is_down() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join(RUNTIME_FILE), r#"{"pid":1}"#).expect("write");
        let b = Backend::new(
            SettingsStore::new(dir.path()),
            builtin_modules(),
            Recorder::default(),
        );
        let r = b.runtime();
        assert!(!r.runner_running);
        assert!(r.runner.is_null(), "stale state must not be shown");
    }

    #[test]
    fn hotkey_check() {
        assert_eq!(check_hotkey("C", |_| Ok(true)), HotkeyCheck::Invalid);
        assert_eq!(check_hotkey("Win+Nope", |_| Ok(true)), HotkeyCheck::Invalid);
        assert_eq!(
            check_hotkey("shift+win+c", |_| Ok(true)),
            HotkeyCheck::Free {
                hotkey: "Win+Shift+C".into()
            }
        );
        assert_eq!(
            check_hotkey("Ctrl+Alt+F9", |_| Ok(false)),
            HotkeyCheck::Taken {
                hotkey: "Ctrl+Alt+F9".into()
            }
        );
        assert!(matches!(
            check_hotkey("Ctrl+Alt+F9", |_| Err(
                samtix_platform::PlatformError::Unsupported
            )),
            HotkeyCheck::Unknown { .. }
        ));
    }
}
