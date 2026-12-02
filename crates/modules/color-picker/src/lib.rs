//! Color Picker module: connects `samtix-color-core` (formats, names) to the
//! platform overlay (`samtix_platform::picker`).
//!
//! Ported behaviour comes from PowerToys `src/modules/colorPicker/`
//! (ColorPickerUI: `Keyboard/KeyboardMonitor.cs` activation,
//! `Helpers/AppStateHandler.cs` show → pick → copy or open the editor,
//! `Helpers/ClipboardHelper.cs`, `ViewModels/MainViewModel.cs` history,
//! `Settings/UserSettings.cs`, `Helpers/ColorRepresentationHelper.cs`).
//!
//! The overlay runs inside the runner (no separate resident process, unlike
//! PowerToys' `ColorPickerUI`). The editor is a page of the on-demand settings
//! app (`samtix-settings --page color_picker_editor`), so it costs nothing
//! while closed.

pub mod config;
pub mod history;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use samtix_color_core::{Rgb, convert, names};
use samtix_core::hotkey::Hotkey;
use samtix_core::i18n::{self, Direction, Localizer};
use samtix_core::module::{HotkeyBinding, Module, ModuleContext, ModuleError, Os, Result};
use samtix_core::settings::SettingsStore;
use samtix_platform::picker::{self, PickerLabel, PickerOptions, PickerOutcome};
use serde::Serialize;
use serde_json::{Value, json};

use config::{ClickAction, Config};
use history::History;

pub const ID: &str = "color_picker";
pub const ACTION_ACTIVATE: &str = "activate";
/// Settings app page that hosts the editor.
pub const EDITOR_PAGE: &str = "color_picker_editor";
const DEFAULT_HOTKEY: &str = "Win+Shift+C";
/// Lighter and darker shades shown in the editor.
pub const SHADES: usize = 3;

const SETTINGS_EXE: &str = if cfg!(windows) {
    "samtix-settings.exe"
} else {
    "samtix-settings"
};

/// Localized color names for one language, keyed by message id.
#[derive(Debug, Clone, Default)]
struct NameCache {
    lang: String,
    names: Arc<HashMap<&'static str, String>>,
}

impl NameCache {
    fn build(lang: &str) -> Self {
        let loc = Localizer::new(lang);
        let names = names::TABLE
            .iter()
            .map(|e| (e.id, loc.t(&format!("color-{}", e.id))))
            .collect();
        Self {
            lang: loc.language().to_owned(),
            names: Arc::new(names),
        }
    }
}

#[derive(Debug)]
struct Shared {
    config: Config,
    config_dir: PathBuf,
    names: NameCache,
}

#[derive(Debug, Default)]
pub struct ColorPicker {
    shared: Option<Arc<Mutex<Shared>>>,
}

impl ColorPicker {
    pub fn new() -> Self {
        Self::default()
    }

    fn shared(&self) -> Result<&Arc<Mutex<Shared>>> {
        self.shared
            .as_ref()
            .ok_or_else(|| ModuleError::Other("color picker is not enabled".into()))
    }

    fn activate(&self) -> Result<()> {
        if picker::is_active() {
            return Ok(());
        }
        let shared = Arc::clone(self.shared()?);
        let (spec, show_name, names, rtl) = {
            let mut s = lock(&shared)?;
            // The UI language may have changed since `enable` (general.json
            // is the source of truth); names are rebuilt only when it did.
            let lang = current_language(&s.config_dir).unwrap_or_else(|| s.names.lang.clone());
            if i18n::normalize(&lang) != s.names.lang {
                s.names = NameCache::build(&lang);
            }
            (
                s.config.copy_format(),
                s.config.show_color_name,
                Arc::clone(&s.names.names),
                i18n::direction(&s.names.lang) == Direction::Rtl,
            )
        };
        let label_names = Arc::clone(&names);
        let options = PickerOptions {
            label: Box::new(move |v| {
                let c = Rgb::from_u32(v);
                let name = name_of(&label_names, c);
                PickerLabel {
                    value: config::render(&spec, c, &name),
                    name: show_name.then_some(name),
                }
            }),
            on_finish: Box::new(move |outcome| {
                if let PickerOutcome::Picked(v) = outcome
                    && let Err(e) = on_picked(&shared, &names, Rgb::from_u32(v))
                {
                    tracing::error!("{ID}: {e}");
                }
            }),
            rtl,
        };
        picker::start(options).map_err(|e| ModuleError::Other(e.to_string()))
    }
}

