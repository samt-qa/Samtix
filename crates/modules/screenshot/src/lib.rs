//! Screenshot module ("لقطة الشاشة"): capture a region, the screen or the
//! active window, then save it, copy it, or both.
//!
//! - Region: the screen freezes under a dimmed overlay on every monitor; drag
//!   a rectangle (its size in pixels is shown), Esc or right click cancels.
//! - Full screen: the monitor under the cursor, or all monitors.
//! - Active window: its visible frame (`DWMWA_EXTENDED_FRAME_BOUNDS`).
//! - After a capture, each step has its own switch: save to a folder (PNG or
//!   JPEG, file name pattern with date and time), copy to the clipboard, a
//!   shutter sound, a toast with "Open folder".
//! - Paste anywhere: the clipboard offers `PNG` and `CF_DIB` for programs,
//!   and a file (`CF_HDROP`) so pasting into an Explorer folder or on the
//!   desktop creates an image file, PNG or JPEG as the user chooses.
//!
//! Policy lives here (settings, naming, encoding); the Win32 side is
//! `samtix_platform::screenshot`. Nothing runs while idle: the overlay,
//! clipboard owner, dialog and toast exist only while needed.

pub mod config;
pub mod encode;
pub mod naming;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use samtix_core::i18n::{Direction, Localizer};
use samtix_core::module::{HotkeyBinding, Module, ModuleContext, ModuleError, Os, Result};
use samtix_core::settings::{MODULE_VERSION, SettingsStore};
use samtix_platform::screenshot::{
    self as shot, AskText, ClipboardImage, Image, ImageFormat, KnownFolder, RegionOptions, Toast,
};
use serde_json::{Value, json};

use config::{Config, Kind, Location};

pub const ID: &str = "screenshot";
/// Files left in the paste folder longer than this are removed at start.
const PASTE_FILE_MAX_AGE: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug)]
struct Shared {
    config: Config,
    config_dir: PathBuf,
    language: String,
}

#[derive(Debug, Default)]
pub struct Screenshot {
    shared: Option<Arc<Mutex<Shared>>>,
}

impl Screenshot {
    pub fn new() -> Self {
        Self::default()
    }

    fn shared(&self) -> Result<&Arc<Mutex<Shared>>> {
        self.shared
            .as_ref()
            .ok_or_else(|| ModuleError::Other("screenshot is not enabled".into()))
    }

    fn capture(&self, kind: Kind) -> Result<()> {
        let shared = Arc::clone(self.shared()?);
        let (config, lang) = snapshot(&shared)?;
        if !config.has_output() {
            tracing::info!(
                module = ID,
                "nothing to do: saving and copying are both off"
            );
            return Ok(());
        }
        let platform = |e: samtix_platform::PlatformError| ModuleError::Other(e.to_string());
        match kind {
            Kind::Region => {
                if shot::region_active() {
                    return Ok(());
                }
                let loc = Localizer::new(&lang);
                shot::start_region(RegionOptions {
                    magnifier: config.magnifier,
                    rtl: loc.direction() == Direction::Rtl,
                    hint: loc.t("ss-region-hint"),
                    on_finish: Box::new(move |image| {
                        if let Some(image) = image {
                            deliver(&shared, image);
                        }
                    }),
                })
                .map_err(platform)
            }
            Kind::FullScreen => {
                let image = shot::capture_screen(config.scope).map_err(platform)?;
                deliver(&shared, image);
                Ok(())
            }
            Kind::Window => {
                let image = shot::capture_active_window().map_err(platform)?;
                deliver(&shared, image);
                Ok(())
            }
        }
    }
}

fn lock(shared: &Mutex<Shared>) -> Result<std::sync::MutexGuard<'_, Shared>> {
    shared
        .lock()
        .map_err(|_| ModuleError::Other("screenshot state poisoned".into()))
}

