//! Settings of the Clipboard tool (`clipboard.json`).
//!
//! Parsing never fails: unknown or out-of-range values fall back to the
//! defaults or are clamped, so a hand-edited file cannot break the tool.
//! The keys here are the single source of truth for the settings page
//! (`apps/settings/src/pages/ClipboardPage.tsx`) and the mock in `api.ts`.

use serde_json::{Value, json};

/// Opens the history popup. Win+V is Windows' own history and Win+Shift+V is
/// PowerToys Advanced Paste, so Samtix uses Win+Alt+V.
pub const DEFAULT_HOTKEY: &str = "Win+Alt+V";
/// Starts / ends paste-stack collection.
pub const DEFAULT_STACK_HOTKEY: &str = "Win+Alt+C";

pub const MAX_ITEMS_RANGE: (u64, u64) = (1, 500);
pub const KEEP_DAYS_RANGE: (u64, u64) = (0, 365);
pub const MAX_IMAGE_MB_RANGE: (u64, u64) = (1, 32);

/// Upper bound for everything the history keeps in memory (text, rich text,
/// compressed images, file lists). Unpinned items are evicted oldest first.
pub const MAX_TOTAL_BYTES: usize = 64 * 1024 * 1024;
/// Larger texts are not stored (they are usually generated data, not
/// something to paste again later).
pub const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;
/// Images with more pixels are skipped before they are even read.
pub const MAX_IMAGE_PIXELS: u64 = 40_000_000;
/// File lists longer than this are skipped.
pub const MAX_FILES: usize = 1000;

/// Password managers that are known to put secrets on the clipboard. Most of
/// them also set the Windows privacy formats, which are always honoured; the
/// list is a second line of defence and can be edited.
pub const DEFAULT_EXCLUDED: &[&str] = &[
    "KeePass.exe",
    "KeePassXC.exe",
    "1Password.exe",
    "Bitwarden.exe",
    "Dashlane.exe",
    "NordPass.exe",
    "LastPass.exe",
    "Enpass.exe",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackOrder {
    /// First copied, first pasted.
    Fifo,
    /// Last copied, first pasted.
    Lifo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub hotkey: String,
    pub history_enabled: bool,
    pub max_items: usize,
    /// 0 keeps items until they are evicted by `max_items`.
    pub keep_days: u32,
    /// Keep the history across restarts (encrypted with DPAPI).
    pub persist: bool,
    pub store_rich_text: bool,
    pub store_images: bool,
    pub store_files: bool,
    pub max_image_mb: u32,
    pub excluded_apps: Vec<String>,

    pub stack_enabled: bool,
    pub stack_hotkey: String,
    pub stack_order: StackOrder,

    pub sync_enabled: bool,
    pub sync_images: bool,
    pub sync_files: bool,
    /// Shown to the other PCs; empty means the computer name.
    pub device_name: String,
}

impl Default for Config {
    fn default() -> Self {
        Self::from_settings(&Value::Null)
    }
}

/// The full default settings JSON (without the `version` envelope).
pub fn default_settings() -> Value {
    json!({
        "hotkey": DEFAULT_HOTKEY,
        "history_enabled": true,
        "max_items": 50,
        "keep_days": 30,
        "persist": false,
        "store_rich_text": true,
        "store_images": true,
        "store_files": true,
        "max_image_mb": 8,
        "excluded_apps": DEFAULT_EXCLUDED,
        "stack_enabled": true,
        "stack_hotkey": DEFAULT_STACK_HOTKEY,
        "stack_order": "fifo",
        "sync_enabled": false,
        "sync_images": false,
        "sync_files": false,
        "device_name": ""
    })
}

impl Config {
    pub fn from_settings(s: &Value) -> Self {
        let bool_or = |k: &str, d: bool| s.get(k).and_then(Value::as_bool).unwrap_or(d);
        let num = |k: &str, d: u64, (lo, hi): (u64, u64)| {
            s.get(k)
                .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)))
                .map_or(d, |v| v.clamp(lo, hi))
        };
        let string_or = |k: &str, d: &str| {
            s.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or(d)
                .to_owned()
        };
        let excluded_apps = match s.get("excluded_apps") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            Some(Value::String(t)) => t.lines().map(str::to_owned).collect(),
            // Anything else (null, a number, an object...) is a broken value,
            // not a wish to drop the password-manager exclusions.
            Some(_) | None => DEFAULT_EXCLUDED
                .iter()
                .map(|s| (*s).to_owned())
                .collect::<Vec<String>>(),
        }
        .into_iter()
        .map(|a: String| a.trim().to_owned())
        .filter(|a| !a.is_empty())
        .collect();
        let device_name: String = s
            .get("device_name")
            .and_then(Value::as_str)
            .map(|n| n.trim().chars().take(64).collect())
            .unwrap_or_default();
        Self {
            hotkey: string_or("hotkey", DEFAULT_HOTKEY),
            history_enabled: bool_or("history_enabled", true),
            max_items: num("max_items", 50, MAX_ITEMS_RANGE) as usize,
            keep_days: num("keep_days", 30, KEEP_DAYS_RANGE) as u32,
            persist: bool_or("persist", false),
            store_rich_text: bool_or("store_rich_text", true),
            store_images: bool_or("store_images", true),
            store_files: bool_or("store_files", true),
            max_image_mb: num("max_image_mb", 8, MAX_IMAGE_MB_RANGE) as u32,
            excluded_apps,
            stack_enabled: bool_or("stack_enabled", true),
            stack_hotkey: string_or("stack_hotkey", DEFAULT_STACK_HOTKEY),
            stack_order: match s.get("stack_order").and_then(Value::as_str) {
                Some("lifo") => StackOrder::Lifo,
                _ => StackOrder::Fifo,
            },
            sync_enabled: bool_or("sync_enabled", false),
            sync_images: bool_or("sync_images", false),
            sync_files: bool_or("sync_files", false),
            device_name,
        }
    }

    pub fn max_image_bytes(&self) -> usize {
        self.max_image_mb as usize * 1024 * 1024
    }

    /// Whether the clipboard listener is needed for these settings while the
    /// paste stack is idle (history, or sending copies to paired PCs).
    pub fn needs_listener(&self) -> bool {
        self.history_enabled || self.sync_enabled
    }

    /// Whether the executable at `process_path` is excluded. An entry matches
    /// the file name, with or without `.exe`, ignoring case; entries with a
    /// path separator match anywhere in the full path.
    pub fn is_excluded(&self, process_path: &str) -> bool {
        is_excluded(&self.excluded_apps, process_path)
    }
}

