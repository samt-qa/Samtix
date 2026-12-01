//! Snippets module: saved texts (an e-mail address, a signature, an
//! address...) typed into the focused app with a shortcut.
//!
//! - Each snippet has its own switch and an optional shortcut of its own
//!   (hotkey action `snippet:<id>`).
//! - The snippet picker (`Win+Shift+Q`, own switch) shows a small menu of all
//!   enabled snippets at the cursor.
//! - `{date}` and `{time}` are replaced when the snippet is inserted.
//! - Short single-line texts are typed key by key; longer ones are pasted
//!   through the clipboard, which is restored afterwards (configurable).
//!
//! Nothing runs while idle: a disabled snippet or picker registers no
//! hotkey, and each insertion runs on a short-lived worker thread. The logic
//! is in `samtix_text_core::snippets`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use samtix_core::hotkey::Hotkey;
use samtix_core::i18n::{Direction, Localizer};
use samtix_core::module::{HotkeyBinding, Module, ModuleContext, ModuleError, Os, Result};
use samtix_core::settings::SettingsStore;
use samtix_platform::text_io::{self, ClipboardBackup, PASTE_SETTLE, RELEASE_TIMEOUT};
use samtix_platform::{Menu, MenuId};
use samtix_text_core::config::{DEFAULT_PICKER_HOTKEY, SnippetsConfig};
use samtix_text_core::menu_label;
use samtix_text_core::snippets::{self, ACTION_PREFIX, DateTime, InsertMethod, Snippet};
use serde_json::Value;

pub const ID: &str = "snippets";
pub const ACTION_PICKER: &str = "picker";

/// Hotkeys for these settings: the picker (when on and not empty) and every
/// enabled snippet with a valid shortcut of its own. A shortcut used twice is
/// bound once, to the first owner.
pub fn bindings(config: &SnippetsConfig) -> Vec<HotkeyBinding> {
    let mut out: Vec<HotkeyBinding> = Vec::new();
    let mut push = |action: String, hotkey: Hotkey| {
        if out.iter().any(|b| b.hotkey == hotkey) {
            tracing::warn!(module = ID, %hotkey, "shortcut used twice; keeping the first");
        } else {
            out.push(HotkeyBinding::new(action, hotkey));
        }
    };
    if config.picker_active()
        && let Some(hk) = config
            .picker_hotkey
            .parse()
            .ok()
            .or_else(|| DEFAULT_PICKER_HOTKEY.parse().ok())
    {
        push(ACTION_PICKER.to_owned(), hk);
    }
    for s in config.usable() {
        if let Some(hk) = s.hotkey.as_deref().and_then(|h| h.parse().ok()) {
            push(s.action(), hk);
        }
    }
    out
}

/// The picker menu: item `n` (1-based) is the `n`-th usable snippet.
pub fn picker_menu(config: &SnippetsConfig) -> Menu {
    config.usable().enumerate().fold(Menu::new(), |m, (i, s)| {
        m.action(MenuId(i as u32 + 1), menu_label(i, &s.label()))
    })
}

fn now() -> DateTime {
    let t = text_io::local_time();
    DateTime {
        year: t.year,
        month: t.month,
        day: t.day,
        hour: t.hour,
        minute: t.minute,
    }
}

/// Type or paste `snippet` into the focused app.
fn insert(snippet: &Snippet, method: InsertMethod) {
    let text = snippets::expand(&snippet.text, now());
    if method.types(&text) {
        if let Err(e) = text_io::type_text(&text) {
            tracing::warn!(module = ID, "cannot type the snippet: {e}");
        }
    } else {
        let backup = ClipboardBackup::save().ok();
        match text_io::paste_text(&text) {
            Ok(seq) => {
                std::thread::sleep(PASTE_SETTLE);
                if let Some(b) = backup
                    && let Err(e) = b.restore(Some(seq))
                {
                    tracing::warn!(module = ID, "cannot restore the clipboard: {e}");
                }
            }
            Err(e) => tracing::warn!(module = ID, "cannot paste the snippet: {e}"),
        }
    }
    tracing::info!(module = ID, id = %snippet.id, chars = text.chars().count(), "inserted");
}

#[derive(Debug, Clone)]
struct State {
    config: SnippetsConfig,
    config_dir: std::path::PathBuf,
    language: String,
}

#[derive(Debug, Default)]
pub struct Snippets {
    state: Option<State>,
    busy: Arc<AtomicBool>,
}

impl Snippets {
    pub fn new() -> Self {
        Self::default()
    }

    fn spawn(&self, job: impl FnOnce() + Send + 'static) -> Result<()> {
        if self.busy.swap(true, Ordering::AcqRel) {
            tracing::debug!(module = ID, "still busy; activation ignored");
            return Ok(());
        }
        let busy = Arc::clone(&self.busy);
        std::thread::Builder::new()
            .name("samtix-snippets".into())
            .spawn(move || {
                job();
                busy.store(false, Ordering::Release);
            })
            .map(|_| ())
            .map_err(|e| {
                self.busy.store(false, Ordering::Release);
                ModuleError::Other(format!("cannot start worker: {e}"))
            })
    }
}

