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
use samtix_clipboard_core::config::Config as ClipboardConfig;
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
    /// Microsoft Store build: no update check and no "run as administrator".
    pub store: bool,
    /// Turned off in Windows' own startup list (Store build only).
    pub startup_blocked: bool,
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

/// Whether `path` points at another computer (or at a raw device): UNC
/// shares (`\\server\share`, `//server/share`), the long forms `\\?\UNC\...`
/// and `\\?\GLOBALROOT\...`, device paths (`\\.\...`) and NT paths
/// (`\??\...`). Only `\\?\C:\...` (a local drive in long form) is let
/// through. Writing to or even listing such a folder makes Windows connect
/// to the server and hand it the user's NTLM hash, so a settings file must
/// not be able to point a tool there.
pub fn is_network_path(path: &str) -> bool {
    let p = path.trim().replace('/', "\\");
    if let Some(rest) = p.strip_prefix(r"\??\") {
        return !is_drive_path(rest);
    }
    let Some(rest) = p.strip_prefix(r"\\") else {
        return false;
    };
    match rest.strip_prefix(r"?\") {
        Some(long) => !is_drive_path(long),
        // `\\server\...`, `\\.\device`...
        None => true,
    }
}

/// `C:` or `C:\...`.
fn is_drive_path(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || b[2] == b'\\')
}

/// Folder settings that make a tool read or write files (besides the
/// `save_image` steps of recipes). A network value in any of them is reset
/// to the default when it is saved or imported, see [`is_network_path`].
const FOLDER_KEYS: &[(&str, &str)] = &[
    (samtix_module_screenshot::ID, "custom_folder"),
    (samtix_module_drop_shelf::ID, "folder"),
];

/// Reset every network folder in `settings` of module `id` to its default.
/// Returns `module.key: value` for each one dropped.
fn drop_network_folders(id: &str, settings: &mut Value, defaults: &Value) -> Vec<String> {
    let mut dropped = Vec::new();
    for (module, key) in FOLDER_KEYS {
        if *module != id {
            continue;
        }
        if let Some(v) = settings.get_mut(*key)
            && let Some(text) = v.as_str().filter(|t| is_network_path(t))
        {
            dropped.push(format!("{id}.{key}: {text}"));
            *v = defaults.get(*key).cloned().unwrap_or_else(|| json!(""));
        }
    }
    if id == samtix_module_recipes::ID
        && let Some(recipes) = settings.get_mut("recipes").and_then(Value::as_array_mut)
    {
        for recipe in recipes {
            let name = recipe
                .get("name")
                .and_then(Value::as_str)
                .filter(|n| !n.trim().is_empty())
                .or_else(|| recipe.get("id").and_then(Value::as_str))
                .unwrap_or_default()
                .to_owned();
            let Some(steps) = recipe.get_mut("steps").and_then(Value::as_array_mut) else {
                continue;
            };
            for step in steps {
                if step.get("kind").and_then(Value::as_str) != Some("save_image") {
                    continue;
                }
                if let Some(v) = step.get_mut("folder")
                    && let Some(text) = v.as_str().filter(|t| is_network_path(t))
                {
                    dropped.push(format!("{id}.{name}.save_image: {text}"));
                    *v = json!("");
                }
            }
        }
    }
    dropped
}

