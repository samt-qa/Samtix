//! Recipes module: the user's own chains of Samtix tools, each on a shortcut
//! of its own (hotkey action `recipe:<id>`). For example "pick a color →
//! HSL → paste", "selection → trim → UPPERCASE → paste", or "screenshot of
//! a region → save as JPEG → copy".
//!
//! The chain model and its type checking are in [`model`]. Running a recipe:
//!
//! - Screen steps (color picker, region overlay, captures, saving and copying
//!   images) run on the runner's UI thread: the overlays live in its message
//!   loop and hand their result back through a callback there.
//! - As soon as the value is text (or a color), the rest of the chain moves
//!   to a short-lived worker thread: copying the selection, pasting and
//!   typing wait on other programs and must not block the UI thread.
//!
//! Each recipe has its own switch; a disabled one, or one whose steps do not
//! fit together, registers nothing. One recipe runs at a time.

pub mod model;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use samtix_color_core::Rgb;
use samtix_color_core::format::format_builtin;
use samtix_core::hotkey::Hotkey;
use samtix_core::i18n::{Direction, Localizer};
use samtix_core::ipc::IpcMessage;
use samtix_core::module::{HotkeyBinding, Module, ModuleContext, ModuleError, Os, Result};
use samtix_core::settings::SettingsStore;
use samtix_module_screenshot::config::Location;
use samtix_module_screenshot::{encode, naming, save_dir};
use samtix_platform::picker::{self, PickerLabel, PickerOptions, PickerOutcome};
use samtix_platform::screenshot::{
    self as shot, AskText, ClipboardImage, FolderPaste, Image, ImageFormat, RegionOptions, Scope,
};
use samtix_platform::text_io::{
    self, COPY_TIMEOUT, ClipboardBackup, PASTE_SETTLE, RELEASE_TIMEOUT,
};
use samtix_text_core::layout;
use serde_json::Value;

use crate::model::{ACTION_PREFIX, Recipe, RecipesConfig, Step, apply_text, color_text};

pub const ID: &str = "recipes";
/// JPEG quality of images saved by a recipe.
const JPEG_QUALITY: u8 = 90;
/// Longest text shown in a notification.
const NOTIFY_CHARS: usize = 160;

/// Hotkeys for these settings: every usable recipe with a valid shortcut. A
/// shortcut used twice is bound once, to the first recipe.
pub fn bindings(config: &RecipesConfig) -> Vec<HotkeyBinding> {
    let mut out: Vec<HotkeyBinding> = Vec::new();
    for r in config.usable() {
        let Some(hk) = r.hotkey.as_deref().and_then(|h| h.parse::<Hotkey>().ok()) else {
            continue;
        };
        if out.iter().any(|b| b.hotkey == hk) {
            tracing::warn!(module = ID, hotkey = %hk, "shortcut used twice; keeping the first");
        } else {
            out.push(HotkeyBinding::new(r.action(), hk));
        }
    }
    out
}

/// Clears the busy flag when the run ends, however it ends.
struct Busy(Arc<AtomicBool>);

impl Drop for Busy {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// One run of a recipe.
struct Run {
    recipe: Recipe,
    language: String,
    _busy: Busy,
}

impl Run {
    fn loc(&self) -> Localizer {
        Localizer::new(&self.language)
    }

    fn rtl(&self) -> bool {
        self.loc().direction() == Direction::Rtl
    }

    /// A tray notification titled with the recipe name.
    fn notify(&self, body: String) {
        let title = if self.recipe.name.is_empty() {
            self.loc().t("module-recipes")
        } else {
            self.recipe.name.clone()
        };
        let msg = IpcMessage::Notify { title, body };
        // Through the runner's own pipe, from a thread of its own so the UI
        // thread (which serves the pipe) is never waiting on itself.
        let _ = std::thread::Builder::new()
            .name("samtix-recipe-notify".into())
            .spawn(move || {
                if let Err(e) = samtix_platform::ipc::send(&msg) {
                    tracing::warn!(module = ID, "cannot notify: {e}");
                }
            });
    }