fn lock(shared: &Mutex<Shared>) -> Result<std::sync::MutexGuard<'_, Shared>> {
    shared
        .lock()
        .map_err(|_| ModuleError::Other("color picker state poisoned".into()))
}

fn name_of(names: &HashMap<&'static str, String>, c: Rgb) -> String {
    let id = names::nearest(c).0.id;
    names.get(id).cloned().unwrap_or_else(|| id.to_owned())
}

fn current_language(dir: &Path) -> Option<String> {
    SettingsStore::new(dir)
        .load_general()
        .ok()
        .map(|g| g.language)
}

/// A color was clicked: copy it or open the editor, and remember it.
fn on_picked(shared: &Mutex<Shared>, names: &HashMap<&'static str, String>, c: Rgb) -> Result<()> {
    let (config, dir) = {
        let s = lock(shared)?;
        (s.config.clone(), s.config_dir.clone())
    };
    let mut history = History::load(&dir);
    history.push(c, config.history_length);
    if let Err(e) = history.save(&dir) {
        tracing::warn!("{ID}: cannot save history: {e}");
    }
    match config.click_action {
        ClickAction::Copy => {
            let text = config::render(&config.copy_format(), c, &name_of(names, c));
            picker::set_clipboard_text(&text).map_err(|e| ModuleError::Other(e.to_string()))?;
            tracing::info!("{ID}: copied {text}");
        }
        ClickAction::Editor => open_editor()?,
    }
    Ok(())
}

/// Start the settings app on the editor page (a running one switches page).
fn open_editor() -> Result<()> {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join(SETTINGS_EXE)))
        .filter(|p| p.is_file())
        .ok_or_else(|| ModuleError::Other(format!("{SETTINGS_EXE} not found")))?;
    // Unelevated even when the runner is elevated (the exe sits in a folder
    // the user may be able to write to).
    samtix_platform::spawn_unelevated(&exe, &["--page".into(), EDITOR_PAGE.into()])
        .map_err(|e| ModuleError::Other(format!("cannot start {}: {e}", exe.display())))?;
    Ok(())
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
            "formats": config::default_formats_json(),
            "custom_formats": [],
            "history_length": config::DEFAULT_HISTORY,
            "show_color_name": true,
            "show_contrast_checker": true
        })
    }

    fn enable(&mut self, ctx: &ModuleContext, settings: &Value) -> Result<()> {
        self.shared = Some(Arc::new(Mutex::new(Shared {
            config: Config::from_settings(settings),
            config_dir: ctx.config_dir.clone(),
            names: NameCache::build(&ctx.language),
        })));
        Ok(())
    }

    fn disable(&mut self) -> Result<()> {
        // No hook or window may outlive the module.
        picker::cancel();
        self.shared = None;
        Ok(())
    }

    fn on_settings_changed(&mut self, settings: &Value) -> Result<()> {
        if let Some(shared) = &self.shared {
            lock(shared)?.config = Config::from_settings(settings);
        }
        Ok(())
    }

    fn on_hotkey(&mut self, action: &str) -> Result<()> {
        match action {
            ACTION_ACTIVATE => self.activate(),
            other => Err(ModuleError::Other(format!("unknown action `{other}`"))),
        }
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        hotkey_from(settings, DEFAULT_HOTKEY)
            .map(|hotkey| HotkeyBinding::new(ACTION_ACTIVATE, hotkey))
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

// ---------------------------------------------------------------------------
// Editor data (used by the settings app)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FormatValue {
    pub name: String,
    pub value: String,
}

/// Everything the editor shows for one color.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ColorInfo {
    /// `#RRGGBB`.
    pub hex: String,
    pub rgb: [u8; 3],
    /// HSL as degrees and percent, for the manual sliders.
    pub hsl: [f64; 3],
    /// Fluent id of the approximate name (`color-crimson`).
    pub name_id: String,
    /// Every enabled format, in order.
    pub formats: Vec<FormatValue>,
    /// Nearest first.
    pub lighter: Vec<String>,
    pub darker: Vec<String>,
    /// Text on this color should be dark.
    pub dark_text: bool,
}