impl Module for Snippets {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        SnippetsConfig::default_settings()
    }

    fn enable(&mut self, ctx: &ModuleContext, settings: &Value) -> Result<()> {
        self.state = Some(State {
            config: SnippetsConfig::from_settings(settings),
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
            state.config = SnippetsConfig::from_settings(settings);
        }
        Ok(())
    }

    fn on_hotkey(&mut self, action: &str) -> Result<()> {
        let Some(state) = self.state.clone() else {
            return Ok(());
        };
        if action == ACTION_PICKER {
            if !state.config.picker_active() {
                return Ok(());
            }
            return self.spawn(move || {
                text_io::wait_for_modifiers_released(RELEASE_TIMEOUT);
                let lang = SettingsStore::new(&state.config_dir)
                    .load_general()
                    .map(|g| g.language)
                    .unwrap_or(state.language);
                let rtl = Localizer::new(&lang).direction() == Direction::Rtl;
                let usable: Vec<&Snippet> = state.config.usable().collect();
                let chosen = text_io::popup_menu(&picker_menu(&state.config), rtl);
                if let Some(s) =
                    chosen.and_then(|MenuId(n)| usable.get((n as usize).checked_sub(1)?))
                {
                    insert(s, state.config.insert_method);
                }
            });
        }
        if let Some(id) = action.strip_prefix(ACTION_PREFIX) {
            let Some(snippet) = state.config.find(id).cloned() else {
                return Ok(());
            };
            let method = state.config.insert_method;
            return self.spawn(move || {
                text_io::wait_for_modifiers_released(RELEASE_TIMEOUT);
                insert(&snippet, method);
            });
        }
        Err(ModuleError::Other(format!("unknown action `{action}`")))
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        bindings(&SnippetsConfig::from_settings(settings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use samtix_platform::MenuItem;
    use serde_json::json;

    fn actions(s: &Value) -> Vec<(String, String)> {
        Snippets::new()
            .hotkeys(s)
            .into_iter()
            .map(|b| (b.action.into_owned(), b.hotkey.to_string()))
            .collect()
    }

    #[test]
    fn nothing_registered_by_default() {
        // No snippets yet: the picker has nothing to show, so no hotkey.
        let m = Snippets::new();
        assert!(actions(&m.default_settings()).is_empty());
    }

    #[test]
    fn picker_and_own_hotkeys() {
        let s = json!({
            "snippets": [
                {"id": "mail", "name": "E-mail", "text": "me@example.com", "hotkey": "Ctrl+Alt+M"},
                {"id": "sig", "name": "Signature", "text": "Regards", "hotkey": ""},
                {"id": "off", "name": "Off", "text": "x", "hotkey": "Ctrl+Alt+O", "enabled": false},
                {"id": "bad", "name": "Bad", "text": "x", "hotkey": "Nope+Q"},
                {"id": "dup", "name": "Dup", "text": "x", "hotkey": "ctrl+alt+m"}
            ]
        });
        assert_eq!(
            actions(&s),
            [
                ("picker".to_owned(), "Win+Shift+Q".to_owned()),
                ("snippet:mail".to_owned(), "Ctrl+Alt+M".to_owned()),
            ]
        );
        let mut s2 = s.clone();
        s2["picker"] = json!(false);
        assert_eq!(
            actions(&s2),
            [("snippet:mail".to_owned(), "Ctrl+Alt+M".to_owned())]
        );
    }

    #[test]
    fn picker_lists_usable_snippets() {
        let c = SnippetsConfig::from_settings(&json!({
            "snippets": [
                {"id": "a", "name": "Tom & Jerry", "text": "x"},
                {"id": "b", "name": "Off", "text": "y", "enabled": false},
                {"id": "c", "name": "", "text": "Kind regards"}
            ]
        }));
        let labels: Vec<String> = picker_menu(&c)
            .items
            .iter()
            .filter_map(|i| match i {
                MenuItem::Action { id, label, .. } => Some(format!("{}:{label}", id.0)),
                _ => None,
            })
            .collect();
        assert_eq!(labels, ["1:&1 Tom && Jerry", "2:&2 Kind regards"]);
    }

    #[test]
    fn unknown_or_disabled_actions() {
        let mut m = Snippets::new();
        assert!(m.on_hotkey("picker").is_ok(), "not enabled yet: ignored");
        let ctx = ModuleContext {
            config_dir: std::env::temp_dir(),
            language: "en".into(),
        };
        m.enable(&ctx, &m.default_settings()).expect("enable");
        assert!(m.on_hotkey("snippet:missing").is_ok());
        assert!(m.on_hotkey("picker").is_ok(), "empty picker: ignored");
        assert!(m.on_hotkey("bogus").is_err());
        assert!(!m.busy.load(Ordering::Acquire));
    }

    /// End to end on a window of our own (never the user's apps): types a
    /// short snippet with `{date}`, pastes a multi-line one, and checks that
    /// the user's clipboard text is the same afterwards.
    /// `cargo test -p samtix-module-snippets -- --ignored --nocapture live`
    #[cfg(windows)]
    #[test]
    #[ignore = "types into a test window on the interactive desktop"]
    fn live_snippets() {
        use samtix_platform::text_io::{TestEditWindow, clipboard_text};

        let clipboard_before = clipboard_text().ok().flatten();
        let win = TestEditWindow::open("").expect("window");
        let snippet = |text: &str| Snippet {
            id: "t".into(),
            name: "Test".into(),
            text: text.into(),
            hotkey: None,
            enabled: true,
        };

        // 1. Typed key by key, with the date filled in.
        assert!(win.activate(), "test window must be in front");
        insert(&snippet("Today is {date}."), InsertMethod::Auto);
        std::thread::sleep(std::time::Duration::from_millis(200));
        let t = text_io::local_time();
        let date = format!("{:04}-{:02}-{:02}", t.year, t.month, t.day);
        assert_eq!(win.text(), format!("Today is {date}."));

        // 2. Several lines: pasted through the clipboard.
        win.set_text("");
        assert!(win.activate());
        insert(&snippet("Kind regards,\r\nSamtix"), InsertMethod::Auto);
        assert_eq!(win.text(), "Kind regards,\r\nSamtix");

        assert_eq!(
            clipboard_text().ok().flatten(),
            clipboard_before,
            "the user's clipboard is given back"
        );
        println!("LIVE snippets: typed and pasted OK");
    }
}