    fn stopped(&self, step: usize, reason: &str) {
        tracing::warn!(module = ID, id = %self.recipe.id, step, "recipe stopped: {reason}");
        let n = (step + 1).to_string();
        self.notify(self.loc().t_args("rc-stopped", &[("step", n.as_str())]));
    }
}

/// A value on the UI thread.
enum UiValue {
    Color(Rgb),
    Image(Rc<Image>),
}

/// A value on the worker thread.
#[derive(Debug, Clone)]
enum TextValue {
    Text(String),
    Color(Rgb),
}

impl TextValue {
    fn text(&self) -> String {
        match self {
            Self::Text(t) => t.clone(),
            Self::Color(c) => color_text(*c),
        }
    }
}

fn platform(e: impl std::fmt::Display) -> ModuleError {
    ModuleError::Other(e.to_string())
}

/// Start the run on the UI thread: the first step decides where it goes.
fn start(run: Run) -> Result<()> {
    let Some(first) = run.recipe.steps.first().cloned() else {
        return Ok(());
    };
    match first {
        Step::Selection | Step::Clipboard => spawn_text(run, 0, None),
        Step::PickColor => {
            let rtl = run.rtl();
            picker::start(PickerOptions {
                label: Box::new(|c| PickerLabel {
                    value: Rgb::from_u32(c).to_hex(),
                    name: None,
                }),
                on_finish: Box::new(move |outcome| match outcome {
                    PickerOutcome::Picked(c) => {
                        continue_ui(run, 1, UiValue::Color(Rgb::from_u32(c)))
                    }
                    PickerOutcome::Cancelled => tracing::debug!(module = ID, "pick cancelled"),
                }),
                rtl,
            })
            .map_err(platform)
        }
        Step::ScreenRegion => {
            let loc = run.loc();
            let rtl = run.rtl();
            shot::start_region(RegionOptions {
                magnifier: true,
                rtl,
                hint: loc.t("ss-region-hint"),
                on_finish: Box::new(move |image| match image {
                    Some(i) => continue_ui(run, 1, UiValue::Image(Rc::new(i))),
                    None => tracing::debug!(module = ID, "region cancelled"),
                }),
            })
            .map_err(platform)
        }
        Step::ScreenFull => {
            let image = shot::capture_screen(Scope::CursorMonitor).map_err(platform)?;
            continue_ui(run, 1, UiValue::Image(Rc::new(image)));
            Ok(())
        }
        Step::ScreenWindow => {
            let image = shot::capture_active_window().map_err(platform)?;
            continue_ui(run, 1, UiValue::Image(Rc::new(image)));
            Ok(())
        }
        _ => Ok(()),
    }
}

fn stem() -> String {
    let t = shot::local_time().unwrap_or_else(|| naming::from_unix(0));
    naming::render("Samtix {date} {time}", &t)
}

fn save_image(image: &Image, folder: &str, jpeg: bool) -> std::result::Result<PathBuf, String> {
    let dir = if folder.is_empty() {
        save_dir(&Location::Screenshots).ok_or("no folder to save to")?
    } else {
        PathBuf::from(folder)
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let format = if jpeg {
        ImageFormat::Jpeg
    } else {
        ImageFormat::Png
    };
    let path = naming::unique_path(&dir, &stem(), format.extension(), Path::exists);
    let bytes = encode::encode(image, format, JPEG_QUALITY).map_err(|e| e.to_string())?;
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

fn copy_image(
    run: &Run,
    image: &Rc<Image>,
    saved: Option<PathBuf>,
) -> std::result::Result<(), String> {
    let loc = run.loc();
    let clip = ClipboardImage {
        image: Rc::clone(image),
        encode: Box::new(|img, fmt| {
            encode::encode(img, fmt, JPEG_QUALITY)
                .map_err(|e| tracing::error!(module = ID, "encode failed: {e}"))
                .ok()
        }),
        file_stem: stem(),
        default_format: ImageFormat::Png,
        offer_file: true,
        folder_paste: FolderPaste::Ask,
        saved,
        ask: AskText {
            title: loc.t("ss-ask-title"),
            body: loc.t("ss-ask-body"),
            png: loc.t("ss-ask-png"),
            jpeg: loc.t("ss-ask-jpeg"),
            remember: loc.t("ss-ask-remember"),
        },
        rtl: run.rtl(),
        on_remember: Box::new(|_| {}),
    };
    shot::set_clipboard(clip).map_err(|e| e.to_string())
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Run steps from `index` on the UI thread while the value is an image;
/// hand anything textual to a worker.
fn continue_ui(run: Run, index: usize, value: UiValue) {
    let image = match value {
        UiValue::Color(c) => {
            if let Err(e) = spawn_text(run, index, Some(TextValue::Color(c))) {
                tracing::warn!(module = ID, "{e}");
            }
            return;
        }
        UiValue::Image(i) => i,
    };
    let mut saved: Option<PathBuf> = None;
    let mut copied = false;
    let steps = run.recipe.steps.clone();
    for (i, step) in steps.iter().enumerate().skip(index) {
        match step {
            Step::SaveImage { folder, jpeg } => match save_image(&image, folder, *jpeg) {
                Ok(p) => {
                    tracing::info!(module = ID, path = %p.display(), "image saved");
                    saved = Some(p);
                }
                Err(e) => return run.stopped(i, &e),
            },
            Step::CopyImage => match copy_image(&run, &image, saved.clone()) {
                Ok(()) => copied = true,
                Err(e) => return run.stopped(i, &e),
            },
            Step::Notify => {
                let loc = run.loc();
                let body = match (&saved, copied) {
                    (Some(p), _) => {
                        let f = file_name(p);
                        loc.t_args("rc-image-saved", &[("file", f.as_str())])
                    }
                    (None, true) => loc.t("rc-image-copied"),
                    (None, false) => loc.t("rc-image-ready"),
                };
                run.notify(body);
            }
            // `model::check` allows nothing else after an image.
            _ => return run.stopped(i, "step does not take an image"),
        }
    }
}

fn spawn_text(run: Run, index: usize, value: Option<TextValue>) -> Result<()> {
    std::thread::Builder::new()
        .name("samtix-recipe".into())
        .spawn(move || run_text(&run, index, value))
        .map(|_| ())
        .map_err(|e| ModuleError::Other(format!("cannot start worker: {e}")))
}

fn restore(backup: Option<ClipboardBackup>, ours: Option<u32>) {
    if let Some(b) = backup
        && let Err(e) = b.restore(ours)
    {
        tracing::warn!(module = ID, "cannot restore the clipboard: {e}");
    }
}

/// The worker part. `value` is `None` when the chain starts here with a
/// text source.
fn run_text(run: &Run, index: usize, value: Option<TextValue>) {
    text_io::wait_for_modifiers_released(RELEASE_TIMEOUT);
    let steps = &run.recipe.steps;
    // The user's clipboard, saved before Samtix uses it and given back at
    // the end unless a "copy" step put something there on purpose.
    let mut backup: Option<ClipboardBackup> = None;
    let (mut value, start) = match value {
        Some(v) => (v, index),
        None => {
            let text = match steps.first() {
                Some(Step::Selection) => {
                    backup = ClipboardBackup::save().ok();
                    text_io::copy_selection(COPY_TIMEOUT).ok().flatten()
                }
                Some(Step::Clipboard) => text_io::clipboard_text().ok().flatten(),
                _ => None,
            };
            match text.filter(|t| !t.is_empty()) {
                Some(t) => (TextValue::Text(t), 1),
                None => {
                    tracing::debug!(module = ID, "no text to work on");
                    restore(backup, None);
                    return;
                }
            }
        }
    };

    for (i, step) in steps.iter().enumerate().skip(start) {
        match step {
            Step::Transform(_) | Step::Replace { .. } | Step::Template(_) => {
                match apply_text(step, &value.text()) {
                    Ok(t) => value = TextValue::Text(t),
                    Err(e) => {
                        restore(backup, None);
                        return run.stopped(i, &e);
                    }
                }
            }
            Step::FixLayout => {
                let text = value.text();
                let layouts = samtix_module_text_tools::layouts_from(text_io::installed_layouts());
                if let Some(fixed) = layout::fix(&text, &layouts, text_io::foreground_layout()) {
                    value = TextValue::Text(fixed.text);
                }
            }
            Step::ColorFormat(name) => {
                let TextValue::Color(c) = value else {
                    restore(backup, None);
                    return run.stopped(i, "not a color");
                };
                match format_builtin(c, name) {
                    Some(t) => value = TextValue::Text(t),
                    None => {
                        restore(backup, None);
                        return run.stopped(i, "unknown color format");
                    }
                }
            }
            Step::Paste => {
                let text = value.text();
                if backup.is_none() {
                    backup = ClipboardBackup::save().ok();
                }
                match text_io::paste_text(&text) {
                    Ok(seq) => {
                        std::thread::sleep(PASTE_SETTLE);
                        restore(backup.take(), Some(seq));
                    }
                    Err(e) => {
                        restore(backup, None);
                        return run.stopped(i, &e.to_string());
                    }
                }
                value = TextValue::Text(text);
            }
            Step::Type => {
                let text = value.text();
                if let Err(e) = text_io::type_text(&text) {
                    restore(backup, None);
                    return run.stopped(i, &e.to_string());
                }
                value = TextValue::Text(text);
            }
            Step::Copy => {
                let text = value.text();
                if let Err(e) = picker::set_clipboard_text(&text) {
                    restore(backup, None);
                    return run.stopped(i, &e.to_string());
                }
                // Copying is the point: do not put the old clipboard back.
                backup = None;
                value = TextValue::Text(text);
            }
            Step::Notify => {
                let text = value.text();
                let mut body: String = text.chars().take(NOTIFY_CHARS).collect();
                if text.chars().count() > NOTIFY_CHARS {
                    body.push('…');
                }
                run.notify(body);
            }
            _ => {
                restore(backup, None);
                return run.stopped(i, "step does not take text");
            }
        }
    }
    restore(backup, None);
    tracing::info!(module = ID, id = %run.recipe.id, steps = steps.len(), "recipe done");
}

#[derive(Debug, Clone)]
struct State {
    config: RecipesConfig,
    config_dir: PathBuf,
    language: String,
}

#[derive(Debug, Default)]
pub struct Recipes {
    state: Option<State>,
    busy: Arc<AtomicBool>,
}

impl Recipes {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Module for Recipes {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        RecipesConfig::default_settings()
    }

    fn enable(&mut self, ctx: &ModuleContext, settings: &Value) -> Result<()> {
        self.state = Some(State {
            config: RecipesConfig::from_settings(settings),
            config_dir: ctx.config_dir.clone(),
            language: ctx.language.clone(),
        });
        Ok(())
    }

    fn disable(&mut self) -> Result<()> {
        self.state = None;
        Ok(())
    }

    fn on_settings_changed(&mut self, settings: &Value) -> Result<()> {
        if let Some(state) = &mut self.state {
            state.config = RecipesConfig::from_settings(settings);
        }
        Ok(())
    }

    fn on_hotkey(&mut self, action: &str) -> Result<()> {
        let Some(id) = action.strip_prefix(ACTION_PREFIX) else {
            return Err(ModuleError::Other(format!("unknown action `{action}`")));
        };
        let Some(state) = &self.state else {
            return Ok(());
        };
        let Some(recipe) = state.config.find(id).cloned() else {
            return Ok(());
        };
        if picker::is_active() || shot::region_active() {
            return Ok(());
        }
        if self.busy.swap(true, Ordering::AcqRel) {
            tracing::debug!(module = ID, "a recipe is still running; ignored");
            return Ok(());
        }
        let language = SettingsStore::new(&state.config_dir)
            .load_general()
            .map(|g| g.language)
            .unwrap_or_else(|_| state.language.clone());
        tracing::info!(module = ID, id = %recipe.id, "recipe started");
        start(Run {
            recipe,
            language,
            _busy: Busy(Arc::clone(&self.busy)),
        })
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        bindings(&RecipesConfig::from_settings(settings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn actions(s: &Value) -> Vec<(String, String)> {
        Recipes::new()
            .hotkeys(s)
            .into_iter()
            .map(|b| (b.action.into_owned(), b.hotkey.to_string()))
            .collect()
    }

    #[test]
    fn nothing_registered_by_default() {
        let m = Recipes::new();
        assert!(actions(&m.default_settings()).is_empty());
    }

    #[test]
    fn only_usable_recipes_with_shortcuts() {
        let chain = json!([{"kind": "clipboard"}, {"kind": "copy"}]);
        let s = json!({
            "recipes": [
                {"id": "a", "hotkey": "Ctrl+Alt+1", "steps": chain},
                {"id": "off", "enabled": false, "hotkey": "Ctrl+Alt+2", "steps": chain},
                {"id": "bad", "hotkey": "Ctrl+Alt+3", "steps": [{"kind": "paste"}]},
                {"id": "nokey", "steps": chain},
                {"id": "dup", "hotkey": "ctrl+alt+1", "steps": chain},
                {"id": "junk", "hotkey": "Nope+1", "steps": chain}
            ]
        });
        assert_eq!(
            actions(&s),
            [("recipe:a".to_owned(), "Ctrl+Alt+1".to_owned())]
        );
    }

    #[test]
    fn unknown_or_idle_actions() {
        let mut m = Recipes::new();
        assert!(m.on_hotkey("recipe:x").is_ok(), "not enabled yet: ignored");
        let ctx = ModuleContext {
            config_dir: std::env::temp_dir(),
            language: "en".into(),
        };
        m.enable(&ctx, &m.default_settings()).expect("enable");
        assert!(m.on_hotkey("recipe:missing").is_ok());
        assert!(m.on_hotkey("bogus").is_err());
        assert!(!m.busy.load(Ordering::Acquire));
    }

    #[test]
    fn images_are_saved_as_png_or_jpeg() {
        let dir = std::env::temp_dir().join(format!("samtix-recipe-save-{}", std::process::id()));
        let image = Image {
            width: 2,
            height: 2,
            bgra: [0x38, 0x15, 0x8A, 0xFF].repeat(4),
        };
        let folder = dir.to_string_lossy().into_owned();
        let png = save_image(&image, &folder, false).expect("png");
        let jpg = save_image(&image, &folder, true).expect("jpeg");
        let again = save_image(&image, &folder, false).expect("png again");
        let bytes = |p: &Path| std::fs::read(p).unwrap_or_default();
        assert!(bytes(&png).starts_with(b"\x89PNG"));
        assert!(bytes(&jpg).starts_with(&[0xFF, 0xD8]));
        assert_ne!(png, again, "never overwrites");
        assert_eq!(png.parent(), Some(dir.as_path()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn busy_clears_when_a_run_ends() {
        let flag = Arc::new(AtomicBool::new(true));
        drop(Busy(Arc::clone(&flag)));
        assert!(!flag.load(Ordering::Acquire));
    }

    /// End to end on a test window of our own (never the user's apps):
    /// selection → trim → UPPERCASE → template → paste, and the user's
    /// clipboard comes back.
    /// `cargo test -p samtix-module-recipes -- --ignored --nocapture live`
    #[cfg(windows)]
    #[test]
    #[ignore = "types into a test window on the interactive desktop"]
    fn live_recipe_text_chain() {
        use samtix_platform::text_io::TestEditWindow;

        let clipboard_before = text_io::clipboard_text().ok().flatten();
        let win = TestEditWindow::open("  hello recipe  ").expect("window");
        assert!(win.activate(), "test window must be in front");
        win.select(0, None);
        let config = RecipesConfig::from_settings(&json!({
            "recipes": [{
                "id": "t",
                "steps": [
                    {"kind": "selection"},
                    {"kind": "transform", "transform": "trim_spaces"},
                    {"kind": "transform", "transform": "upper"},
                    {"kind": "template", "template": "[{text}]"},
                    {"kind": "paste"}
                ]
            }]
        }));
        let recipe = config.find("t").cloned().expect("usable");
        let run = Run {
            recipe,
            language: "en".into(),
            _busy: Busy(Arc::new(AtomicBool::new(true))),
        };
        run_text(&run, 0, None);
        assert_eq!(win.text(), "[HELLO RECIPE]");
        assert_eq!(
            text_io::clipboard_text().ok().flatten(),
            clipboard_before,
            "the user's clipboard is given back"
        );
        println!("LIVE recipes: selection chain OK");
    }
}
