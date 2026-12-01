//! Color Picker settings as the module and the editor use them.
//!
//! Ported from PowerToys `ColorPickerUI/Settings/UserSettings.cs` and
//! `Settings.UI.Library/ColorPickerProperties.cs`: an ordered list of visible
//! formats, custom formats with a template, the copied format, history limit.
//!
//! JSON keys (same as the settings page, `apps/settings/src/pages/ToolPages.tsx`):
//! `hotkey`, `click_action` (`"copy"` | `"editor"`), `default_format`,
//! `formats` (`[{name, enabled}]`, order = display order, may name custom
//! formats), `custom_formats` (`[{name, template}]`), `history_length`,
//! `show_color_name`, `show_contrast_checker` (the editor's WCAG contrast
//! checker; read by the settings app only).

use samtix_color_core::Rgb;
use samtix_color_core::format::{self, BUILTIN, DEFAULT_ENABLED};
use serde_json::{Value, json};

pub const DEFAULT_HISTORY: usize = 20;
pub const MAX_HISTORY: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickAction {
    Copy,
    Editor,
}

/// One entry of the effective format list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatSpec {
    pub name: String,
    pub template: String,
    pub enabled: bool,
    pub custom: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub click_action: ClickAction,
    pub default_format: String,
    /// Every known format (built-in and custom) in display order.
    pub formats: Vec<FormatSpec>,
    pub history_length: usize,
    pub show_color_name: bool,
}

/// The `formats` default: every built-in, the PowerToys three enabled.
pub fn default_formats_json() -> Value {
    Value::Array(
        BUILTIN
            .iter()
            .map(|f| json!({"name": f.name, "enabled": DEFAULT_ENABLED.contains(&f.name)}))
            .collect(),
    )
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

impl Config {
    /// Read settings leniently: unknown or broken entries are skipped, and
    /// built-in formats missing from an older file are appended (disabled).
    pub fn from_settings(v: &Value) -> Self {
        let custom: Vec<(String, String)> = v
            .get("custom_formats")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|c| {
                let name = str_of(c, "name")?.trim();
                let template = str_of(c, "template")?;
                (!name.is_empty() && format::builtin_template(name).is_none())
                    .then(|| (name.to_owned(), template.to_owned()))
            })
            .collect();
        let template_of = |name: &str| {
            format::builtin_template(name)
                .map(|t| (t.to_owned(), false))
                .or_else(|| {
                    custom
                        .iter()
                        .find(|(n, _)| n == name)
                        .map(|(_, t)| (t.clone(), true))
                })
        };

        let mut formats: Vec<FormatSpec> = Vec::new();
        for entry in v
            .get("formats")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let Some(name) = str_of(entry, "name") else {
                continue;
            };
            if formats.iter().any(|f| f.name == name) {
                continue;
            }
            if let Some((template, is_custom)) = template_of(name) {
                formats.push(FormatSpec {
                    name: name.to_owned(),
                    template,
                    enabled: entry
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                    custom: is_custom,
                });
            }
        }
        for b in BUILTIN {
            if !formats.iter().any(|f| f.name == b.name) {
                formats.push(FormatSpec {
                    name: b.name.to_owned(),
                    template: b.template.to_owned(),
                    enabled: false,
                    custom: false,
                });
            }
        }
        // A custom format that is not in the ordered list yet is shown at
        // the end, enabled (it was just created).
        for (name, template) in &custom {
            if !formats.iter().any(|f| &f.name == name) {
                formats.push(FormatSpec {
                    name: name.clone(),
                    template: template.clone(),
                    enabled: true,
                    custom: true,
                });
            }
        }

        let history_length =
            v.get("history_length")
                .and_then(Value::as_u64)
                .map_or(DEFAULT_HISTORY, |n| {
                    usize::try_from(n)
                        .unwrap_or(MAX_HISTORY)
                        .clamp(1, MAX_HISTORY)
                });
        Self {
            click_action: match str_of(v, "click_action") {
                Some("editor") => ClickAction::Editor,
                _ => ClickAction::Copy,
            },
            default_format: str_of(v, "default_format").unwrap_or("HEX").to_owned(),
            formats,
            history_length,
            show_color_name: v
                .get("show_color_name")
                .and_then(Value::as_bool)
                .unwrap_or(true),
        }
    }

    /// Enabled formats in display order.
    pub fn enabled(&self) -> impl Iterator<Item = &FormatSpec> {
        self.formats.iter().filter(|f| f.enabled)
    }

    /// The format copied on click and shown in the badge: the configured one
    /// if it exists, else the first enabled one, else HEX.
    pub fn copy_format(&self) -> FormatSpec {
        self.formats
            .iter()
            .find(|f| f.name == self.default_format)
            .or_else(|| self.enabled().next())
            .cloned()
            .unwrap_or_else(|| FormatSpec {
                name: "HEX".into(),
                template: format::builtin_template("HEX")
                    .unwrap_or("#%ReX%GrX%BlX")
                    .into(),
                enabled: true,
                custom: false,
            })
    }
}

/// Render `spec` for `c`; `name` fills `%Na`.
pub fn render(spec: &FormatSpec, c: Rgb, name: &str) -> String {
    format::format_color(c, &spec.template, Some(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_list_every_builtin() {
        let c = Config::from_settings(&json!({"formats": default_formats_json()}));
        assert_eq!(c.formats.len(), BUILTIN.len());
        let enabled: Vec<_> = c.enabled().map(|f| f.name.as_str()).collect();
        assert_eq!(enabled, ["HEX", "RGB", "HSL"]);
        assert_eq!(c.copy_format().name, "HEX");
        assert_eq!(c.history_length, DEFAULT_HISTORY);
        assert_eq!(c.click_action, ClickAction::Copy);
    }

    #[test]
    fn phase0_file_still_works() {
        // Settings saved before Phase 3 only listed three formats.
        let c = Config::from_settings(&json!({
            "formats": [{"name": "RGB", "enabled": true}, {"name": "HEX", "enabled": false}],
            "default_format": "HEX",
            "history_length": 500,
            "click_action": "editor"
        }));
        assert_eq!(c.formats[0].name, "RGB", "stored order kept");
        assert_eq!(c.formats.len(), BUILTIN.len(), "missing built-ins appended");
        assert!(!c.formats.iter().any(|f| f.name == "HSV" && f.enabled));
        assert_eq!(c.history_length, MAX_HISTORY);
        assert_eq!(c.click_action, ClickAction::Editor);
        // The copy format is used even when hidden from the editor list.
        assert_eq!(c.copy_format().name, "HEX");
    }

    #[test]
    fn custom_formats() {
        let c = Config::from_settings(&json!({
            "formats": [{"name": "Mine", "enabled": true}, {"name": "HEX", "enabled": true}],
            "custom_formats": [
                {"name": "Mine", "template": "%Na (%Re,%Gr,%Bl)"},
                {"name": "Later", "template": "%Dr"},
                {"name": "HEX", "template": "shadowing a built-in is ignored"},
                {"name": "  ", "template": "x"}
            ],
            "default_format": "Mine"
        }));
        let names: Vec<_> = c.enabled().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Mine", "HEX", "Later"]);
        let spec = c.copy_format();
        assert!(spec.custom);
        assert_eq!(render(&spec, Rgb::new(1, 2, 3), "Black"), "Black (1,2,3)");
        // Unknown default falls back to the first enabled format.
        let c =
            Config::from_settings(&json!({"default_format": "Nope", "formats": [{"name": "RGB"}]}));
        assert_eq!(c.copy_format().name, "RGB");
    }
}
