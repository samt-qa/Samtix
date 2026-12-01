//! Bulk Rename module (runner side): owns the Explorer context-menu entry.
//! The engine is `samtix-rename-core` and the window is `apps/rename-ui`.
//!
//! Ported behaviour comes from PowerToys `src/modules/powerrename/`
//! (`dll/` for the shell entry, `lib/` for the engine). Phase 0 provides the
//! lifecycle; the context-menu registration lands in Phase 4.

use samtix_core::module::{Module, ModuleContext, Os, Result};
use serde_json::{Value, json};

pub const ID: &str = "rename";

#[derive(Debug, Default)]
pub struct Rename {
    enabled: bool,
}

impl Rename {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Module for Rename {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        json!({
            "context_menu": true,
            "remember_last": true,
            "max_history": 20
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

    fn on_hotkey(&mut self, _action: &str) -> Result<()> {
        Ok(())
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }
}
