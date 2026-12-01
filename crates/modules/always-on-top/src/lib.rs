//! Always on Top module: `Win+Ctrl+T` pins the active window above all others.
//!
//! Behaviour ported from PowerToys `src/modules/alwaysontop/AlwaysOnTop/`:
//! - `AlwaysOnTop.cpp` — `ProcessCommand` (Game Mode check, exclusion check,
//!   toggle on the topmost state, sound only when the state changed),
//!   `UnpinAll` on exit, `StartTrackingTopmostWindows` (take back windows a
//!   previous run pinned), unpinning windows that become excluded;
//! - `Settings.cpp` / `SettingsConstants.h` — the settings and their ranges;
//! - `src/common/utils/excluded_apps.h` — matching excluded apps by executable;
//! - `Sound.h` — pin/unpin sounds.
//!
//! Ghost mode is new in Samtix: a second hotkey (off by default) makes the
//! foreground window semi-transparent and click-through, pinned on top, so a
//! video or a reference can stay visible over your work; pressing it again
//! turns every ghost back into a normal window.
//!
//! The Win32 side (topmost, frame, event hooks, ghosts) is in
//! `samtix_platform::pin` (`crates/platform/src/windows/always_on_top.rs`).
//! This crate holds the policy and stays free of OS calls.

use samtix_core::brand;
use samtix_core::hotkey::Hotkey;
use samtix_core::module::{HotkeyBinding, Module, ModuleContext, Os, Result};
use samtix_platform::WindowId;
use samtix_platform::pin::{self, FrameStyle, PinSound, WindowInfo};
use serde_json::{Value, json};

pub const ID: &str = "always_on_top";
pub const ACTION_TOGGLE: &str = "toggle";
pub const ACTION_GHOST: &str = "ghost";
const DEFAULT_HOTKEY: &str = "Win+Ctrl+T";
/// G for ghost; clashes with neither Win+Ctrl+T nor the Color Picker's
/// Win+Shift+C, and Windows does not reserve it.
pub const DEFAULT_GHOST_HOTKEY: &str = "Win+Ctrl+G";
const DEFAULT_GHOST_OPACITY: u8 = 60;
const DEFAULT_COLOR: &str = "#8A1538";

/// Ranges used by the settings UI.
const THICKNESS_RANGE: (u32, u32) = (1, 15);
const OPACITY_RANGE: (u8, u8) = (10, 100);
const GHOST_OPACITY_RANGE: (u8, u8) = (20, 90);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    /// Samtix brand colour (`--primary`).
    Theme,
    /// The Windows accent colour.
    Windows,
    Custom(u32),
}

/// Parsed module settings. Unknown or out-of-range values fall back to the
/// defaults or are clamped, so a hand-edited file never breaks the module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub frame_enabled: bool,
    pub color: ColorMode,
    pub thickness: u32,
    pub opacity: u8,
    pub rounded: bool,
    pub sound: bool,
    pub excluded_apps: Vec<String>,
    pub disable_in_game_mode: bool,
    /// Ghost mode hotkey registered (off by default).
    pub ghost_enabled: bool,
    /// Opacity of a ghost, percent.
    pub ghost_opacity: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self::from_settings(&Value::Null)
    }
}

