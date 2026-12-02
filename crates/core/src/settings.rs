//! Settings schema, versioned migrations and atomic persistence.
//!
//! Behaviour derived from PowerToys `src/common/SettingsAPI/settings_helpers.cpp`
//! (one JSON file per module under a per-user folder) and
//! `src/runner/general_settings.cpp` (general settings + enabled modules map).
//!
//! Layout inside the config directory:
//! - `general.json`         — [`GeneralSettings`]
//! - `<module_id>.json`     — `{ "version": N, "settings": { ... } }`
//!
//! The directory itself is chosen by `samtix-platform` (`%APPDATA%\Samt\Samtix`
//! on Windows), keeping this crate OS-independent.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const GENERAL_FILE: &str = "general";
pub const GENERAL_VERSION: u32 = 1;
pub const MODULE_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("I/O error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid JSON in {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("invalid settings id `{0}`")]
    InvalidId(String),
    #[error("settings version {found} is newer than supported {supported}")]
    TooNew { found: u32, supported: u32 },
}

pub type Result<T> = std::result::Result<T, SettingsError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralSettings {
    pub version: u32,
    /// `"ar"` or `"en"`.
    pub language: String,
    pub theme: Theme,
    pub run_at_startup: bool,
    pub run_elevated: bool,
    /// Windows 11: show the "Samtix" submenu in File Explorer's short menu
    /// (instead of separate entries under "Show more options").
    pub windows11_menu: bool,
    /// Shortcut conflicts the user chose to ignore (hotkey text such as
    /// `Win+Shift+C`); the Home page stops counting them.
    pub ignored_conflicts: Vec<String>,
    /// Module id → enabled.
    pub modules: BTreeMap<String, bool>,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            version: GENERAL_VERSION,
            language: "ar".into(),
            theme: Theme::System,
            run_at_startup: false,
            run_elevated: false,
            windows11_menu: true,
            ignored_conflicts: Vec::new(),
            modules: BTreeMap::new(),
        }
    }
}

impl GeneralSettings {
    /// Modules default to enabled, like PowerToys.
    pub fn is_enabled(&self, id: &str) -> bool {
        self.modules.get(id).copied().unwrap_or(true)
    }
}

/// One migration step: upgrades a JSON document from version `n` to `n + 1`.
pub type Migration = fn(&mut Value);

/// Apply `steps[from-1..]` so a document at version `from` reaches
/// `steps.len() + 1`. Version 1 needs no steps.
pub fn migrate(doc: &mut Value, from: u32, steps: &[Migration]) -> Result<u32> {
    let current = steps.len() as u32 + 1;
    if from > current {
        return Err(SettingsError::TooNew {
            found: from,
            supported: current,
        });
    }
    for step in steps.iter().skip(from.saturating_sub(1) as usize) {
        step(doc);
    }
    Ok(current)
}

/// Migrations for `general.json`; index 0 upgrades v1 → v2, and so on.
const GENERAL_MIGRATIONS: &[Migration] = &[];

/// Overlay `stored` on `defaults` (recursively for objects) so keys added in
/// newer versions get their default value and unknown keys are kept.
pub fn merge_defaults(defaults: &Value, stored: &Value) -> Value {
    match (defaults, stored) {
        (Value::Object(d), Value::Object(s)) => {
            let mut out: Map<String, Value> = d.clone();
            for (k, v) in s {
                let merged = match d.get(k) {
                    Some(dv) => merge_defaults(dv, v),
                    None => v.clone(),
                };
                out.insert(k.clone(), merged);
            }
            Value::Object(out)
        }
        (_, Value::Null) => defaults.clone(),
        (_, s) => s.clone(),
    }
}

/// Reads and writes settings files in one directory.
#[derive(Debug, Clone)]
pub struct SettingsStore {
    dir: PathBuf,
}

impl SettingsStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn path_for(&self, id: &str) -> Result<PathBuf> {
        let valid = !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !valid {
            return Err(SettingsError::InvalidId(id.to_owned()));
        }
        Ok(self.dir.join(format!("{id}.json")))
    }

    fn read_json(&self, path: &Path) -> Result<Option<Value>> {
        match fs::read(path) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes)
                    .map(Some)
                    .map_err(|source| SettingsError::Json {
                        path: path.to_owned(),
                        source,
                    })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(SettingsError::Io {
                path: path.to_owned(),
                source,
            }),
        }
    }

    pub fn load_general(&self) -> Result<GeneralSettings> {
        let path = self.path_for(GENERAL_FILE)?;
        let Some(mut doc) = self.read_json(&path)? else {
            return Ok(GeneralSettings::default());
        };
        let from = version_of(&doc);
        let version = migrate(&mut doc, from, GENERAL_MIGRATIONS)?;
        let mut s: GeneralSettings =
            serde_json::from_value(doc).map_err(|source| SettingsError::Json { path, source })?;
        s.version = version;
        Ok(s)
    }

    pub fn save_general(&self, s: &GeneralSettings) -> Result<()> {
        let path = self.path_for(GENERAL_FILE)?;
        let doc = serde_json::to_value(s).map_err(|source| SettingsError::Json {
            path: path.clone(),
            source,
        })?;
        write_json_atomic(&path, &doc)
    }

    /// Load a module's settings merged over `defaults`, running `migrations`.
    pub fn load_module(
        &self,
        id: &str,
        defaults: &Value,
        migrations: &[Migration],
    ) -> Result<Value> {
        let path = self.path_for(id)?;
        let Some(mut doc) = self.read_json(&path)? else {
            return Ok(defaults.clone());
        };
        let from = version_of(&doc);
        migrate(&mut doc, from, migrations)?;
        let stored = doc.get("settings").cloned().unwrap_or(Value::Null);
        Ok(merge_defaults(defaults, &stored))
    }

    pub fn save_module(&self, id: &str, settings: &Value, version: u32) -> Result<()> {
        let path = self.path_for(id)?;
        let doc = serde_json::json!({ "version": version, "settings": settings });
        write_json_atomic(&path, &doc)
    }
}

