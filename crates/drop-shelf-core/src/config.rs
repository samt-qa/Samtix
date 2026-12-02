//! Drop Shelf settings (`drop_shelf.json`). Every feature has its own switch;
//! a missing or broken field falls back to its default on its own, so one bad
//! value never resets the rest.

use serde_json::{Value, json};

use crate::shake::Sensitivity;

/// Default shortcut that opens the shelf without shaking.
pub const DEFAULT_HOTKEY: &str = "Win+Shift+D";
/// Default age (days) after which stored shelf files are removed.
pub const DEFAULT_CLEAN_DAYS: u32 = 7;
/// Allowed range for `auto_clean_days`.
pub const CLEAN_DAYS_RANGE: (u32, u32) = (1, 365);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropShelfConfig {
    /// Open the shelf with [`Self::hotkey`].
    pub hotkey_enabled: bool,
    pub hotkey: String,
    /// Open the shelf by shaking the mouse while dragging.
    pub shake_enabled: bool,
    pub shake_sensitivity: Sensitivity,
    /// Only a shake during a real drag and drop counts (not while drawing
    /// or selecting with the button held).
    pub shake_require_drag: bool,
    /// "Drop Shelf" entry in the tray menu.
    pub tray_entry: bool,
    /// Folder for things that are not files yet (dropped text, images,
    /// links, attachments) and for copies. Empty = the default folder.
    pub folder: String,
    /// Copy dropped files into the shelf folder instead of keeping a
    /// reference to the original (off by default).
    pub copy_files: bool,
    /// Take items off the shelf once they were dragged out somewhere.
    pub remove_after_drag_out: bool,
    /// Close the shelf window when its last item leaves.
    pub close_when_empty: bool,
    /// Keep the items when the shelf closes or Samtix restarts.
    pub remember_items: bool,
    /// Delete stored shelf files older than [`Self::auto_clean_days`].
    pub auto_clean: bool,
    pub auto_clean_days: u32,
    /// Delete the shelf's own stored files when they leave the shelf
    /// (cleared, removed or dragged out), after a short grace period.
    pub clean_on_clear: bool,
}

impl Default for DropShelfConfig {
    fn default() -> Self {
        Self {
            hotkey_enabled: true,
            hotkey: DEFAULT_HOTKEY.to_owned(),
            shake_enabled: true,
            shake_sensitivity: Sensitivity::Medium,
            shake_require_drag: true,
            tray_entry: true,
            folder: String::new(),
            copy_files: false,
            remove_after_drag_out: true,
            close_when_empty: true,
            remember_items: true,
            auto_clean: true,
            auto_clean_days: DEFAULT_CLEAN_DAYS,
            clean_on_clear: true,
        }
    }
}