impl Config {
    pub fn from_settings(s: &Value) -> Self {
        let bool_or = |k: &str, d: bool| s.get(k).and_then(Value::as_bool).unwrap_or(d);
        let custom = s
            .get("frame_color")
            .and_then(Value::as_str)
            .and_then(parse_hex_color)
            .or_else(|| parse_hex_color(DEFAULT_COLOR))
            .unwrap_or(brand::LIGHT.primary);
        let color = match s.get("frame_color_mode").and_then(Value::as_str) {
            Some("windows") => ColorMode::Windows,
            Some("custom") => ColorMode::Custom(custom),
            _ => ColorMode::Theme,
        };
        let thickness = s
            .get("frame_thickness")
            .and_then(Value::as_u64)
            .map_or(4, |v| {
                v.clamp(THICKNESS_RANGE.0.into(), THICKNESS_RANGE.1.into()) as u32
            });
        let opacity = s
            .get("frame_opacity")
            .and_then(Value::as_u64)
            .map_or(100, |v| {
                v.clamp(OPACITY_RANGE.0.into(), OPACITY_RANGE.1.into()) as u8
            });
        let ghost_opacity = s
            .get("ghost_opacity")
            .and_then(Value::as_u64)
            .map_or(DEFAULT_GHOST_OPACITY, |v| {
                v.clamp(GHOST_OPACITY_RANGE.0.into(), GHOST_OPACITY_RANGE.1.into()) as u8
            });
        let excluded_apps = match s.get("excluded_apps") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            // Also accept one app per line, as PowerToys stores it.
            Some(Value::String(t)) => t.lines().map(str::to_owned).collect(),
            _ => Vec::new(),
        }
        .into_iter()
        .map(|a| a.trim().to_owned())
        .filter(|a| !a.is_empty())
        .collect();
        Self {
            frame_enabled: bool_or("frame_enabled", true),
            color,
            thickness,
            opacity,
            rounded: bool_or("rounded_corners", true),
            sound: bool_or("sound", false),
            excluded_apps,
            disable_in_game_mode: bool_or("disable_in_game_mode", true),
            ghost_enabled: bool_or("ghost_enabled", false),
            ghost_opacity,
        }
    }

    /// Frame style to draw, resolving the colour mode. `accent` is the
    /// current Windows accent colour, if known.
    pub fn frame(&self, accent: Option<u32>) -> Option<FrameStyle> {
        self.frame_enabled.then(|| FrameStyle {
            color: match self.color {
                ColorMode::Theme => brand::LIGHT.primary,
                ColorMode::Windows => accent.unwrap_or(brand::LIGHT.primary),
                ColorMode::Custom(c) => c,
            },
            thickness: self.thickness,
            opacity: self.opacity,
            rounded: self.rounded,
        })
    }

    /// Whether the executable at `process_path` is on the exclusion list.
    /// An entry matches the file name, with or without `.exe`, ignoring case.
    /// Entries containing a path separator match anywhere in the full path.
    pub fn is_excluded(&self, process_path: &str) -> bool {
        if process_path.is_empty() {
            return false;
        }
        let path = process_path.to_lowercase();
        let file = path.rsplit(['\\', '/']).next().unwrap_or(&path);
        let stem = file.strip_suffix(".exe").unwrap_or(file);
        self.excluded_apps.iter().any(|entry| {
            let entry = entry.to_lowercase();
            if entry.contains(['\\', '/']) {
                path.contains(&entry)
            } else {
                file == entry || stem == entry.strip_suffix(".exe").unwrap_or(&entry)
            }
        })
    }
}

fn parse_hex_color(s: &str) -> Option<u32> {
    let hex = s.trim().strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// Window classes of the shell itself (desktop, taskbars, Start, Search,
/// Task View): pinning them makes no sense and can break the shell.
const SYSTEM_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "ForegroundStaging",
];

/// Shell host processes (Start menu, Search, Action Center, lock screen).
const SYSTEM_PROCESSES: &[&str] = &[
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "lockapp.exe",
];

pub fn is_system_window(info: &WindowInfo) -> bool {
    if info.shell || SYSTEM_CLASSES.contains(&info.class_name.as_str()) {
        return true;
    }
    let path = info.process_path.to_lowercase();
    let file = path.rsplit(['\\', '/']).next().unwrap_or(&path);
    SYSTEM_PROCESSES.contains(&file)
}

/// What a toggle did (for logs and tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Pinned,
    Unpinned,
    Ghosted,
    /// Every ghost (this many) became a normal window again.
    Unghosted(usize),
    Skipped(SkipReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    NoWindow,
    GameMode,
    SystemWindow,
    Excluded,
    Failed,
}

#[derive(Debug, Default)]
pub struct AlwaysOnTop {
    enabled: bool,
    config: Config,
}

impl AlwaysOnTop {
    pub fn new() -> Self {
        Self::default()
    }

    fn frame(&self) -> Option<FrameStyle> {
        let accent = match self.config.color {
            ColorMode::Windows => pin::accent_color(),
            _ => None,
        };
        self.config.frame(accent)
    }

    /// The checks shared by pinning and ghosting: Game Mode, a window to
    /// act on, not the shell, not excluded.
    fn target(
        &self,
        window: Option<WindowId>,
    ) -> std::result::Result<(WindowId, WindowInfo), SkipReason> {
        if self.config.disable_in_game_mode && pin::game_mode_active() {
            return Err(SkipReason::GameMode);
        }
        let window = window.ok_or(SkipReason::NoWindow)?;
        let info = pin::window_info(window).map_err(|e| {
            tracing::warn!(module = ID, "cannot inspect the window: {e}");
            SkipReason::NoWindow
        })?;
        if is_system_window(&info) {
            return Err(SkipReason::SystemWindow);
        }
        if self.config.is_excluded(&info.process_path) {
            return Err(SkipReason::Excluded);
        }
        Ok((window, info))
    }