fn version_of(doc: &Value) -> u32 {
    doc.get("version")
        .and_then(Value::as_u64)
        .map_or(1, |v| u32::try_from(v).unwrap_or(u32::MAX))
}

/// Write JSON atomically: write a sibling temp file, flush it to disk, then
/// rename over the target (rename replaces atomically on NTFS and POSIX).
pub fn write_json_atomic(path: &Path, value: &Value) -> Result<()> {
    let io_err = |source| SettingsError::Io {
        path: path.to_owned(),
        source,
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io_err)?;
    }
    let mut bytes = serde_json::to_vec_pretty(value).map_err(|source| SettingsError::Json {
        path: path.to_owned(),
        source,
    })?;
    bytes.push(b'\n');
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    let result = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map_err(io_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("samt-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn general_defaults_when_missing_and_roundtrip() {
        let dir = temp_dir("general");
        let store = SettingsStore::new(&dir);
        let mut g = store.load_general().expect("load");
        assert_eq!(g, GeneralSettings::default());
        assert!(g.is_enabled("color_picker"));
        g.language = "en".into();
        g.theme = Theme::Dark;
        g.modules.insert("color_picker".into(), false);
        store.save_general(&g).expect("save");
        let back = store.load_general().expect("reload");
        assert_eq!(back, g);
        assert!(!back.is_enabled("color_picker"));
        // No temp files left behind.
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .expect("dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn module_settings_merge_new_defaults() {
        let dir = temp_dir("module");
        let store = SettingsStore::new(&dir);
        store
            .save_module(
                "color_picker",
                &json!({"hotkey": "Win+Alt+C", "extra": 1}),
                1,
            )
            .expect("save");
        let defaults = json!({"hotkey": "Win+Shift+C", "history": 20, "nested": {"a": 1}});
        let v = store
            .load_module("color_picker", &defaults, &[])
            .expect("load");
        assert_eq!(v["hotkey"], "Win+Alt+C");
        assert_eq!(v["history"], 20);
        assert_eq!(v["nested"]["a"], 1);
        assert_eq!(v["extra"], 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn migrations_run_from_stored_version() {
        fn v1_to_v2(d: &mut Value) {
            if let Some(o) = d.as_object_mut() {
                o.insert(
                    "renamed".into(),
                    o.get("old").cloned().unwrap_or(Value::Null),
                );
                o.remove("old");
            }
        }
        fn v2_to_v3(d: &mut Value) {
            if let Some(o) = d.as_object_mut() {
                o.insert("added".into(), json!(true));
            }
        }
        let steps: &[Migration] = &[v1_to_v2, v2_to_v3];
        let mut doc = json!({"old": 5});
        assert_eq!(migrate(&mut doc, 1, steps).expect("migrate"), 3);
        assert_eq!(doc, json!({"renamed": 5, "added": true}));

        let mut doc = json!({"x": 1});
        migrate(&mut doc, 3, steps).expect("noop");
        assert_eq!(doc, json!({"x": 1}));

        assert!(matches!(
            migrate(&mut doc, 9, steps),
            Err(SettingsError::TooNew { .. })
        ));
    }

    #[test]
    fn rejects_path_traversal_ids() {
        let store = SettingsStore::new("x");
        assert!(store.path_for("../evil").is_err());
        assert!(store.path_for("a/b").is_err());
        assert!(store.path_for("").is_err());
        assert!(store.path_for("always_on_top").is_ok());
    }

    #[test]
    fn corrupt_file_is_an_error_not_a_panic() {
        let dir = temp_dir("corrupt");
        fs::create_dir_all(&dir).expect("mkdir");
        fs::write(dir.join("general.json"), b"{not json").expect("write");
        let store = SettingsStore::new(&dir);
        assert!(matches!(
            store.load_general(),
            Err(SettingsError::Json { .. })
        ));
        let _ = fs::remove_dir_all(&dir);
    }
}