pub fn is_excluded(list: &[String], process_path: &str) -> bool {
    if process_path.is_empty() {
        return false;
    }
    let path = process_path.to_lowercase();
    let file = path.rsplit(['\\', '/']).next().unwrap_or(&path);
    let stem = file.strip_suffix(".exe").unwrap_or(file);
    list.iter().any(|entry| {
        let entry = entry.to_lowercase();
        if entry.contains(['\\', '/']) {
            path.contains(&entry)
        } else {
            file == entry || stem == entry.strip_suffix(".exe").unwrap_or(&entry)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let c = Config::from_settings(&default_settings());
        assert_eq!(c, Config::default());
        assert_eq!(c.hotkey, "Win+Alt+V");
        assert_eq!(c.stack_hotkey, "Win+Alt+C");
        assert!(c.history_enabled && c.stack_enabled && !c.persist);
        assert!(!c.sync_enabled && !c.sync_images && !c.sync_files);
        assert_eq!((c.max_items, c.keep_days, c.max_image_mb), (50, 30, 8));
        assert_eq!(c.stack_order, StackOrder::Fifo);
        assert!(c.is_excluded(r"C:\Program Files\KeePassXC\KeePassXC.exe"));
        assert!(c.needs_listener());
    }

    #[test]
    fn values_are_clamped_and_fall_back() {
        let c = Config::from_settings(&json!({
            "max_items": 100000,
            "keep_days": -3,
            "max_image_mb": 0,
            "hotkey": "  ",
            "stack_order": "lifo",
            "excluded_apps": ["  a.exe ", "", "b"],
            "device_name": "  Office PC  ",
            "history_enabled": "yes"
        }));
        assert_eq!(c.max_items, 500);
        assert_eq!(c.keep_days, 0, "negative becomes the minimum");
        assert_eq!(c.max_image_mb, 1);
        assert_eq!(c.hotkey, DEFAULT_HOTKEY);
        assert_eq!(c.stack_order, StackOrder::Lifo);
        assert_eq!(c.excluded_apps, ["a.exe", "b"]);
        assert_eq!(c.device_name, "Office PC");
        assert!(c.history_enabled, "non-bool falls back to the default");

        let c = Config::from_settings(&json!({"excluded_apps": "x.exe\ny\n", "max_items": 7.9}));
        assert_eq!(c.excluded_apps, ["x.exe", "y"]);
        assert_eq!(c.max_items, 7);
        let c = Config::from_settings(&json!({"excluded_apps": []}));
        assert!(
            c.excluded_apps.is_empty(),
            "an empty list is the user's choice"
        );
        let c = Config::from_settings(&json!({"history_enabled": false, "sync_enabled": false}));
        assert!(!c.needs_listener());
    }

    /// A value of the wrong type must not silently turn the password-manager
    /// exclusions off.
    #[test]
    fn invalid_excluded_apps_fall_back_to_defaults() {
        for bad in [json!(5), json!(null), json!({"a": 1}), json!(true)] {
            let c = Config::from_settings(&json!({ "excluded_apps": bad }));
            assert_eq!(c.excluded_apps, DEFAULT_EXCLUDED, "value {bad}");
            assert!(c.is_excluded(r"C:\Program Files\KeePass\KeePass.exe"));
        }
    }

    #[test]
    fn exclusions_match_executables() {
        let list = vec!["Game.exe".to_owned(), "obs64".into(), "\\vault\\".into()];
        assert!(is_excluded(&list, "C:\\Games\\GAME.EXE"));
        assert!(is_excluded(&list, "C:\\obs\\obs64.exe"));
        assert!(is_excluded(&list, "D:\\Vault\\tool.exe"));
        assert!(!is_excluded(&list, "C:\\Games\\endgame.exe"));
        assert!(!is_excluded(&list, ""));
    }
}
