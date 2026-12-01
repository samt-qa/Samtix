//! Module trait and lifecycle.
//!
//! Behaviour derived from PowerToys `src/modules/interface/powertoy_module_interface.h`
//! and `src/runner/powertoy_module.cpp`: a module is constructed cheaply, does
//! nothing until `enable`, owns no hotkey or hook while disabled, and receives
//! hotkey activations from the runner.

use std::borrow::Cow;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::hotkey::Hotkey;

pub type Result<T> = std::result::Result<T, ModuleError>;

#[derive(Debug, thiserror::Error)]
pub enum ModuleError {
    #[error("not supported on this operating system yet")]
    Unsupported,
    #[error("invalid settings: {0}")]
    InvalidSettings(String),
    #[error("{0}")]
    Other(String),
}

impl From<serde_json::Error> for ModuleError {
    fn from(e: serde_json::Error) -> Self {
        Self::InvalidSettings(e.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Windows,
    Linux,
    Macos,
}

impl Os {
    pub const ALL: &'static [Os] = &[Os::Windows, Os::Linux, Os::Macos];

    /// The OS this binary was compiled for.
    pub const fn current() -> Os {
        if cfg!(target_os = "windows") {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Macos
        } else {
            Os::Linux
        }
    }
}

/// Context handed to a module when it is enabled.
#[derive(Debug, Clone)]
pub struct ModuleContext {
    /// Settings directory (`%APPDATA%\Samt\Samtix` on Windows).
    pub config_dir: PathBuf,
    /// Active UI language (`"ar"` or `"en"`).
    pub language: String,
}

/// A hotkey a module wants while it is enabled. The runner registers it and
/// calls [`Module::on_hotkey`] with `action` when it fires.
///
/// `action` is usually a constant (`"activate"`), but can be built at run
/// time, for example one action per user-defined snippet (`"snippet:a1"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HotkeyBinding {
    pub action: Cow<'static, str>,
    pub hotkey: Hotkey,
}

impl HotkeyBinding {
    pub fn new(action: impl Into<Cow<'static, str>>, hotkey: Hotkey) -> Self {
        Self {
            action: action.into(),
            hotkey,
        }
    }
}

/// An entry a module adds to the tray menu while it is enabled. Choosing it
/// calls [`Module::on_hotkey`] with `action`, exactly like the shortcut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayAction {
    pub action: &'static str,
    /// Fluent id of the menu text (`runner.ftl`).
    pub label: &'static str,
}

pub trait Module: Send {
    /// Stable id, also the settings file name: `"color_picker"`.
    fn id(&self) -> &'static str;

    /// Default settings JSON (without the `version` envelope).
    fn default_settings(&self) -> serde_json::Value;

    fn enable(&mut self, ctx: &ModuleContext, settings: &serde_json::Value) -> Result<()>;

    fn disable(&mut self) -> Result<()>;

    fn on_settings_changed(&mut self, settings: &serde_json::Value) -> Result<()>;

    fn on_hotkey(&mut self, action: &str) -> Result<()>;

    /// Operating systems this module works on; others show it as unsupported.
    fn supported_on(&self) -> &'static [Os];

    /// Hotkeys wanted for the given settings. Only queried while enabled, so a
    /// disabled module never holds a hotkey.
    fn hotkeys(&self, _settings: &serde_json::Value) -> Vec<HotkeyBinding> {
        Vec::new()
    }

    /// Tray menu entries wanted for the given settings. Only queried while
    /// enabled, so a disabled module adds nothing to the menu.
    fn tray_actions(&self, _settings: &serde_json::Value) -> Vec<TrayAction> {
        Vec::new()
    }

    fn is_supported(&self) -> bool {
        self.supported_on().contains(&Os::current())
    }
}
