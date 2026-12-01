//! Typed settings. Parsing never fails: unknown values fall back to the
//! defaults and numbers are clamped, so a hand-edited file cannot break the
//! module.

use std::path::{Path, PathBuf};

use samtix_core::hotkey::{Hotkey, Key, Modifiers};
use samtix_platform::screenshot::{FolderPaste, ImageFormat, Scope};
use serde_json::{Value, json};

pub const DEFAULT_REGION_HOTKEY: &str = "Win+Ctrl+Shift+S";
pub const DEFAULT_FULLSCREEN_HOTKEY: &str = "Win+Ctrl+Shift+F";
pub const DEFAULT_WINDOW_HOTKEY: &str = "Win+Ctrl+Shift+W";
pub const DEFAULT_PATTERN: &str = "Screenshot {date} {time}";
pub const DEFAULT_JPEG_QUALITY: u8 = 90;
pub const JPEG_QUALITY_RANGE: (u8, u8) = (10, 100);

/// The three captures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Region,
    FullScreen,
    Window,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Region, Kind::FullScreen, Kind::Window];

    /// Hotkey action name, also the settings value of `print_screen_action`.
    pub fn action(self) -> &'static str {
        match self {
            Kind::Region => "region",
            Kind::FullScreen => "fullscreen",
            Kind::Window => "window",
        }
    }

    pub fn from_action(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.action() == s)
    }
}

/// Where auto-saved screenshots go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Desktop,
    /// `Pictures\Screenshots`.
    Screenshots,
    Custom(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub region: bool,
    pub region_hotkey: Hotkey,
    pub magnifier: bool,
    pub fullscreen: bool,
    pub fullscreen_hotkey: Hotkey,
    pub scope: Scope,
    pub window: bool,
    pub window_hotkey: Hotkey,
    pub print_screen: bool,
    pub print_screen_action: Kind,
    pub auto_save: bool,
    pub location: Location,
    pub pattern: String,
    pub format: ImageFormat,
    pub jpeg_quality: u8,
    pub copy: bool,
    pub paste_as_file: bool,
    pub folder_paste: FolderPaste,
    pub sound: bool,
    pub notification: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self::from_settings(&Value::Null)
    }
}

pub fn default_settings() -> Value {
    json!({
        "hotkey": DEFAULT_REGION_HOTKEY,
        "region_enabled": true,
        "magnifier": true,
        "fullscreen_enabled": true,
        "hotkey_fullscreen": DEFAULT_FULLSCREEN_HOTKEY,
        "fullscreen_scope": "cursor_monitor",
        "window_enabled": true,
        "hotkey_window": DEFAULT_WINDOW_HOTKEY,
        "print_screen": false,
        "print_screen_action": "region",
        "auto_save": true,
        "save_location": "desktop",
        "custom_folder": "",
        "file_name_pattern": DEFAULT_PATTERN,
        "format": "png",
        "jpeg_quality": DEFAULT_JPEG_QUALITY,
        "copy_to_clipboard": true,
        "paste_as_file": true,
        "paste_folder_format": "ask",
        "sound": false,
        "notification": true
    })
}

fn hotkey(s: &Value, key: &str, default: &str) -> Hotkey {
    s.get(key)
        .and_then(Value::as_str)
        .and_then(|v| v.parse().ok())
        .or_else(|| default.parse().ok())
        // The defaults are valid; this only satisfies the type.
        .unwrap_or(Hotkey::new(Modifiers::META, Key::PrintScreen))
}

pub fn parse_format(s: Option<&str>) -> Option<ImageFormat> {
    match s?.to_ascii_lowercase().as_str() {
        "png" => Some(ImageFormat::Png),
        "jpeg" | "jpg" => Some(ImageFormat::Jpeg),
        _ => None,
    }
}

pub fn format_name(f: ImageFormat) -> &'static str {
    match f {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpeg",
    }
}

impl Config {
    pub fn from_settings(s: &Value) -> Self {
        let b = |k: &str, d: bool| s.get(k).and_then(Value::as_bool).unwrap_or(d);
        let text = |k: &str| s.get(k).and_then(Value::as_str);
        let custom = text("custom_folder").map(str::trim).unwrap_or("");
        let location = match text("save_location") {
            Some("screenshots" | "pictures") => Location::Screenshots,
            Some("custom") if Path::new(custom).is_absolute() => {
                Location::Custom(PathBuf::from(custom))
            }
            _ => Location::Desktop,
        };
        let pattern = text("file_name_pattern")
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .unwrap_or(DEFAULT_PATTERN)
            .to_owned();
        let jpeg_quality = s
            .get("jpeg_quality")
            .and_then(Value::as_u64)
            .map_or(DEFAULT_JPEG_QUALITY, |q| {
                q.clamp(JPEG_QUALITY_RANGE.0.into(), JPEG_QUALITY_RANGE.1.into()) as u8
            });
        let folder_paste = match text("paste_folder_format") {
            Some("png") => FolderPaste::Always(ImageFormat::Png),
            Some("jpeg" | "jpg") => FolderPaste::Always(ImageFormat::Jpeg),
            _ => FolderPaste::Ask,
        };
        Self {
            region: b("region_enabled", true),
            region_hotkey: hotkey(s, "hotkey", DEFAULT_REGION_HOTKEY),
            magnifier: b("magnifier", true),
            fullscreen: b("fullscreen_enabled", true),
            fullscreen_hotkey: hotkey(s, "hotkey_fullscreen", DEFAULT_FULLSCREEN_HOTKEY),
            scope: match text("fullscreen_scope") {
                Some("all_monitors") => Scope::AllMonitors,
                _ => Scope::CursorMonitor,
            },
            window: b("window_enabled", true),
            window_hotkey: hotkey(s, "hotkey_window", DEFAULT_WINDOW_HOTKEY),
            print_screen: b("print_screen", false),
            print_screen_action: text("print_screen_action")
                .and_then(Kind::from_action)
                .unwrap_or(Kind::Region),
            auto_save: b("auto_save", true),
            location,
            pattern,
            format: parse_format(text("format")).unwrap_or(ImageFormat::Png),
            jpeg_quality,
            copy: b("copy_to_clipboard", true),
            paste_as_file: b("paste_as_file", true),
            folder_paste,
            sound: b("sound", false),
            notification: b("notification", true),
        }
    }