/// Describe `c` with the enabled formats of `config`; `lang` localizes `%Na`.
pub fn describe(c: Rgb, config: &Config, lang: &str) -> ColorInfo {
    let name_id = names::message_id(c);
    let name = Localizer::new(lang).t(&name_id);
    let hsl = convert::to_hsl(c);
    let hex = |v: Vec<Rgb>| v.into_iter().map(Rgb::to_hex).collect();
    ColorInfo {
        hex: c.to_hex(),
        rgb: [c.r, c.g, c.b],
        hsl: [
            hsl.h.round(),
            (hsl.s * 100.0).round(),
            (hsl.l * 100.0).round(),
        ],
        name_id,
        formats: config
            .enabled()
            .map(|f| FormatValue {
                name: f.name.clone(),
                value: config::render(f, c, &name),
            })
            .collect(),
        lighter: hex(convert::lighter(c, SHADES)),
        darker: hex(convert::darker(c, SHADES)),
        dark_text: c.prefers_dark_text(),
    }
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
    fn new_features_have_their_own_switches() {
        let s = ColorPicker::new().default_settings();
        assert_eq!(s["show_contrast_checker"], true);
        // The developer formats exist but are off until switched on.
        let c = Config::from_settings(&s);
        for name in [
            "CSS oklch",
            "Tailwind",
            "Tailwind exact",
            "SwiftUI",
            "Flutter / Compose",
        ] {
            let f = c.formats.iter().find(|f| f.name == name);
            assert_eq!(f.map(|f| f.enabled), Some(false), "{name}");
        }
    }

    #[test]
    fn invalid_hotkey_falls_back() {
        let m = ColorPicker::new();
        let hk = m.hotkeys(&json!({"hotkey": "nonsense"}));
        assert_eq!(hk[0].hotkey.to_string(), "Win+Shift+C");
    }

    #[test]
    fn every_color_name_is_translated() {
        for lang in ["ar", "en"] {
            let cache = NameCache::build(lang);
            for e in names::TABLE {
                let name = &cache.names[e.id];
                assert!(
                    !name.is_empty() && name != &format!("color-{}", e.id),
                    "{lang}: missing color-{}",
                    e.id
                );
            }
        }
        let ar = NameCache::build("ar");
        let en = NameCache::build("en");
        assert_ne!(ar.names["red"], en.names["red"]);
    }

    #[test]
    fn describe_uses_enabled_formats_and_names() {
        let m = ColorPicker::new();
        let mut settings = m.default_settings();
        settings["custom_formats"] = json!([{"name": "Named", "template": "%Na=%Rex"}]);
        let config = Config::from_settings(&settings);
        let info = describe(Rgb::new(0xFF, 0, 0), &config, "en");
        assert_eq!(info.hex, "#FF0000");
        assert_eq!(info.name_id, "color-red");
        let names: Vec<_> = info.formats.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["HEX", "RGB", "HSL", "Named"]);
        assert_eq!(info.formats[3].value, "Red=ff");
        assert_eq!(info.lighter.len(), SHADES);
        assert_eq!(info.darker.len(), SHADES);
        assert_eq!(info.hsl, [0.0, 100.0, 50.0]);
        assert!(
            info.dark_text,
            "black on pure red has the higher WCAG contrast"
        );
        let ar = describe(Rgb::new(0xFF, 0, 0), &config, "ar");
        assert_ne!(ar.formats[3].value, "Red=ff");
    }

    #[test]
    fn pick_copies_or_opens_editor_and_records_history() {
        let dir = tempfile::tempdir().expect("tempdir");
        let m = ColorPicker::new();
        let shared = Mutex::new(Shared {
            config: Config::from_settings(&m.default_settings()),
            config_dir: dir.path().to_owned(),
            names: NameCache::build("en"),
        });
        let names = NameCache::build("en").names;
        // The editor action needs the settings exe next to the test binary,
        // which is absent: the pick must still be recorded.
        if let Ok(mut s) = shared.lock() {
            s.config.click_action = ClickAction::Editor;
        }
        assert!(on_picked(&shared, &names, Rgb::new(1, 2, 3)).is_err());
        let h = History::load(dir.path());
        assert_eq!(h.colors[0].color, "#010203");
    }

    #[test]
    fn disabled_module_cannot_activate() {
        let mut m = ColorPicker::new();
        assert!(m.on_hotkey(ACTION_ACTIVATE).is_err());
        assert!(m.on_hotkey("other").is_err());
        let ctx = ModuleContext {
            config_dir: std::env::temp_dir(),
            language: "ar".into(),
        };
        m.enable(&ctx, &m.default_settings()).expect("enable");
        assert!(m.shared.is_some());
        m.disable().expect("disable");
        assert!(m.shared.is_none());
    }
}
