//! Settings shared by every utility window: language, theme and the owning
//! module's settings (merged with its defaults).

use std::path::{Path, PathBuf};

use samtix_core::settings::{SettingsStore, Theme};
use serde::Serialize;
use serde_json::Value;

pub type CmdResult<T> = Result<T, String>;

/// Where the settings live; read once at start.
#[derive(Debug, Clone)]
pub struct Config {
    pub dir: PathBuf,
}

impl Config {
    pub fn store(&self) -> SettingsStore {
        SettingsStore::new(&self.dir)
    }

    pub fn common(&self) -> Common {
        let g = self.store().load_general().unwrap_or_default();
        Common {
            language: g.language,
            theme: g.theme,
        }
    }

    /// `id.json` merged with `defaults`; defaults when unreadable.
    pub fn module(&self, id: &str, defaults: Value) -> Value {
        self.store()
            .load_module(id, &defaults, &[])
            .unwrap_or(defaults)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Common {
    pub language: String,
    pub theme: Theme,
}

/// `path` is `root` itself or inside it (compared without `..` tricks: both
/// come from the scan tree).
pub fn is_within(path: &Path, root: &Path) -> bool {
    path.starts_with(root)
}