/// Current config and UI language (general.json is the source of truth for
/// the language, which may have changed since `enable`).
fn snapshot(shared: &Mutex<Shared>) -> Result<(Config, String)> {
    let s = lock(shared)?;
    let lang = SettingsStore::new(&s.config_dir)
        .load_general()
        .ok()
        .map_or_else(|| s.language.clone(), |g| g.language);
    Ok((s.config.clone(), lang))
}

/// The folder screenshots are saved to.
pub fn save_dir(location: &Location) -> Option<PathBuf> {
    match location {
        Location::Custom(p) => Some(p.clone()),
        Location::Desktop => shot::known_folder(KnownFolder::Desktop),
        Location::Screenshots => shot::known_folder(KnownFolder::Screenshots)
            .or_else(|| shot::known_folder(KnownFolder::Pictures).map(|p| p.join("Screenshots"))),
    }
}

fn now() -> shot::LocalTime {
    shot::local_time().unwrap_or_else(|| {
        let secs = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        naming::from_unix(secs)
    })
}

/// Encode and write `image` into `dir` under a free name.
pub fn save(image: &Image, dir: &Path, stem: &str, config: &Config) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let ext = config.format.extension();
    let path = naming::unique_path(dir, stem, ext, Path::exists);
    let bytes = encode::encode(image, config.format, config.jpeg_quality)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// Persist the format chosen with "remember my choice".
fn remember_folder_format(dir: &Path, format: ImageFormat) -> std::result::Result<(), String> {
    let store = SettingsStore::new(dir);
    let mut settings = store
        .load_module(ID, &config::default_settings(), &[])
        .map_err(|e| e.to_string())?;
    settings["paste_folder_format"] = json!(config::format_name(format));
    store
        .save_module(ID, &settings, MODULE_VERSION)
        .map_err(|e| e.to_string())
}

