//! Always on Top module.
//!
//! Ported behaviour comes from PowerToys `src/modules/alwaysontop/AlwaysOnTop/`
//! (`AlwaysOnTop.cpp`, `Settings.cpp`, `WindowBorder.cpp`). Phase 0 provides the
//! lifecycle and the hotkey; pinning lands in Phase 2.

use samtix_core::module::{HotkeyBinding, Module, ModuleContext, Os, Result};
use serde_json::{Value, json};

pub const ID: &str = "always_on_top";
pub const ACTION_TOGGLE: &str = "toggle";
const DEFAULT_HOTKEY: &str = "Win+Ctrl+T";

#[derive(Debug, Default)]
pub struct AlwaysOnTop {
    enabled: bool,
}

impl AlwaysOnTop {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Module for AlwaysOnTop {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        json!({
            "hotkey": DEFAULT_HOTKEY,
            "frame_enabled": true,
            "frame_color_mode": "theme",
            "frame_color": "#8A1538",
            "frame_thickness": 4,
            "frame_opacity": 100,
            "rounded_corners": true,
            "sound": false,
            "excluded_apps": [],
            "disable_in_game_mode": true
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
            "hotkey received (pinning arrives in Phase 2)"
        );
        Ok(())
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        settings
            .get("hotkey")
            .and_then(Value::as_str)
            .and_then(|s| s.parse().ok())
            .or_else(|| DEFAULT_HOTKEY.parse().ok())
            .map(|hotkey| HotkeyBinding {
                action: ACTION_TOGGLE,
                hotkey,
            })
            .into_iter()
            .collect()
    }
}
