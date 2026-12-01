//! Color Picker editor: history, every enabled format of a color, shades,
//! manual adjustment and the WCAG contrast checker. The conversions all happen in Rust
//! (`samtix-color-core` through `samtix-module-color-picker`), the page only
//! displays them.
//!
//! Ported from PowerToys `ColorPickerUI/ViewModels/ColorEditorViewModel.cs`
//! and `Views/ColorEditorView.xaml` (history list, a copy button per format,
//! color variations, manual adjustment). Samtix adds pinning.

use std::path::Path;

use anyhow::{Context, Result, bail};
use samtix_color_core::convert::{Hsl, from_hsl};
use samtix_color_core::{Rgb, contrast, format};
use samtix_core::module::Module;
use samtix_core::settings::SettingsStore;
use samtix_module_color_picker::config::Config;
use samtix_module_color_picker::history::{Entry, History};
use samtix_module_color_picker::{ColorInfo, ColorPicker, ID, describe};
use serde::Serialize;
use tauri::State;

use crate::commands::Shared;

type CmdResult<T> = Result<T, String>;

fn err_chain(e: anyhow::Error) -> String {
    format!("{e:#}")
}

fn config(dir: &Path) -> Config {
    let defaults = ColorPicker::new().default_settings();
    let settings = SettingsStore::new(dir)
        .load_module(ID, &defaults, &[])
        .unwrap_or_else(|e| {
            tracing::warn!("{ID}.json unreadable, using defaults: {e}");
            defaults
        });
    Config::from_settings(&settings)
}

fn parse(color: &str) -> Result<Rgb> {
    Rgb::parse_hex(color).with_context(|| format!("invalid color `{color}`"))
}

/// Apply one history action and return the new list.
pub fn edit_history(dir: &Path, action: &str, color: Option<&str>) -> Result<Vec<Entry>> {
    let mut history = History::load(dir);
    let color = color.map(parse).transpose()?;
    match (action, color) {
        ("add", Some(c)) => history.push(c, config(dir).history_length),
        ("pin", Some(c)) => {
            history.set_pinned(c, true);
        }
        ("unpin", Some(c)) => {
            history.set_pinned(c, false);
        }
        ("delete", Some(c)) => {
            history.remove(c);
        }
        ("clear", _) => history.clear_unpinned(),
        _ => bail!("unknown history action `{action}`"),
    }
    history.save(dir)?;
    Ok(history.colors)
}

pub fn info(dir: &Path, color: &str, lang: &str) -> Result<ColorInfo> {
    Ok(describe(parse(color)?, &config(dir), lang))
}

#[tauri::command(async)]
pub fn color_history(s: State<'_, Shared>) -> Vec<Entry> {
    History::load(s.backend.config_dir()).colors
}

#[tauri::command(async)]
pub fn color_history_edit(
    s: State<'_, Shared>,
    action: String,
    color: Option<String>,
) -> CmdResult<Vec<Entry>> {
    edit_history(s.backend.config_dir(), &action, color.as_deref()).map_err(err_chain)
}

#[tauri::command(async)]
pub fn color_info(s: State<'_, Shared>, color: String, lang: String) -> CmdResult<ColorInfo> {
    info(s.backend.config_dir(), &color, &lang).map_err(err_chain)
}

/// HSL (degrees, percent, percent) → `#RRGGBB`.
#[tauri::command(async)]
pub fn color_from_hsl(h: f64, s: f64, l: f64) -> String {
    from_hsl(Hsl {
        h,
        s: s / 100.0,
        l: l / 100.0,
    })
    .to_hex()
}

/// Preview of a custom format template (settings page).
#[tauri::command(async)]
pub fn color_preview(template: String, color: String) -> CmdResult<String> {
    let c = parse(&color).map_err(err_chain)?;
    Ok(format::format_color(c, &template, None))
}

/// WCAG 2.x contrast of text `fg` on background `bg` (contrast checker).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContrastInfo {
    /// Unrounded ratio, 1..=21.
    pub ratio: f64,
    /// Two decimals, never rounded up (`4.49` for 4.499).
    pub display: String,
    pub aa_normal: bool,
    pub aa_large: bool,
    pub aaa_normal: bool,
    pub aaa_large: bool,
}

pub fn contrast_of(fg: &str, bg: &str) -> Result<ContrastInfo> {
    let c = contrast::check(parse(fg)?, parse(bg)?);
    Ok(ContrastInfo {
        ratio: c.ratio,
        display: contrast::display_ratio(c.ratio),
        aa_normal: c.aa_normal,
        aa_large: c.aa_large,
        aaa_normal: c.aaa_normal,
        aaa_large: c.aaa_large,
    })
}

#[tauri::command(async)]
pub fn color_contrast(fg: String, bg: String) -> CmdResult<ContrastInfo> {
    contrast_of(&fg, &bg).map_err(err_chain)
}

#[tauri::command(async)]
pub fn copy_text(text: String) -> CmdResult<()> {
    samtix_platform::picker::set_clipboard_text(&text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_actions() {
        let dir = tempfile::tempdir().expect("tempdir");
        let d = dir.path();
        let list = edit_history(d, "add", Some("#112233")).expect("add");
        assert_eq!(list.len(), 1);
        edit_history(d, "add", Some("#445566")).expect("add");
        let list = edit_history(d, "pin", Some("#112233")).expect("pin");
        assert!(list.iter().any(|e| e.color == "#112233" && e.pinned));
        let list = edit_history(d, "clear", None).expect("clear");
        assert_eq!(list.len(), 1, "pinned color kept");
        let list = edit_history(d, "delete", Some("#112233")).expect("delete");
        assert!(list.is_empty());
        assert!(edit_history(d, "explode", Some("#112233")).is_err());
        assert!(edit_history(d, "add", Some("not a color")).is_err());
        assert!(edit_history(d, "add", None).is_err());
    }

    #[test]
    fn info_and_conversions() {
        let dir = tempfile::tempdir().expect("tempdir");
        let i = info(dir.path(), "#8a1538", "en").expect("info");
        assert_eq!(i.hex, "#8A1538");
        assert_eq!(i.formats[0].value, "#8A1538");
        assert_eq!(color_from_hsl(0.0, 100.0, 50.0), "#FF0000");
        assert_eq!(
            color_preview("%Re-%Gr".into(), "#010203".into()).as_deref(),
            Ok("1-2")
        );
        assert!(info(dir.path(), "#xyz", "en").is_err());
    }

    #[test]
    fn contrast_command() {
        let c = contrast_of("#000000", "#FFFFFF").expect("contrast");
        assert_eq!(c.display, "21.00");
        assert!(c.aa_normal && c.aaa_normal);
        let c = contrast_of("#777777", "#fff").expect("contrast");
        assert_eq!(c.display, "4.47");
        assert!(c.aa_large && !c.aa_normal);
        assert!(contrast_of("nope", "#fff").is_err());
    }
}