    /// Hotkeys wanted, as `(action, hotkey)`. Each capture has its own
    /// switch; PrintScreen (no modifier) is an extra, optional key.
    pub fn bindings(&self) -> Vec<(Kind, Hotkey)> {
        let mut out = Vec::new();
        for (on, kind, hk) in [
            (self.region, Kind::Region, self.region_hotkey),
            (self.fullscreen, Kind::FullScreen, self.fullscreen_hotkey),
            (self.window, Kind::Window, self.window_hotkey),
        ] {
            if on {
                out.push((kind, hk));
            }
        }
        if self.print_screen {
            out.push((
                self.print_screen_action,
                Hotkey::new(Modifiers::NONE, Key::PrintScreen),
            ));
        }
        out
    }

    /// Nothing would happen after a capture.
    pub fn has_output(&self) -> bool {
        self.auto_save || self.copy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let c = Config::from_settings(&default_settings());
        assert_eq!(c, Config::default());
        assert!(c.region && c.fullscreen && c.window && c.magnifier);
        assert!(!c.print_screen && !c.sound);
        assert!(c.auto_save && c.copy && c.paste_as_file && c.notification);
        assert_eq!(c.location, Location::Desktop);
        assert_eq!(c.format, ImageFormat::Png);
        assert_eq!(c.folder_paste, FolderPaste::Ask);
        assert_eq!(c.scope, Scope::CursorMonitor);
        assert_eq!(c.region_hotkey.to_string(), DEFAULT_REGION_HOTKEY);
    }

    #[test]
    fn fallbacks_and_clamping() {
        let c = Config::from_settings(&json!({
            "hotkey": "nonsense",
            "jpeg_quality": 500,
            "format": "gif",
            "save_location": "custom",
            "custom_folder": "relative\\dir",
            "file_name_pattern": "   ",
            "paste_folder_format": "webp",
            "fullscreen_scope": "all_monitors",
            "print_screen_action": "bogus"
        }));
        assert_eq!(c.region_hotkey.to_string(), DEFAULT_REGION_HOTKEY);
        assert_eq!(c.jpeg_quality, 100);
        assert_eq!(c.format, ImageFormat::Png);
        assert_eq!(c.location, Location::Desktop, "relative custom folder");
        assert_eq!(c.pattern, DEFAULT_PATTERN);
        assert_eq!(c.folder_paste, FolderPaste::Ask);
        assert_eq!(c.scope, Scope::AllMonitors);
        assert_eq!(c.print_screen_action, Kind::Region);
        let c = Config::from_settings(&json!({"jpeg_quality": 1}));
        assert_eq!(c.jpeg_quality, 10);
    }

    #[test]
    fn locations() {
        let c = Config::from_settings(&json!({"save_location": "screenshots"}));
        assert_eq!(c.location, Location::Screenshots);
        let abs = if cfg!(windows) {
            r"D:\Shots"
        } else {
            "/home/me/shots"
        };
        let c = Config::from_settings(&json!({"save_location": "custom", "custom_folder": abs}));
        assert_eq!(c.location, Location::Custom(PathBuf::from(abs)));
    }

    #[test]
    fn bindings_follow_the_switches() {
        let mut s = default_settings();
        let c = Config::from_settings(&s);
        let actions: Vec<_> = c.bindings().iter().map(|(k, _)| k.action()).collect();
        assert_eq!(actions, ["region", "fullscreen", "window"]);
        s["fullscreen_enabled"] = json!(false);
        s["print_screen"] = json!(true);
        s["print_screen_action"] = json!("window");
        let b = Config::from_settings(&s).bindings();
        assert_eq!(b.len(), 3);
        assert_eq!(b[2].0, Kind::Window);
        assert_eq!(b[2].1.to_string(), "PrintScreen");
        assert!(b[2].1.modifiers.is_empty());
    }

    #[test]
    fn folder_paste_values() {
        for (v, want) in [
            ("png", FolderPaste::Always(ImageFormat::Png)),
            ("jpeg", FolderPaste::Always(ImageFormat::Jpeg)),
            ("ask", FolderPaste::Ask),
        ] {
            let c = Config::from_settings(&json!({ "paste_folder_format": v }));
            assert_eq!(c.folder_paste, want);
        }
        assert_eq!(format_name(ImageFormat::Jpeg), "jpeg");
        assert_eq!(parse_format(Some("JPG")), Some(ImageFormat::Jpeg));
    }
}
