//! Drop Shelf ("درج الإفلات"): shake the mouse while dragging files and a
//! small shelf appears next to the cursor. Drop the files on it, go to
//! another folder or app, and drag them back out (Yoink / Dropover style).
//!
//! Design:
//!
//! - **References, not copies.** Files dropped from disk stay where they
//!   are; the shelf only remembers their paths. Dragging them out offers
//!   "copy" (or "link"), never "move", so the user's originals are never
//!   moved or deleted by the shelf. Only things that are not files yet (text,
//!   links, images and attachments from a browser or a mail client) are
//!   written into the shelf folder. "Copy dropped files into the shelf
//!   folder" is an opt-in switch for parking files from a drive that is about
//!   to go away.
//! - **Cleanup touches only the shelf's own entries** (`samtix-shelf-*`
//!   folders it created), never other files in the chosen folder, and never
//!   referenced originals.
//! - **Idle cost:** the shelf window and its OLE thread exist only while it
//!   is on screen; shake-to-open is a low-level mouse hook on one small
//!   thread that only does work while the left button is held.
//!
//! Every part has its own switch: shake to open, the shortcut, the tray
//! entry, copying files, removing items after dragging them out, closing
//! when empty, remembering items, and both cleanup rules.

mod controller;

use std::sync::Arc;

use samtix_core::hotkey::Hotkey;
use samtix_core::module::{HotkeyBinding, Module, ModuleContext, Os, Result, TrayAction};
use samtix_drop_shelf_core::{DEFAULT_HOTKEY, DropShelfConfig};
use serde_json::Value;

pub use controller::{Controller, store_dir};

pub const ID: &str = "drop_shelf";
pub const ACTION_OPEN: &str = "open";

/// Hotkeys for these settings.
pub fn bindings(config: &DropShelfConfig) -> Vec<HotkeyBinding> {
    if !config.hotkey_enabled {
        return Vec::new();
    }
    config
        .hotkey
        .parse::<Hotkey>()
        .ok()
        .or_else(|| DEFAULT_HOTKEY.parse().ok())
        .map(|hk| HotkeyBinding::new(ACTION_OPEN, hk))
        .into_iter()
        .collect()
}

#[derive(Default)]
pub struct DropShelf {
    ctrl: Option<Arc<Controller>>,
}

impl std::fmt::Debug for DropShelf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DropShelf")
            .field("enabled", &self.ctrl.is_some())
            .finish()
    }
}

impl DropShelf {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Module for DropShelf {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        DropShelfConfig::default_settings()
    }

    fn enable(&mut self, ctx: &ModuleContext, settings: &Value) -> Result<()> {
        let config = DropShelfConfig::from_settings(settings);
        let ctrl = Controller::new(config, ctx.language.clone(), &ctx.config_dir);
        ctrl.start();
        self.ctrl = Some(ctrl);
        Ok(())
    }

    fn disable(&mut self) -> Result<()> {
        if let Some(c) = self.ctrl.take() {
            c.stop();
        }
        Ok(())
    }

    fn on_settings_changed(&mut self, settings: &Value) -> Result<()> {
        if let Some(c) = &self.ctrl {
            c.reconfigure(DropShelfConfig::from_settings(settings));
        }
        Ok(())
    }

    fn on_hotkey(&mut self, action: &str) -> Result<()> {
        if action == ACTION_OPEN
            && let Some(c) = &self.ctrl
        {
            c.open(None);
        }
        Ok(())
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        bindings(&DropShelfConfig::from_settings(settings))
    }

    fn tray_actions(&self, settings: &Value) -> Vec<TrayAction> {
        if DropShelfConfig::from_settings(settings).tray_entry {
            vec![TrayAction {
                action: ACTION_OPEN,
                label: "ds-tray-open",
            }]
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod tests;
