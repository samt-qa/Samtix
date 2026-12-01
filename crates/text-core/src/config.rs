//! Settings of the Text Tools and Snippets modules. Parsing never fails:
//! missing or wrong values fall back to the defaults, so a hand-edited JSON
//! file cannot break a module.

use serde_json::{Map, Value, json};

use crate::arabic::LetterOptions;
use crate::snippets::{self, InsertMethod, Snippet};
use crate::transform::Transform;

/// Text Tools: fix the keyboard layout of the selection.
pub const DEFAULT_LAYOUT_HOTKEY: &str = "Win+Shift+K";
/// Text Tools: the menu of text actions.
pub const DEFAULT_MENU_HOTKEY: &str = "Win+Shift+E";
/// Snippets: the snippet picker.
pub const DEFAULT_PICKER_HOTKEY: &str = "Win+Shift+Q";

fn bool_or(s: &Value, key: &str, default: bool) -> bool {
    s.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn str_or(s: &Value, key: &str, default: &str) -> String {
    s.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or(default)
        .to_owned()
}

/// Settings key of a transform's switch.
pub fn action_key(t: Transform) -> String {
    format!("action_{}", t.id())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextToolsConfig {
    pub layout_fix: bool,
    pub layout_hotkey: String,
    /// Switch the window's keyboard layout to the target after fixing.
    pub switch_layout: bool,
    /// With nothing selected, select back to the start of the line.
    pub select_line: bool,
    pub menu: bool,
    pub menu_hotkey: String,
    /// Enabled actions, in menu order.
    pub actions: Vec<Transform>,
    pub letters: LetterOptions,
}

impl Default for TextToolsConfig {
    fn default() -> Self {
        Self::from_settings(&Value::Null)
    }
}

impl TextToolsConfig {
    pub fn default_settings() -> Value {
        let mut m = Map::new();
        m.insert("layout_fix".into(), json!(true));
        m.insert("hotkey".into(), json!(DEFAULT_LAYOUT_HOTKEY));
        m.insert("layout_switch".into(), json!(true));
        m.insert("layout_select_line".into(), json!(true));
        m.insert("menu".into(), json!(true));
        m.insert("menu_hotkey".into(), json!(DEFAULT_MENU_HOTKEY));
        for t in Transform::ALL {
            m.insert(action_key(t), json!(t.default_on()));
        }
        m.insert("normalize_hamza".into(), json!(true));
        m.insert("normalize_taa_marbuta".into(), json!(true));
        m.insert("normalize_alef_maqsura".into(), json!(true));
        Value::Object(m)
    }

    pub fn from_settings(s: &Value) -> Self {
        Self {
            layout_fix: bool_or(s, "layout_fix", true),
            layout_hotkey: str_or(s, "hotkey", DEFAULT_LAYOUT_HOTKEY),
            switch_layout: bool_or(s, "layout_switch", true),
            select_line: bool_or(s, "layout_select_line", true),
            menu: bool_or(s, "menu", true),
            menu_hotkey: str_or(s, "menu_hotkey", DEFAULT_MENU_HOTKEY),
            actions: Transform::ALL
                .into_iter()
                .filter(|&t| bool_or(s, &action_key(t), t.default_on()))
                .collect(),
            letters: LetterOptions {
                hamza: bool_or(s, "normalize_hamza", true),
                taa_marbuta: bool_or(s, "normalize_taa_marbuta", true),
                alef_maqsura: bool_or(s, "normalize_alef_maqsura", true),
            },
        }
    }

    /// The menu is offered only when it is on and has something to show.
    pub fn menu_active(&self) -> bool {
        self.menu && !self.actions.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnippetsConfig {
    pub picker: bool,
    pub picker_hotkey: String,
    pub insert_method: InsertMethod,
    pub snippets: Vec<Snippet>,
}

impl Default for SnippetsConfig {
    fn default() -> Self {
        Self::from_settings(&Value::Null)
    }
}

impl SnippetsConfig {
    pub fn default_settings() -> Value {
        json!({
            "picker": true,
            "hotkey": DEFAULT_PICKER_HOTKEY,
            "insert_method": "auto",
            "snippets": []
        })
    }

    pub fn from_settings(s: &Value) -> Self {
        Self {
            picker: bool_or(s, "picker", true),
            picker_hotkey: str_or(s, "hotkey", DEFAULT_PICKER_HOTKEY),
            insert_method: InsertMethod::parse(s.get("insert_method").and_then(Value::as_str)),
            snippets: snippets::parse_list(s.get("snippets")),
        }
    }

    /// Snippets shown in the picker, in the saved order.
    pub fn usable(&self) -> impl Iterator<Item = &Snippet> {
        self.snippets.iter().filter(|s| s.is_usable())
    }

    pub fn find(&self, id: &str) -> Option<&Snippet> {
        self.usable().find(|s| s.id == id)
    }

    /// The picker is offered only when it is on and has something to show.
    pub fn picker_active(&self) -> bool {
        self.picker && self.usable().next().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_tools_defaults_round_trip() {
        let c = TextToolsConfig::from_settings(&TextToolsConfig::default_settings());
        assert_eq!(c, TextToolsConfig::default());
        assert!(c.layout_fix && c.switch_layout && c.select_line && c.menu);
        assert_eq!(c.layout_hotkey, DEFAULT_LAYOUT_HOTKEY);
        assert_eq!(c.menu_hotkey, DEFAULT_MENU_HOTKEY);
        let defaults: Vec<Transform> = Transform::ALL
            .into_iter()
            .filter(|t| t.default_on())
            .collect();
        assert_eq!(c.actions, defaults);
        assert!(!c.actions.contains(&Transform::JsonPretty));
        assert_eq!(c.letters, LetterOptions::ALL);
        assert!(c.menu_active());
    }

    #[test]
    fn text_tools_switches() {
        let mut s = TextToolsConfig::default_settings();
        s["layout_fix"] = json!(false);
        s["hotkey"] = json!(42);
        s["menu_hotkey"] = json!("  ");
        s["action_upper"] = json!(false);
        s["normalize_taa_marbuta"] = json!("no");
        s["normalize_hamza"] = json!(false);
        let c = TextToolsConfig::from_settings(&s);
        assert!(!c.layout_fix);
        assert_eq!(c.layout_hotkey, DEFAULT_LAYOUT_HOTKEY);
        assert_eq!(c.menu_hotkey, DEFAULT_MENU_HOTKEY);
        assert!(!c.actions.contains(&Transform::Upper));
        let on = Transform::ALL.iter().filter(|t| t.default_on()).count();
        assert_eq!(c.actions.len(), on - 1);
        s["action_json_pretty"] = json!(true);
        assert!(
            TextToolsConfig::from_settings(&s)
                .actions
                .contains(&Transform::JsonPretty)
        );
        assert!(!c.letters.hamza && c.letters.taa_marbuta);

        for t in Transform::ALL {
            s[action_key(t)] = json!(false);
        }
        assert!(!TextToolsConfig::from_settings(&s).menu_active());
    }

    #[test]
    fn snippets_defaults_and_activity() {
        let c = SnippetsConfig::from_settings(&SnippetsConfig::default_settings());
        assert_eq!(c, SnippetsConfig::default());
        assert!(c.picker);
        assert_eq!(c.picker_hotkey, DEFAULT_PICKER_HOTKEY);
        assert_eq!(c.insert_method, InsertMethod::Auto);
        assert!(!c.picker_active(), "nothing to pick yet");

        let c = SnippetsConfig::from_settings(&json!({
            "insert_method": "paste",
            "snippets": [
                {"id": "a", "name": "Off", "text": "x", "enabled": false},
                {"id": "b", "name": "On", "text": "y"}
            ]
        }));
        assert_eq!(c.insert_method, InsertMethod::Paste);
        assert!(c.picker_active());
        assert_eq!(c.usable().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["b"]);
        assert!(c.find("a").is_none());
        assert_eq!(c.find("b").map(|s| s.text.as_str()), Some("y"));
    }
}