fn bool_or(s: &Value, key: &str, default: bool) -> bool {
    s.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn str_or(s: &Value, key: &str, default: &str) -> String {
    s.get(key)
        .and_then(Value::as_str)
        .unwrap_or(default)
        .to_owned()
}

impl DropShelfConfig {
    /// Default settings JSON (the shape the settings window edits).
    pub fn default_settings() -> Value {
        Self::default().to_settings()
    }

    pub fn to_settings(&self) -> Value {
        json!({
            "hotkey_enabled": self.hotkey_enabled,
            "hotkey": self.hotkey,
            "shake_enabled": self.shake_enabled,
            "shake_sensitivity": self.shake_sensitivity.as_str(),
            "shake_require_drag": self.shake_require_drag,
            "tray_entry": self.tray_entry,
            "folder": self.folder,
            "copy_files": self.copy_files,
            "remove_after_drag_out": self.remove_after_drag_out,
            "close_when_empty": self.close_when_empty,
            "remember_items": self.remember_items,
            "auto_clean": self.auto_clean,
            "auto_clean_days": self.auto_clean_days,
            "clean_on_clear": self.clean_on_clear,
        })
    }

    /// Lenient parse: each field falls back to its default on its own.
    pub fn from_settings(s: &Value) -> Self {
        let d = Self::default();
        let days = s
            .get("auto_clean_days")
            .and_then(Value::as_u64)
            .map_or(d.auto_clean_days, |n| {
                n.clamp(u64::from(CLEAN_DAYS_RANGE.0), u64::from(CLEAN_DAYS_RANGE.1)) as u32
            });
        Self {
            hotkey_enabled: bool_or(s, "hotkey_enabled", d.hotkey_enabled),
            hotkey: str_or(s, "hotkey", &d.hotkey),
            shake_enabled: bool_or(s, "shake_enabled", d.shake_enabled),
            shake_sensitivity: s
                .get("shake_sensitivity")
                .and_then(Value::as_str)
                .and_then(Sensitivity::parse)
                .unwrap_or(d.shake_sensitivity),
            shake_require_drag: bool_or(s, "shake_require_drag", d.shake_require_drag),
            tray_entry: bool_or(s, "tray_entry", d.tray_entry),
            folder: str_or(s, "folder", &d.folder).trim().to_owned(),
            copy_files: bool_or(s, "copy_files", d.copy_files),
            remove_after_drag_out: bool_or(s, "remove_after_drag_out", d.remove_after_drag_out),
            close_when_empty: bool_or(s, "close_when_empty", d.close_when_empty),
            remember_items: bool_or(s, "remember_items", d.remember_items),
            auto_clean: bool_or(s, "auto_clean", d.auto_clean),
            auto_clean_days: days,
            clean_on_clear: bool_or(s, "clean_on_clear", d.clean_on_clear),
        }
    }

    /// Maximum age of stored files in seconds, when auto-clean is on.
    pub fn max_age_secs(&self) -> Option<u64> {
        self.auto_clean
            .then(|| u64::from(self.auto_clean_days) * 86_400)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let d = DropShelfConfig::default();
        assert_eq!(
            DropShelfConfig::from_settings(&DropShelfConfig::default_settings()),
            d
        );
        assert_eq!(DropShelfConfig::from_settings(&json!({})), d);
        assert_eq!(DropShelfConfig::from_settings(&json!(null)), d);
        assert_eq!(d.hotkey, "Win+Shift+D");
        assert!(!d.copy_files, "references by default");
    }

    #[test]
    fn each_field_falls_back_on_its_own() {
        let c = DropShelfConfig::from_settings(&json!({
            "hotkey_enabled": "yes",
            "shake_enabled": false,
            "shake_sensitivity": "wild",
            "folder": "  D:\\Shelf  ",
            "auto_clean_days": -3,
            "copy_files": true,
        }));
        assert!(c.hotkey_enabled);
        assert!(!c.shake_enabled);
        assert_eq!(c.shake_sensitivity, Sensitivity::Medium);
        assert_eq!(c.folder, "D:\\Shelf");
        assert_eq!(c.auto_clean_days, DEFAULT_CLEAN_DAYS);
        assert!(c.copy_files);
    }

    #[test]
    fn clean_days_are_clamped() {
        let c = DropShelfConfig::from_settings(&json!({"auto_clean_days": 0}));
        assert_eq!(c.auto_clean_days, 1);
        let c = DropShelfConfig::from_settings(&json!({"auto_clean_days": 9999}));
        assert_eq!(c.auto_clean_days, 365);
        assert_eq!(c.max_age_secs(), Some(365 * 86_400));
        let c = DropShelfConfig::from_settings(&json!({"auto_clean": false}));
        assert_eq!(c.max_age_secs(), None);
    }

    #[test]
    fn sensitivity_values() {
        for (s, v) in [
            ("low", Sensitivity::Low),
            ("medium", Sensitivity::Medium),
            ("high", Sensitivity::High),
        ] {
            let c = DropShelfConfig::from_settings(&json!({ "shake_sensitivity": s }));
            assert_eq!(c.shake_sensitivity, v);
            assert_eq!(c.to_settings()["shake_sensitivity"], s);
        }
    }
}