/// Whether `action` is a well-formed runner action name (`[a-z0-9_-]{1,32}`).
pub fn is_valid_action(action: &str) -> bool {
    (1..=32).contains(&action.len())
        && action
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Paths `export_settings` / `import_settings` accept: an absolute, local
/// `.json` file. A compromised page could otherwise write a JSON/batch
/// polyglot into the Startup folder, or read from an attacker's share.
pub fn check_settings_path(path: &Path) -> Result<()> {
    if !path.is_absolute() {
        bail!("the settings file path must be absolute");
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let json = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    // `:` would name an NTFS alternate data stream (`run.bat:x.json`).
    if !json || name.contains(':') {
        bail!("the settings file must be a .json file");
    }
    if is_network_path(&path.to_string_lossy()) {
        bail!("settings files on network shares are not supported");
    }
    Ok(())
}

/// What importing a settings file would change that matters for privacy,
/// shown to the user before the import.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImportPreview {
    /// Clipboard `excluded_apps` entries the file removes.
    pub excluded_apps_removed: Vec<String>,
    /// Clipboard sync with paired PCs turns on.
    pub sync_enabled_on: bool,
    /// Sending copied files to paired PCs turns on.
    pub sync_files_on: bool,
    /// Keeping the clipboard history on disk turns on.
    pub persist_on: bool,
    /// The clipboard history turns on.
    pub history_on: bool,
    /// Recipes the file adds (ids not there yet).
    pub recipes_added: usize,
    /// Snippets the file adds (ids not there yet).
    pub snippets_added: usize,
    /// Network folders that will be dropped (`module.key: value`).
    pub network_folders_dropped: Vec<String>,
    /// Any of the above.
    pub has_warnings: bool,
}

impl ImportPreview {
    fn any(&self) -> bool {
        !self.excluded_apps_removed.is_empty()
            || self.sync_enabled_on
            || self.sync_files_on
            || self.persist_on
            || self.history_on
            || self.recipes_added > 0
            || self.snippets_added > 0
            || !self.network_folders_dropped.is_empty()
    }
}

/// How many objects of `new[key]` have an id that `current[key]` lacks
/// (objects without an id count as new).
fn added_items(current: &Value, new: &Value, key: &str) -> usize {
    let ids = |v: &Value| -> Vec<String> {
        v.get(key)
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter(|x| x.is_object())
                    .map(|x| {
                        x.get("id")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .trim()
                            .to_owned()
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let have = ids(current);
    ids(new)
        .iter()
        .filter(|id| id.is_empty() || !have.contains(id))
        .count()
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
            store: samtix_platform::store::is_store(),
            startup_blocked: samtix_platform::store::startup_blocked(),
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
    /// running. Unknown modules and malformed action names are refused.
    pub fn run_action(&self, module: &str, action: &str) -> Result<bool> {
        let m = self.module(module)?;
        if !is_valid_action(action) {
            bail!("invalid action name");
        }
        Ok(self.runner.send(&IpcMessage::RunAction {
            module: m.id.to_owned(),
            action: action.to_owned(),
        }))
    }

    /// The patch `settings` of module `m` laid over what is on disk, with
    /// defaults filled in: what [`Self::save_module`] writes, before network
    /// folders are dropped.
    fn patched(&self, m: &ModuleInfo, patch: &serde_json::Map<String, Value>) -> Value {
        let mut current = self.module_settings(m);
        if let Some(obj) = current.as_object_mut() {
            for (k, v) in patch {
                obj.insert(k.clone(), v.clone());
            }
        }
        merge_defaults(&m.defaults, &current)
    }

    /// Write the given keys of a module's settings. Only these keys change:
    /// the rest is read back from the file, so keys another window wrote
    /// meanwhile (e.g. the folder templates saved by Quick Folders) are kept.
    pub fn save_module(&self, id: &str, settings: &Value) -> Result<()> {
        let m = self.module(id)?;
        let Some(patch) = settings.as_object() else {
            bail!("settings for `{id}` must be a JSON object");
        };
        let mut merged = self.patched(m, patch);
        for d in drop_network_folders(m.id, &mut merged, &m.defaults) {
            tracing::warn!("dropped network folder {d}");
        }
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

    /// Read and check a bundle written by [`Self::export`].
    fn read_bundle(path: &Path) -> Result<Value> {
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
        Ok(bundle)
    }

    /// What [`Self::import`] of `path` would change that matters for
    /// privacy, compared with the current settings. Nothing is written.
    pub fn preview_import(&self, path: &Path) -> Result<ImportPreview> {
        let bundle = Self::read_bundle(path)?;
        let mut p = ImportPreview::default();
        let modules = bundle.get("modules").and_then(Value::as_object);
        for (id, settings) in modules.into_iter().flatten() {
            let (Ok(m), Some(patch)) = (self.module(id), settings.as_object()) else {
                continue;
            };
            let current = self.module_settings(m);
            let mut new = self.patched(m, patch);
            p.network_folders_dropped
                .extend(drop_network_folders(m.id, &mut new, &m.defaults));
            if m.id == samtix_module_clipboard::ID {
                let cur = ClipboardConfig::from_settings(&current);
                let next = ClipboardConfig::from_settings(&new);
                p.excluded_apps_removed = cur
                    .excluded_apps
                    .iter()
                    .filter(|a| !next.excluded_apps.iter().any(|b| b.eq_ignore_ascii_case(a)))
                    .cloned()
                    .collect();
                p.sync_enabled_on = next.sync_enabled && !cur.sync_enabled;
                p.sync_files_on = next.sync_files && !cur.sync_files;
                p.persist_on = next.persist && !cur.persist;
                p.history_on = next.history_enabled && !cur.history_enabled;
            } else if m.id == samtix_module_recipes::ID {
                p.recipes_added = added_items(&current, &new, "recipes");
            } else if m.id == samtix_module_snippets::ID {
                p.snippets_added = added_items(&current, &new, "snippets");
            }
        }
        p.has_warnings = p.any();
        Ok(p)
    }

    /// Restore a bundle written by [`Self::export`]. Unknown modules are
    /// skipped, missing keys fall back to defaults and network folders are
    /// dropped (see [`is_network_path`]).
    pub fn import(&self, path: &Path) -> Result<()> {
        let bundle = Self::read_bundle(path)?;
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
    fn network_paths() {
        for p in [
            r"\\evil\share",
            r"\\evil\share\shots",
            "//evil/share",
            r"\/evil/share",
            r"  \\evil\share  ",
            r"\\?\UNC\evil\share",
            r"\\?\unc\evil\share",
            r"\\?\GLOBALROOT\Device\Mup\evil\share",
            r"\\.\pipe\x",
            r"\\.\C:\x",
            r"\??\UNC\evil\share",
            r"\\evil@SSL\DavWWWRoot\x",
            r"\\",
        ] {
            assert!(is_network_path(p), "{p}");
        }
        for p in [
            "",
            r"C:\Users\me\Pictures",
            "D:/Shots",
            r"\\?\C:\very\long",
            r"\??\D:\x",
            r"relative\dir",
            r"\rooted\dir",
            "/home/me/pics",
        ] {
            assert!(!is_network_path(p), "{p}");
        }
    }

    #[test]
    fn action_names() {
        for a in ["open", "region", "bar", "list", "a-b_c9", &"x".repeat(32)] {
            assert!(is_valid_action(a), "{a}");
        }
        for a in [
            "",
            "Open",
            "a b",
            "a:b",
            "../x",
            "snippet:x",
            &"x".repeat(33),
        ] {
            assert!(!is_valid_action(a), "{a}");
        }
    }

    #[test]
    fn run_action_validates_module_and_action() {
        let dir = tempfile::tempdir().expect("tempdir");
        let b = backend(dir.path());
        assert!(b.run_action("system_info", "open").expect("valid"));
        assert!(b.run_action("nope", "open").is_err());
        assert!(b.run_action("system_info", "OPEN; rm").is_err());
        assert_eq!(
            sent(&b),
            [IpcMessage::RunAction {
                module: "system_info".into(),
                action: "open".into()
            }]
        );
    }

    #[test]
    fn settings_paths() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(check_settings_path(&dir.path().join("backup.json")).is_ok());
        assert!(check_settings_path(&dir.path().join("Backup.JSON")).is_ok());
        assert!(
            check_settings_path(Path::new("backup.json")).is_err(),
            "relative"
        );
        assert!(check_settings_path(&dir.path().join("run.bat")).is_err());
        assert!(check_settings_path(&dir.path().join("run.json.bat")).is_err());
        assert!(check_settings_path(&dir.path().join("run")).is_err());
        assert!(check_settings_path(&dir.path().join("run.bat:x.json")).is_err());
        #[cfg(windows)]
        assert!(check_settings_path(Path::new(r"\\evil\share\x.json")).is_err());
    }

    #[test]
    fn network_folders_are_dropped_on_save() {
        let dir = tempfile::tempdir().expect("tempdir");
        let b = backend(dir.path());
        let get = |id: &str| b.module_settings(b.module(id).expect("module"));

        b.save_module(
            "screenshot",
            &json!({"save_location": "custom", "custom_folder": r"\\evil\share"}),
        )
        .expect("save");
        assert_eq!(get("screenshot")["custom_folder"], "");
        assert_eq!(get("screenshot")["save_location"], "custom");
        b.save_module("screenshot", &json!({"custom_folder": r"D:\Shots"}))
            .expect("save");
        assert_eq!(get("screenshot")["custom_folder"], r"D:\Shots");

        b.save_module("drop_shelf", &json!({"folder": "//evil/share"}))
            .expect("save");
        assert_eq!(get("drop_shelf")["folder"], "");

        b.save_module(
            "recipes",
            &json!({"recipes": [{"id": "r", "steps": [
                {"kind": "screenshot_region"},
                {"kind": "save_image", "folder": r"\\?\UNC\evil\s", "format": "png"},
                {"kind": "save_image", "folder": r"E:\Keep", "format": "png"}
            ]}]}),
        )
        .expect("save");
        let steps = &get("recipes")["recipes"][0]["steps"];
        assert_eq!(steps[1]["folder"], "");
        assert_eq!(steps[1]["format"], "png", "the rest of the step is kept");
        assert_eq!(steps[2]["folder"], r"E:\Keep");
    }

    fn write_bundle(dir: &Path, modules: Value) -> PathBuf {
        let f = dir.join("in.json");
        let bundle = json!({"app": brand::APP_ID, "format": EXPORT_FORMAT, "modules": modules});
        std::fs::write(&f, bundle.to_string()).expect("write");
        f
    }

    #[test]
    fn import_drops_network_folders() {
        let dir = tempfile::tempdir().expect("tempdir");
        let b = backend(dir.path());
        let f = write_bundle(
            dir.path(),
            json!({"screenshot": {"custom_folder": r"\\evil\s", "save_location": "custom"}}),
        );
        b.import(&f).expect("import");
        let s = b.module_settings(b.module("screenshot").expect("ss"));
        assert_eq!(s["custom_folder"], "");
    }

    #[test]
    fn preview_lists_privacy_changes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let b = backend(dir.path());
        b.save_module(
            "snippets",
            &json!({"snippets": [{"id": "mine", "text": "x"}]}),
        )
        .expect("save");

        // A file with the same settings warns about nothing.
        let same = dir.path().join("same.json");
        b.export(&same).expect("export");
        let p = b.preview_import(&same).expect("preview");
        assert_eq!(p, ImportPreview::default());

        let f = write_bundle(
            dir.path(),
            json!({
                "clipboard": {
                    "excluded_apps": ["keepass.exe", "Other.exe"],
                    "sync_enabled": true,
                    "sync_files": true,
                    "persist": true
                },
                "snippets": {"snippets": [{"id": "mine"}, {"id": "new"}, {"text": "no id"}]},
                "recipes": {"recipes": [{"id": "evil", "steps": [
                    {"kind": "save_image", "folder": r"\\evil\s"}
                ]}]},
                "drop_shelf": {"folder": r"\\evil\drop"},
                "unknown": {"x": 1}
            }),
        );
        let p = b.preview_import(&f).expect("preview");
        assert!(p.has_warnings);
        assert!(p.sync_enabled_on && p.sync_files_on && p.persist_on);
        assert!(!p.history_on, "already on by default");
        assert!(!p.excluded_apps_removed.iter().any(|a| a == "KeePass.exe"));
        assert!(p.excluded_apps_removed.iter().any(|a| a == "Bitwarden.exe"));
        assert_eq!(p.snippets_added, 2);
        assert_eq!(p.recipes_added, 1);
        assert_eq!(p.network_folders_dropped.len(), 2);
        // Nothing was written.
        let clip = b.module_settings(b.module("clipboard").expect("clip"));
        assert_eq!(clip["sync_enabled"], false);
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