/// What happens after every capture.
fn deliver(shared: &Arc<Mutex<Shared>>, image: Image) {
    let Ok((config, lang)) = snapshot(shared) else {
        return;
    };
    let config_dir = lock(shared)
        .map(|s| s.config_dir.clone())
        .unwrap_or_default();
    let loc = Localizer::new(&lang);
    let rtl = loc.direction() == Direction::Rtl;
    let stem = naming::render(&config.pattern, &now());
    let (width, height) = (image.width, image.height);
    let image = Rc::new(image);
    tracing::info!(module = ID, width, height, "captured");

    let mut saved = None;
    let mut failed = false;
    if config.auto_save {
        match save_dir(&config.location) {
            Some(dir) => match save(&image, &dir, &stem, &config) {
                Ok(p) => {
                    tracing::info!(module = ID, path = %p.display(), "saved");
                    saved = Some(p);
                }
                Err(e) => {
                    tracing::error!(module = ID, "cannot save to {}: {e}", dir.display());
                    failed = true;
                }
            },
            None => {
                tracing::error!(module = ID, "no folder to save to");
                failed = true;
            }
        }
    }

    let mut copied = false;
    if config.copy {
        let quality = config.jpeg_quality;
        let weak_shared = Arc::downgrade(shared);
        let clip = ClipboardImage {
            image: Rc::clone(&image),
            encode: Box::new(move |img, fmt| {
                encode::encode(img, fmt, quality)
                    .map_err(|e| tracing::error!(module = ID, "encode failed: {e}"))
                    .ok()
            }),
            file_stem: stem.clone(),
            default_format: config.format,
            offer_file: config.paste_as_file,
            folder_paste: config.folder_paste,
            saved: saved.clone(),
            ask: AskText {
                title: loc.t("ss-ask-title"),
                body: loc.t("ss-ask-body"),
                png: loc.t("ss-ask-png"),
                jpeg: loc.t("ss-ask-jpeg"),
                remember: loc.t("ss-ask-remember"),
            },
            rtl,
            on_remember: Box::new(move |fmt| {
                if let Some(shared) = weak_shared.upgrade()
                    && let Ok(mut s) = shared.lock()
                {
                    s.config.folder_paste = shot::FolderPaste::Always(fmt);
                }
                if let Err(e) = remember_folder_format(&config_dir, fmt) {
                    tracing::warn!(module = ID, "cannot remember the paste format: {e}");
                }
            }),
        };
        match shot::set_clipboard(clip) {
            Ok(()) => copied = true,
            Err(e) => {
                tracing::error!(module = ID, "cannot copy to the clipboard: {e}");
                failed = true;
            }
        }
    }

    if config.sound && (saved.is_some() || copied) {
        shot::play_shutter();
    }

    if config.notification || failed {
        let size = [("width", width.to_string()), ("height", height.to_string())];
        let size: Vec<(&str, &str)> = size.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let (title, body, body_ltr) = match (&saved, copied) {
            (Some(p), true) => (loc.t("ss-toast-saved-copied"), file_name(p), true),
            (Some(p), false) if failed => (loc.t("ss-toast-saved-not-copied"), file_name(p), true),
            (Some(p), false) => (loc.t("ss-toast-saved"), file_name(p), true),
            (None, true) if failed => (
                loc.t("ss-toast-copied-not-saved"),
                loc.t("ss-toast-failed-body"),
                false,
            ),
            (None, true) => (
                loc.t("ss-toast-copied"),
                loc.t_args("ss-toast-size", &size),
                false,
            ),
            (None, false) => (
                loc.t("ss-toast-failed"),
                loc.t("ss-toast-failed-body"),
                false,
            ),
        };
        let toast = Toast {
            title,
            body,
            body_ltr,
            open_folder: saved.map(|p| (loc.t("ss-toast-open-folder"), p)),
            rtl,
            thumbnail: Some(Rc::clone(&image)),
        };
        if let Err(e) = shot::show_toast(toast) {
            tracing::warn!(module = ID, "toast failed: {e}");
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Remove paste files older than a day (left by an earlier run).
fn clean_paste_dir(dir: &Path, max_age: Duration) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age >= max_age);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

impl Module for Screenshot {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        config::default_settings()
    }

    fn enable(&mut self, ctx: &ModuleContext, settings: &Value) -> Result<()> {
        self.shared = Some(Arc::new(Mutex::new(Shared {
            config: Config::from_settings(settings),
            config_dir: ctx.config_dir.clone(),
            language: ctx.language.clone(),
        })));
        clean_paste_dir(&shot::paste_dir(), PASTE_FILE_MAX_AGE);
        Ok(())
    }

    fn disable(&mut self) -> Result<()> {
        // No window may outlive the module. The clipboard keeps the picture.
        shot::cancel_region();
        shot::release_clipboard();
        shot::close_toast();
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
        match Kind::from_action(action) {
            Some(kind) => self.capture(kind),
            None => Err(ModuleError::Other(format!("unknown action `{action}`"))),
        }
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        Config::from_settings(settings)
            .bindings()
            .into_iter()
            .map(|(kind, hotkey)| HotkeyBinding {
                action: kind.action(),
                hotkey,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(w: u32, h: u32) -> Image {
        Image {
            width: w,
            height: h,
            bgra: [0x38, 0x15, 0x8A, 0xFF].repeat((w * h) as usize),
        }
    }

    #[test]
    fn default_hotkeys() {
        let m = Screenshot::new();
        let hk: Vec<_> = m
            .hotkeys(&m.default_settings())
            .into_iter()
            .map(|b| (b.action, b.hotkey.to_string()))
            .collect();
        assert_eq!(
            hk,
            [
                ("region", "Win+Ctrl+Shift+S".to_owned()),
                ("fullscreen", "Win+Ctrl+Shift+F".to_owned()),
                ("window", "Win+Ctrl+Shift+W".to_owned()),
            ]
        );
    }

    #[test]
    fn switched_off_captures_hold_no_hotkey() {
        let m = Screenshot::new();
        let s =
            json!({"region_enabled": false, "fullscreen_enabled": false, "window_enabled": false});
        assert!(m.hotkeys(&s).is_empty());
    }

    #[test]
    fn save_picks_free_names_and_formats() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut c = Config::default();
        let img = image(8, 6);
        let a = save(&img, dir.path(), "Shot", &c).expect("save");
        let b = save(&img, dir.path(), "Shot", &c).expect("save");
        assert_eq!(a.file_name().and_then(|n| n.to_str()), Some("Shot.png"));
        assert_eq!(b.file_name().and_then(|n| n.to_str()), Some("Shot (2).png"));
        let bytes = std::fs::read(&a).expect("read");
        assert_eq!(&bytes[..4], b"\x89PNG");
        c.format = ImageFormat::Jpeg;
        let j = save(&img, &dir.path().join("sub"), "Shot", &c).expect("save");
        assert!(j.ends_with("sub/Shot.jpg") || j.ends_with("sub\\Shot.jpg"));
        assert_eq!(&std::fs::read(&j).expect("read")[..2], &[0xFF, 0xD8]);
    }

    #[test]
    fn remembering_the_paste_format_updates_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        remember_folder_format(dir.path(), ImageFormat::Jpeg).expect("save");
        let s = SettingsStore::new(dir.path())
            .load_module(ID, &config::default_settings(), &[])
            .expect("load");
        assert_eq!(s["paste_folder_format"], "jpeg");
        assert_eq!(
            s["hotkey"],
            config::DEFAULT_REGION_HOTKEY,
            "other keys kept"
        );
    }

    #[test]
    fn paste_dir_cleanup_keeps_recent_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let f = dir.path().join("a.png");
        std::fs::write(&f, b"x").expect("write");
        clean_paste_dir(dir.path(), Duration::from_secs(3600));
        assert!(f.exists());
        clean_paste_dir(dir.path(), Duration::ZERO);
        assert!(!f.exists());
    }

    #[test]
    fn custom_location_is_used_as_is() {
        let p = if cfg!(windows) {
            r"D:\Shots"
        } else {
            "/tmp/shots"
        };
        assert_eq!(
            save_dir(&Location::Custom(PathBuf::from(p))),
            Some(PathBuf::from(p))
        );
    }

    #[test]
    fn every_runtime_string_is_translated() {
        for lang in ["ar", "en"] {
            let loc = Localizer::new(lang);
            for id in [
                "ss-region-hint",
                "ss-ask-title",
                "ss-ask-body",
                "ss-ask-png",
                "ss-ask-jpeg",
                "ss-ask-remember",
                "ss-toast-saved-copied",
                "ss-toast-saved",
                "ss-toast-copied",
                "ss-toast-size",
                "ss-toast-open-folder",
                "ss-toast-failed",
                "ss-toast-failed-body",
                "ss-toast-saved-not-copied",
                "ss-toast-copied-not-saved",
            ] {
                assert_ne!(loc.t(id), id, "{lang}: missing {id}");
            }
        }
        let ar = Localizer::new("ar");
        assert!(
            ar.t_args("ss-toast-size", &[("width", "10"), ("height", "20")])
                .contains("10")
        );
    }

    /// Idle cost, sampled from outside (see `docs/benchmarks.md`): 20 s
    /// disabled, then 20 s enabled with nothing captured.
    #[test]
    #[ignore = "benchmark; sampled from outside with Get-Process"]
    fn idle_footprint() {
        println!("pid {}", std::process::id());
        std::thread::sleep(Duration::from_secs(20));
        let mut m = Screenshot::new();
        let ctx = ModuleContext {
            config_dir: std::env::temp_dir(),
            language: "ar".into(),
        };
        m.enable(&ctx, &m.default_settings()).expect("enable");
        println!("enabled");
        std::thread::sleep(Duration::from_secs(20));
        m.disable().expect("disable");
    }

    #[test]
    fn disabled_module_cannot_capture() {
        let mut m = Screenshot::new();
        assert!(m.on_hotkey("region").is_err());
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