    /// Ghost hotkey: if any window is a ghost, turn every ghost back into a
    /// normal window; otherwise make `window` (the foreground window) one.
    pub fn toggle_ghost(&mut self, window: Option<WindowId>) -> Outcome {
        let ghosts = pin::ghosted_windows().len();
        if ghosts > 0 {
            let n = pin::unghost_all();
            if self.config.sound {
                pin::play_sound(PinSound::Off);
            }
            tracing::info!(module = ID, unghosted = n, "ghost off");
            return Outcome::Unghosted(n);
        }
        let (window, info) = match self.target(window) {
            Ok(t) => t,
            Err(reason) => return Outcome::Skipped(reason),
        };
        match pin::ghost(window, self.frame(), self.config.ghost_opacity) {
            Ok(()) => {
                if self.config.sound {
                    pin::play_sound(PinSound::On);
                }
                tracing::info!(module = ID, process = %info.process_path, "ghost on");
                Outcome::Ghosted
            }
            Err(e) => {
                tracing::warn!(
                    module = ID,
                    process = %info.process_path,
                    "cannot make the window a ghost: {e}"
                );
                Outcome::Skipped(SkipReason::Failed)
            }
        }
    }

    /// Pin or unpin `window` (the foreground window for the hotkey).
    pub fn toggle(&mut self, window: Option<WindowId>) -> Outcome {
        let (window, info) = match self.target(window) {
            Ok(t) => t,
            Err(reason) => return Outcome::Skipped(reason),
        };
        // Like PowerToys, the hotkey toggles the topmost state, so it also
        // clears topmost from a window that set it itself.
        let topmost = pin::is_pinned(window) || pin::is_topmost(window).unwrap_or(false);
        let (result, outcome, sound) = if topmost {
            (pin::unpin(window), Outcome::Unpinned, PinSound::Off)
        } else {
            (
                pin::pin(window, self.frame()),
                Outcome::Pinned,
                PinSound::On,
            )
        };
        match result {
            Ok(()) => {
                if self.config.sound {
                    pin::play_sound(sound);
                }
                tracing::info!(
                    module = ID,
                    ?outcome,
                    process = %info.process_path,
                    pinned = pin::pinned_windows().len(),
                    hooks = pin::active_hooks(),
                    "toggled"
                );
                outcome
            }
            Err(e) => {
                // Typically an elevated window while Samtix is not elevated.
                tracing::warn!(
                    module = ID,
                    process = %info.process_path,
                    elevated = samtix_platform::is_elevated(),
                    "cannot change the window: {e}"
                );
                Outcome::Skipped(SkipReason::Failed)
            }
        }
    }

    fn unpin_excluded(&self) {
        for w in pin::pinned_windows() {
            let excluded = pin::window_info(w)
                .map(|i| self.config.is_excluded(&i.process_path))
                .unwrap_or(false);
            if excluded && let Err(e) = pin::unpin(w) {
                tracing::warn!(module = ID, "cannot unpin an excluded window: {e}");
            }
        }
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
            "frame_color": DEFAULT_COLOR,
            "frame_thickness": 4,
            "frame_opacity": 100,
            "rounded_corners": true,
            "sound": false,
            "excluded_apps": [],
            "disable_in_game_mode": true,
            "ghost_enabled": false,
            "ghost_hotkey": DEFAULT_GHOST_HOTKEY,
            "ghost_opacity": DEFAULT_GHOST_OPACITY
        })
    }

    fn enable(&mut self, _ctx: &ModuleContext, settings: &Value) -> Result<()> {
        self.config = Config::from_settings(settings);
        self.enabled = true;
        // Windows a previous run pinned (e.g. before a crash) are ours again,
        // so they get their frame back and are released on exit.
        let adopted = pin::adopt_pinned(self.frame());
        if adopted > 0 {
            tracing::info!(module = ID, adopted, "took back windows pinned earlier");
            self.unpin_excluded();
        }
        Ok(())
    }

    fn disable(&mut self) -> Result<()> {
        // Ghosts first (a window pinned before it became a ghost stays
        // pinned until the next line), then only windows Samtix pinned;
        // this also removes every event hook.
        let ghosts = pin::unghost_all();
        let n = pin::unpin_all();
        if ghosts > 0 {
            tracing::info!(module = ID, ghosts, "ghosts restored");
        }
        tracing::info!(module = ID, unpinned = n, "disabled");
        self.enabled = false;
        Ok(())
    }

    fn on_settings_changed(&mut self, settings: &Value) -> Result<()> {
        let config = Config::from_settings(settings);
        if config == self.config {
            return Ok(());
        }
        let exclusions_changed = config.excluded_apps != self.config.excluded_apps;
        let opacity_changed = config.ghost_opacity != self.config.ghost_opacity;
        self.config = config;
        if self.enabled {
            pin::set_frame(self.frame());
            if !self.config.ghost_enabled {
                // Turning ghost mode off leaves no ghost behind.
                pin::unghost_all();
            } else if opacity_changed {
                pin::set_ghost_opacity(self.config.ghost_opacity);
            }
            if exclusions_changed {
                self.unpin_excluded();
            }
        }
        Ok(())
    }

    fn on_hotkey(&mut self, action: &str) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }
        let outcome = match action {
            ACTION_TOGGLE => self.toggle(pin::foreground_window()),
            ACTION_GHOST if self.config.ghost_enabled => {
                self.toggle_ghost(pin::foreground_window())
            }
            _ => return Ok(()),
        };
        tracing::debug!(module = ID, action, ?outcome, "hotkey");
        Ok(())
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        let mut out: Vec<HotkeyBinding> = hotkey_from(settings, "hotkey", DEFAULT_HOTKEY)
            .map(|hotkey| HotkeyBinding {
                action: ACTION_TOGGLE,
                hotkey,
            })
            .into_iter()
            .collect();
        // The ghost hotkey exists only while ghost mode is switched on.
        if Config::from_settings(settings).ghost_enabled
            && let Some(hotkey) = hotkey_from(settings, "ghost_hotkey", DEFAULT_GHOST_HOTKEY)
            && !out.iter().any(|b| b.hotkey == hotkey)
        {
            out.push(HotkeyBinding {
                action: ACTION_GHOST,
                hotkey,
            });
        }
        out
    }
}

