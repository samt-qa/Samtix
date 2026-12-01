//! Color Picker module.
//!
//! Ported behaviour comes from PowerToys `src/modules/colorPicker/`
//! (ColorPickerUI: `Keyboard/KeyboardMonitor.cs`, `Settings/UserSettings.cs`,
//! `Helpers/ColorRepresentationHelper.cs`). Phase 0 provides the lifecycle and
//! the hotkey; picking itself lands in Phase 3.

use samtix_core::hotkey::Hotkey;
use samtix_core::module::{HotkeyBinding, Module, ModuleContext, Os, Result};
use serde_json::{Value, json};

pub const ID: &str = "color_picker";
pub const ACTION_ACTIVATE: &str = "activate";
const DEFAULT_HOTKEY: &str = "Win+Shift+C";

#[derive(Debug, Default)]
pub struct ColorPicker {
    enabled: bool,
}

impl ColorPicker {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Module for ColorPicker {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        json!({
            "hotkey": DEFAULT_HOTKEY,
            "click_action": "copy",
            "default_format": "HEX",
            "formats": [
                {"name": "HEX", "enabled": true},
                {"name": "RGB", "enabled": true},
                {"name": "HSL", "enabled": true}
            ],
            "custom_formats": [],
            "history_length": 20,
            "show_color_name": true
        })
    }

    fn enable(&mut self, _ctx: &ModuleContext, _settings: &Value) -> Result<()> {
        self.enabled = true;
        Ok(())
    }

    fn disable(&mut self) -> Result<()> {
        self.enabled = false;
        Ok(())
    }

    fn on_settings_changed(&mut self, _settings: &Value) -> Result<()> {
        Ok(())
    }

    fn on_hotkey(&mut self, action: &str) -> Result<()> {
        tracing::info!(
            module = ID,
            action,
            "hotkey received (picker UI arrives in Phase 3)"
        );
        Ok(())
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        hotkey_from(settings, DEFAULT_HOTKEY)
            .map(|hotkey| HotkeyBinding {
                action: ACTION_ACTIVATE,
                hotkey,
            })
            .into_iter()
            .collect()
    }
}

/// Read `settings.hotkey`, falling back to `default` when missing or invalid.
pub(crate) fn hotkey_from(settings: &Value, default: &str) -> Option<Hotkey> {
    settings
        .get("hotkey")
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .or_else(|| default.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hotkey() {
        let m = ColorPicker::new();
        let hk = m.hotkeys(&m.default_settings());
        assert_eq!(hk.len(), 1);
        assert_eq!(hk[0].hotkey.to_string(), "Win+Shift+C");
    }

    #[test]
    fn invalid_hotkey_falls_back() {
        let m = ColorPicker::new();
        let hk = m.hotkeys(&json!({"hotkey": "nonsense"}));
        assert_eq!(hk[0].hotkey.to_string(), "Win+Shift+C");
    }
}
