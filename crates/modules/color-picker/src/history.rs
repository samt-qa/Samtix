//! Picked colors, shared by the runner (adds) and the editor (pins, deletes).
//!
//! Ported from PowerToys `ColorPickerUI/ViewModels/MainViewModel.cs`
//! (`UpdateColorHistory`: newest first, a picked color already in the list
//! moves to the front, the list is cut at `ColorHistoryLimit`) and its
//! separate `colorHistory.json` file. Samtix adds pinning: pinned colors are
//! never cut.

use std::path::{Path, PathBuf};

use samtix_color_core::Rgb;
use samtix_core::settings::{SettingsError, write_json_atomic};
use serde::{Deserialize, Serialize};

pub const FILE_NAME: &str = "color_picker_history.json";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// `#RRGGBB`.
    pub color: String,
    #[serde(default)]
    pub pinned: bool,
}

impl Entry {
    pub fn rgb(&self) -> Option<Rgb> {
        Rgb::parse_hex(&self.color).ok()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    pub version: u32,
    /// Newest first.
    pub colors: Vec<Entry>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            version: VERSION,
            colors: Vec::new(),
        }
    }
}

pub fn path(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}

impl History {
    /// Read the history; a missing or unreadable file gives an empty one
    /// (the history is a convenience, never a reason to fail).
    pub fn load(dir: &Path) -> Self {
        let p = path(dir);
        match std::fs::read(&p) {
            Ok(bytes) => serde_json::from_slice::<History>(&bytes)
                .map(|mut h| {
                    h.colors.retain(|e| e.rgb().is_some());
                    for e in &mut h.colors {
                        if let Some(c) = e.rgb() {
                            e.color = c.to_hex();
                        }
                    }
                    h
                })
                .unwrap_or_else(|e| {
                    tracing::warn!("{}: ignoring unreadable history: {e}", p.display());
                    Self::default()
                }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                tracing::warn!("{}: cannot read history: {e}", p.display());
                Self::default()
            }
        }
    }

    pub fn save(&self, dir: &Path) -> Result<(), SettingsError> {
        let doc = serde_json::to_value(self).map_err(|source| SettingsError::Json {
            path: path(dir),
            source,
        })?;
        write_json_atomic(&path(dir), &doc)
    }

    fn position(&self, c: Rgb) -> Option<usize> {
        self.colors.iter().position(|e| e.rgb() == Some(c))
    }

    /// Add a picked color at the front (moving it if already present) and
    /// cut unpinned colors beyond `limit`.
    pub fn push(&mut self, c: Rgb, limit: usize) {
        let pinned = self
            .position(c)
            .map(|i| self.colors.remove(i).pinned)
            .unwrap_or(false);
        self.colors.insert(
            0,
            Entry {
                color: c.to_hex(),
                pinned,
            },
        );
        self.trim(limit);
    }

    /// Keep at most `limit` unpinned colors (the newest ones).
    pub fn trim(&mut self, limit: usize) {
        let mut unpinned = 0;
        self.colors.retain(|e| {
            if e.pinned {
                return true;
            }
            unpinned += 1;
            unpinned <= limit
        });
    }

    pub fn remove(&mut self, c: Rgb) -> bool {
        match self.position(c) {
            Some(i) => {
                self.colors.remove(i);
                true
            }
            None => false,
        }
    }

    pub fn set_pinned(&mut self, c: Rgb, pinned: bool) -> bool {
        match self.position(c) {
            Some(i) => {
                self.colors[i].pinned = pinned;
                true
            }
            None => false,
        }
    }

    /// Remove every unpinned color.
    pub fn clear_unpinned(&mut self) {
        self.colors.retain(|e| e.pinned);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(v: u32) -> Rgb {
        Rgb::from_u32(v)
    }

    fn hexes(h: &History) -> Vec<&str> {
        h.colors.iter().map(|e| e.color.as_str()).collect()
    }

    #[test]
    fn newest_first_moves_duplicates_and_trims() {
        let mut h = History::default();
        for v in [1, 2, 3] {
            h.push(rgb(v), 2);
        }
        assert_eq!(hexes(&h), ["#000003", "#000002"]);
        h.push(rgb(2), 2);
        assert_eq!(hexes(&h), ["#000002", "#000003"]);
    }

    #[test]
    fn pinned_colors_survive() {
        let mut h = History::default();
        h.push(rgb(1), 20);
        assert!(h.set_pinned(rgb(1), true));
        for v in 2..10 {
            h.push(rgb(v), 3);
        }
        assert_eq!(h.colors.len(), 4);
        assert!(h.colors.iter().any(|e| e.color == "#000001" && e.pinned));
        // Picking a pinned color again keeps it pinned.
        h.push(rgb(1), 3);
        assert!(h.colors[0].pinned);
        h.clear_unpinned();
        assert_eq!(hexes(&h), ["#000001"]);
        assert!(h.remove(rgb(1)));
        assert!(!h.remove(rgb(1)));
        assert!(!h.set_pinned(rgb(7), true));
    }

    #[test]
    fn file_roundtrip_and_bad_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(History::load(dir.path()), History::default());
        let mut h = History::default();
        h.push(rgb(0x8A1538), 20);
        h.save(dir.path()).expect("save");
        assert_eq!(History::load(dir.path()), h);

        std::fs::write(path(dir.path()), b"{ not json").expect("write");
        assert_eq!(History::load(dir.path()), History::default());

        std::fs::write(
            path(dir.path()),
            br##"{"version":1,"colors":[{"color":"#abcdef"},{"color":"nope","pinned":true}]}"##,
        )
        .expect("write");
        let h = History::load(dir.path());
        assert_eq!(hexes(&h), ["#ABCDEF"], "normalized, invalid dropped");
    }
}