/// Read `settings[key]` as a hotkey, falling back to `default`.
fn hotkey_from(settings: &Value, key: &str, default: &str) -> Option<Hotkey> {
    settings
        .get(key)
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .or_else(|| default.parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let m = AlwaysOnTop::new();
        let c = Config::from_settings(&m.default_settings());
        assert_eq!(c, Config::default());
        assert!(c.frame_enabled && c.rounded && c.disable_in_game_mode && !c.sound);
        assert_eq!(c.color, ColorMode::Theme);
        assert_eq!((c.thickness, c.opacity), (4, 100));
        let f = c.frame(None).expect("frame");
        assert_eq!(f.color, brand::LIGHT.primary);
        assert_eq!(
            m.hotkeys(&m.default_settings())[0].hotkey.to_string(),
            "Win+Ctrl+T"
        );
    }

    #[test]
    fn settings_are_parsed_and_clamped() {
        let c = Config::from_settings(&json!({
            "frame_enabled": true,
            "frame_color_mode": "custom",
            "frame_color": "#00ff7f",
            "frame_thickness": 99,
            "frame_opacity": 0,
            "rounded_corners": false,
            "sound": true,
            "excluded_apps": ["  game.exe ", "", "C:\\Tools\\"],
            "disable_in_game_mode": false
        }));
        assert_eq!(c.color, ColorMode::Custom(0x00FF7F));
        assert_eq!((c.thickness, c.opacity), (15, 10));
        assert_eq!(c.excluded_apps, ["game.exe", "C:\\Tools\\"]);
        assert!(!c.rounded && c.sound && !c.disable_in_game_mode);

        let c = Config::from_settings(&json!({
            "frame_color_mode": "custom", "frame_color": "red", "frame_enabled": false
        }));
        assert_eq!(c.color, ColorMode::Custom(0x8A1538));
        assert_eq!(c.frame(None), None);

        let c = Config::from_settings(&json!({"frame_color_mode": "windows"}));
        assert_eq!(c.frame(Some(0x0078D4)).map(|f| f.color), Some(0x0078D4));
        assert_eq!(
            c.frame(None).map(|f| f.color),
            Some(brand::LIGHT.primary),
            "falls back to the theme colour"
        );

        let c = Config::from_settings(&json!({"excluded_apps": "a.exe\nb\n"}));
        assert_eq!(c.excluded_apps, ["a.exe", "b"]);
    }

    #[test]
    fn exclusions_match_executables() {
        let c = Config::from_settings(&json!({
            "excluded_apps": ["Game.exe", "obs64", "\\steamapps\\"]
        }));
        assert!(c.is_excluded("C:\\Games\\GAME.EXE"));
        assert!(c.is_excluded("C:\\Program Files\\obs-studio\\bin\\64bit\\obs64.exe"));
        assert!(c.is_excluded("D:\\Steam\\steamapps\\common\\x\\x.exe"));
        assert!(!c.is_excluded("C:\\Games\\endgame.exe"));
        assert!(!c.is_excluded("C:\\Windows\\notepad.exe"));
        assert!(!c.is_excluded(""));
    }

    #[test]
    fn system_windows_are_skipped() {
        let w = |class: &str, path: &str, shell| WindowInfo {
            process_path: path.into(),
            class_name: class.into(),
            shell,
        };
        assert!(is_system_window(&w(
            "Shell_TrayWnd",
            "C:\\Windows\\explorer.exe",
            false
        )));
        assert!(is_system_window(&w(
            "Progman",
            "C:\\Windows\\explorer.exe",
            false
        )));
        assert!(is_system_window(&w("X", "", true)));
        assert!(is_system_window(&w(
            "Windows.UI.Core.CoreWindow",
            "C:\\Windows\\SystemApps\\X\\StartMenuExperienceHost.exe",
            false
        )));
        assert!(!is_system_window(&w(
            "CabinetWClass",
            "C:\\Windows\\explorer.exe",
            false
        )));
        assert!(!is_system_window(&w(
            "Notepad",
            "C:\\Windows\\notepad.exe",
            false
        )));
    }

    #[test]
    fn ghost_mode_is_off_by_default_and_has_its_own_hotkey() {
        let m = AlwaysOnTop::new();
        let d = m.default_settings();
        let c = Config::from_settings(&d);
        assert!(!c.ghost_enabled);
        assert_eq!(c.ghost_opacity, 60);
        // Off: only the pin hotkey is registered.
        let hk = m.hotkeys(&d);
        assert_eq!(hk.len(), 1);
        assert_eq!(hk[0].action, ACTION_TOGGLE);

        let mut on = d.clone();
        on["ghost_enabled"] = json!(true);
        let hk = m.hotkeys(&on);
        assert_eq!(hk.len(), 2);
        assert_eq!(hk[1].action, ACTION_GHOST);
        assert_eq!(hk[1].hotkey.to_string(), DEFAULT_GHOST_HOTKEY);
        // Distinct from the other built-in shortcuts.
        for other in ["Win+Ctrl+T", "Win+Shift+C"] {
            assert_ne!(hk[1].hotkey.to_string(), other);
        }

        // Custom and invalid values.
        on["ghost_hotkey"] = json!("Ctrl+Alt+F8");
        assert_eq!(m.hotkeys(&on)[1].hotkey.to_string(), "Ctrl+Alt+F8");
        on["ghost_hotkey"] = json!("nonsense");
        assert_eq!(m.hotkeys(&on)[1].hotkey.to_string(), DEFAULT_GHOST_HOTKEY);
        // The same keys as the pin hotkey are not registered twice.
        on["ghost_hotkey"] = json!("Win+Ctrl+T");
        assert_eq!(m.hotkeys(&on).len(), 1);
    }

    #[test]
    fn ghost_opacity_is_clamped() {
        let c = |v: Value| Config::from_settings(&json!({ "ghost_opacity": v })).ghost_opacity;
        assert_eq!(c(json!(5)), 20);
        assert_eq!(c(json!(100)), 90);
        assert_eq!(c(json!(45)), 45);
        assert_eq!(c(json!("x")), 60);
    }

    #[test]
    fn ghost_hotkey_does_nothing_while_off_or_disabled() {
        let mut m = AlwaysOnTop::new();
        // Module not enabled: ignored.
        assert!(m.on_hotkey(ACTION_GHOST).is_ok());
        m.enabled = true;
        // Ghost mode off: ignored, nothing becomes a ghost.
        assert!(m.on_hotkey(ACTION_GHOST).is_ok());
        assert!(pin::ghosted_windows().is_empty());
        m.config.disable_in_game_mode = false;
        assert_eq!(m.toggle_ghost(None), Outcome::Skipped(SkipReason::NoWindow));
        assert_eq!(pin::active_hooks(), 0);
    }

    /// The default ghost hotkey can be registered with `RegisterHotKey`
    /// (no other program or Windows itself owns it on this desktop).
    /// `cargo test -p samtix-module-always-on-top -- --ignored ghost_hotkey_registers`
    #[test]
    #[ignore = "registers a global hotkey on the interactive desktop"]
    fn ghost_hotkey_registers() {
        let hk: Hotkey = DEFAULT_GHOST_HOTKEY.parse().expect("parse");
        assert_eq!(samtix_platform::hotkey_available(&hk).ok(), Some(true));
    }

    #[test]
    fn toggle_without_a_window_does_nothing() {
        let mut m = AlwaysOnTop::new();
        m.config.disable_in_game_mode = false;
        assert_eq!(m.toggle(None), Outcome::Skipped(SkipReason::NoWindow));
        assert_eq!(pin::active_hooks(), 0);
    }
}
