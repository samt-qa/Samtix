//! Text Tools module: works on the text selected in any app.
//!
//! - **Keyboard layout fixer** (`Win+Shift+K`): `dukd hgpdk` → `يعني الحين`
//!   and back, for any pair of installed layouts. With nothing selected it
//!   selects back to the start of the line first; afterwards it can switch
//!   the window to the right layout.
//! - **Text actions menu** (`Win+Shift+E`): a small menu at the cursor with
//!   the enabled transforms (remove tashkeel, Arabic-Indic digits, UPPERCASE,
//!   ...); the chosen one replaces the selection.
//!
//! Every sub-feature has its own switch and costs nothing while off: a
//! disabled feature registers no hotkey. Work happens on a short-lived worker
//! thread per activation, so the runner's message loop stays responsive and
//! nothing runs while idle. The selection is read and written through the
//! clipboard, whose previous contents are put back afterwards.
//!
//! The logic (layout tables, transforms, settings) is in `samtix-text-core`;
//! the OS side in `samtix_platform::text_io`.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use samtix_core::hotkey::Hotkey;
use samtix_core::i18n::{Direction, Localizer};
use samtix_core::module::{HotkeyBinding, Module, ModuleContext, ModuleError, Os, Result};
use samtix_core::settings::SettingsStore;
use samtix_platform::text_io::{
    self, COPY_TIMEOUT, ClipboardBackup, KeyShift, KeyboardLayout, PASTE_SETTLE, RELEASE_TIMEOUT,
};
use samtix_platform::{Menu, MenuId};
use samtix_text_core::config::{DEFAULT_LAYOUT_HOTKEY, DEFAULT_MENU_HOTKEY, TextToolsConfig};
use samtix_text_core::dev::DevError;
use samtix_text_core::layout::{self, KeyStroke, Layout, Shift};
use samtix_text_core::menu_label;
use samtix_text_core::transform::{Group, Outcome, Transform};
use serde_json::Value;

pub const ID: &str = "text_tools";
pub const ACTION_FIX_LAYOUT: &str = "fix_layout";
pub const ACTION_MENU: &str = "menu";
const LINE_SELECT_SETTLE: std::time::Duration = std::time::Duration::from_millis(60);

fn parse_hotkey(text: &str, default: &str) -> Option<Hotkey> {
    text.parse().ok().or_else(|| default.parse().ok())
}

/// Hotkeys for these settings: one per sub-feature that is switched on.
pub fn bindings(config: &TextToolsConfig) -> Vec<HotkeyBinding> {
    let mut out = Vec::new();
    if config.layout_fix
        && let Some(hk) = parse_hotkey(&config.layout_hotkey, DEFAULT_LAYOUT_HOTKEY)
    {
        out.push(HotkeyBinding::new(ACTION_FIX_LAYOUT, hk));
    }
    if config.menu_active()
        && let Some(hk) = parse_hotkey(&config.menu_hotkey, DEFAULT_MENU_HOTKEY)
        && !out.iter().any(|b| b.hotkey == hk)
    {
        out.push(HotkeyBinding::new(ACTION_MENU, hk));
    }
    out
}

/// Up to this many actions are listed flat (groups split by separators);
/// more are put in one submenu per group.
pub const FLAT_MENU_MAX: usize = 10;

/// The actions menu, grouped (Arabic, Case, Lines, Developer, then "Show
/// counts"). Item `n` (1-based) is `actions[n - 1]`.
pub fn actions_menu(actions: &[Transform], loc: &Localizer) -> Menu {
    let flat = actions.len() <= FLAT_MENU_MAX;
    let mut menu = Menu::new();
    let mut flat_index = 0;
    for group in Group::ALL {
        let items: Vec<(usize, Transform)> = actions
            .iter()
            .enumerate()
            .filter(|(_, t)| t.group() == group)
            .map(|(i, t)| (i, *t))
            .collect();
        if items.is_empty() {
            continue;
        }
        if !menu.items.is_empty() {
            menu = menu.separator();
        }
        let label = |t: Transform| loc.t(&format!("tt-action-{}", t.id()));
        // Single items and "Show counts" stay at the top level.
        if flat || items.len() == 1 || group == Group::Info {
            for (i, t) in items {
                menu = menu.action(MenuId(i as u32 + 1), menu_label(flat_index, &label(t)));
                flat_index += 1;
            }
        } else {
            let mut sub = Menu::new();
            for (n, (i, t)) in items.into_iter().enumerate() {
                sub = sub.action(MenuId(i as u32 + 1), menu_label(n, &label(t)));
            }
            let title = loc.t(&format!("tt-group-{}", group.id()));
            menu = menu.submenu(menu_label(flat_index, &title), sub);
            flat_index += 1;
        }
    }
    menu
}

/// A read-only popup (counts, or why nothing changed): each line is an item.
fn info_menu(lines: &[String]) -> Menu {
    lines.iter().enumerate().fold(Menu::new(), |m, (i, l)| {
        m.action(MenuId(i as u32 + 1), l.replace('&', "&&"))
    })
}

fn to_shift(s: KeyShift) -> Shift {
    match s {
        KeyShift::None => Shift::None,
        KeyShift::Shift => Shift::Shift,
        KeyShift::AltGr => Shift::AltGr,
        KeyShift::ShiftAltGr => Shift::ShiftAltGr,
    }
}

/// Layout tables for the fixer: the installed layouts, or the built-in US
/// and Arabic (101) pair when fewer than two can be read.
pub fn layouts_from(installed: Vec<KeyboardLayout>) -> Vec<Layout> {
    let layouts: Vec<Layout> = installed
        .into_iter()
        .map(|l| {
            Layout::new(
                l.id,
                l.keys
                    .into_iter()
                    .map(|k| (KeyStroke::new(k.scan, to_shift(k.shift)), k.text)),
            )
        })
        .filter(|l| !l.is_empty())
        .collect();
    if layouts.len() >= 2 {
        layouts
    } else {
        vec![Layout::us(), Layout::arabic_101()]
    }
}

#[derive(Debug, Clone)]
struct State {
    config: TextToolsConfig,
    config_dir: PathBuf,
    language: String,
}

impl State {
    /// The UI language now (it can change while the module is enabled).
    fn localizer(&self) -> Localizer {
        let lang = SettingsStore::new(&self.config_dir)
            .load_general()
            .map(|g| g.language)
            .unwrap_or_else(|_| self.language.clone());
        Localizer::new(&lang)
    }
}

#[derive(Debug, Default)]
pub struct TextTools {
    state: Option<State>,
    /// An activation is running; further presses are ignored until it ends.
    busy: Arc<AtomicBool>,
}

impl TextTools {
    pub fn new() -> Self {
        Self::default()
    }

    fn spawn(&self, name: &str, job: impl FnOnce() + Send + 'static) -> Result<()> {
        if self.busy.swap(true, Ordering::AcqRel) {
            tracing::debug!(module = ID, "still busy; activation ignored");
            return Ok(());
        }
        let busy = Arc::clone(&self.busy);
        std::thread::Builder::new()
            .name(format!("samtix-{name}"))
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

fn restore(backup: Option<ClipboardBackup>, ours: Option<u32>) {
    if let Some(b) = backup
        && let Err(e) = b.restore(ours)
    {
        tracing::warn!(module = ID, "cannot restore the clipboard: {e}");
    }
}

/// Replace the selection with `text`, then give the user's clipboard back.
fn replace_selection(text: &str, backup: Option<ClipboardBackup>) {
    match text_io::paste_text(text) {
        Ok(seq) => {
            std::thread::sleep(PASTE_SETTLE);
            restore(backup, Some(seq));
        }
        Err(e) => {
            tracing::warn!(module = ID, "cannot paste: {e}");
            restore(backup, None);
        }
    }
}

fn copy() -> Option<String> {
    match text_io::copy_selection(COPY_TIMEOUT) {
        Ok(t) => t.filter(|t| !t.is_empty()),
        Err(e) => {
            tracing::warn!(module = ID, "cannot copy the selection: {e}");
            None
        }
    }
}

fn fix_layout(config: &TextToolsConfig) {
    text_io::wait_for_modifiers_released(RELEASE_TIMEOUT);
    let window = text_io::foreground_window();
    let current = text_io::foreground_layout();
    let backup = ClipboardBackup::save().ok();
    let mut text = copy();
    if text.is_none() && config.select_line {
        if let Err(e) = text_io::select_to_line_start() {
            tracing::warn!(module = ID, "cannot select the line: {e}");
        }
        // Let the app apply the new selection before copying.
        std::thread::sleep(LINE_SELECT_SETTLE);
        text = copy();
    }
    let Some(text) = text else {
        tracing::debug!(module = ID, "nothing selected");
        restore(backup, None);
        return;
    };
    let layouts = layouts_from(text_io::installed_layouts());
    let Some(fixed) = layout::fix(&text, &layouts, current) else {
        tracing::debug!(module = ID, "no layout can type the selection");
        restore(backup, None);
        return;
    };
    // Only lengths are logged: the text is the user's.
    tracing::info!(
        module = ID,
        chars = text.chars().count(),
        from = format_args!("{:08x}", fixed.from),
        to = format_args!("{:08x}", fixed.to),
        "layout fixed"
    );
    if fixed.text == text {
        restore(backup, None);
    } else {
        replace_selection(&fixed.text, backup);
    }
    if config.switch_layout
        && let Some(w) = window
        && current != Some(fixed.to)
        && let Err(e) = text_io::switch_layout(w, fixed.to)
    {
        tracing::debug!(module = ID, "cannot switch the layout: {e}");
    }
}

fn actions_menu_flow(config: &TextToolsConfig, loc: &Localizer) {
    text_io::wait_for_modifiers_released(RELEASE_TIMEOUT);
    // Copy first: the menu takes the focus for a moment.
    let backup = ClipboardBackup::save().ok();
    let Some(text) = copy() else {
        tracing::debug!(module = ID, "nothing selected");
        restore(backup, None);
        return;
    };
    let menu = actions_menu(&config.actions, loc);
    let chosen = text_io::popup_menu(&menu, loc.direction() == Direction::Rtl);
    let Some(t) = chosen.and_then(|MenuId(n)| config.actions.get((n as usize).checked_sub(1)?))
    else {
        restore(backup, None);
        return;
    };
    tracing::info!(
        module = ID,
        action = t.id(),
        chars = text.chars().count(),
        "text action"
    );
    match t.run(&text, config.letters) {
        Outcome::Replace(out) if out != text => replace_selection(&out, backup),
        Outcome::Replace(_) => restore(backup, None),
        other => {
            // Nothing to paste: give the clipboard back, then show the result.
            restore(backup, None);
            let lines = info_lines(&other, loc);
            text_io::popup_menu(&info_menu(&lines), loc.direction() == Direction::Rtl);
        }
    }
}

/// The lines of the read-only popup for counts and errors.
pub fn info_lines(outcome: &Outcome, loc: &Localizer) -> Vec<String> {
    let n = |v: usize| v.to_string();
    match outcome {
        Outcome::Counts(c) => vec![
            loc.t_args("tt-count-words", &[("count", &n(c.words))]),
            loc.t_args("tt-count-chars", &[("count", &n(c.chars))]),
            loc.t_args(
                "tt-count-chars-no-spaces",
                &[("count", &n(c.chars_no_spaces))],
            ),
            loc.t_args("tt-count-lines", &[("count", &n(c.lines))]),
        ],
        Outcome::Error(e) => vec![loc.t(match e {
            DevError::InvalidJson => "tt-error-json",
            DevError::InvalidBase64 => "tt-error-base64",
            DevError::NotText => "tt-error-not-text",
        })],
        Outcome::Replace(_) => Vec::new(),
    }
}

impl Module for TextTools {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        TextToolsConfig::default_settings()
    }

    fn enable(&mut self, ctx: &ModuleContext, settings: &Value) -> Result<()> {
        self.state = Some(State {
            config: TextToolsConfig::from_settings(settings),
            config_dir: ctx.config_dir.clone(),
            language: ctx.language.clone(),
        });
        Ok(())
    }

    fn disable(&mut self) -> Result<()> {
        // A running activation finishes on its own within a second or two.
        self.state = None;
        Ok(())
    }

    fn on_settings_changed(&mut self, settings: &Value) -> Result<()> {
        if let Some(state) = &mut self.state {
            state.config = TextToolsConfig::from_settings(settings);
        }
        Ok(())
    }

    fn on_hotkey(&mut self, action: &str) -> Result<()> {
        let Some(state) = self.state.clone() else {
            return Ok(());
        };
        match action {
            ACTION_FIX_LAYOUT if state.config.layout_fix => {
                self.spawn("layout-fix", move || fix_layout(&state.config))
            }
            ACTION_MENU if state.config.menu_active() => self.spawn("text-actions", move || {
                let loc = state.localizer();
                actions_menu_flow(&state.config, &loc);
            }),
            ACTION_FIX_LAYOUT | ACTION_MENU => Ok(()),
            other => Err(ModuleError::Other(format!("unknown action `{other}`"))),
        }
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        bindings(&TextToolsConfig::from_settings(settings))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use samtix_platform::MenuItem;
    use samtix_platform::text_io::LayoutKey;
    use serde_json::json;

    #[test]
    fn default_hotkeys() {
        let m = TextTools::new();
        let b = m.hotkeys(&m.default_settings());
        let got: Vec<(String, String)> = b
            .iter()
            .map(|b| (b.action.to_string(), b.hotkey.to_string()))
            .collect();
        assert_eq!(
            got,
            [
                ("fix_layout".to_owned(), "Win+Shift+K".to_owned()),
                ("menu".to_owned(), "Win+Shift+E".to_owned())
            ]
        );
    }

    #[test]
    fn switches_remove_hotkeys() {
        let m = TextTools::new();
        let mut s = m.default_settings();
        s["layout_fix"] = json!(false);
        assert_eq!(m.hotkeys(&s).len(), 1);
        s["menu"] = json!(false);
        assert!(m.hotkeys(&s).is_empty(), "everything off: no hotkey at all");

        // Menu on but every action off: nothing to show, no hotkey.
        let mut s = m.default_settings();
        for t in Transform::ALL {
            s[format!("action_{}", t.id())] = json!(false);
        }
        let b = m.hotkeys(&s);
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].action, ACTION_FIX_LAYOUT);

        // Invalid or clashing shortcuts.
        let s = json!({"hotkey": "nonsense", "menu_hotkey": "Win+Shift+K"});
        let b = m.hotkeys(&s);
        assert_eq!(b.len(), 1, "the menu cannot share the fixer's shortcut");
        assert_eq!(b[0].hotkey.to_string(), DEFAULT_LAYOUT_HOTKEY);
    }

    #[test]
    fn menu_groups_and_labels() {
        let loc = Localizer::new("en");
        let actions = [
            Transform::RemoveTashkeel,
            Transform::Upper,
            Transform::Lower,
        ];
        let menu = actions_menu(&actions, &loc);
        let labels: Vec<String> = menu
            .items
            .iter()
            .map(|i| match i {
                MenuItem::Action { id, label, .. } => format!("{}:{label}", id.0),
                MenuItem::Separator => "-".into(),
                _ => "?".into(),
            })
            .collect();
        assert_eq!(
            labels,
            [
                "1:&1 Remove tashkeel",
                "-",
                "2:&2 UPPERCASE",
                "3:&3 lowercase"
            ]
        );
        let ar = actions_menu(&actions, &Localizer::new("ar"));
        assert!(
            matches!(&ar.items[0], MenuItem::Action { label, .. } if label.contains("التشكيل"))
        );
        // Every action has a translation.
        for t in Transform::ALL {
            for lang in ["ar", "en"] {
                let key = format!("tt-action-{}", t.id());
                assert_ne!(Localizer::new(lang).t(&key), key, "{lang}: {key}");
            }
        }
        for g in Group::ALL {
            let key = format!("tt-group-{}", g.id());
            assert_ne!(loc.t(&key), key);
        }
    }

    #[test]
    fn long_menus_use_submenus() {
        let loc = Localizer::new("en");
        let menu = actions_menu(&Transform::ALL, &loc);
        let tops: Vec<String> = menu
            .items
            .iter()
            .map(|i| match i {
                MenuItem::Action { label, .. } => label.clone(),
                MenuItem::Submenu { label, items } => format!("{label} ({})", items.len()),
                MenuItem::Separator => "-".into(),
                MenuItem::Check { .. } => "?".into(),
            })
            .collect();
        assert_eq!(
            tops,
            [
                "&1 Arabic (6)",
                "-",
                "&2 Case (4)",
                "-",
                "&3 Lines (8)",
                "-",
                "&4 Developer (8)",
                "-",
                "&5 Show counts"
            ]
        );
        // Ids still point into the action list.
        let MenuItem::Submenu { items, .. } = &menu.items[6] else {
            panic!("developer submenu");
        };
        assert!(matches!(&items[0], MenuItem::Action { id, .. } if id.0 == 19));
        assert_eq!(Transform::ALL[18], Transform::Base64Encode);
    }

    #[test]
    fn info_popup_lines() {
        let loc = Localizer::new("en");
        let counts = Transform::Counts.run("one two\nthree", Default::default());
        assert_eq!(
            info_lines(&counts, &loc),
            [
                "Words: 3",
                "Characters: 13",
                "Characters without spaces: 11",
                "Lines: 2"
            ]
        );
        let err = Transform::JsonPretty.run("{", Default::default());
        assert_eq!(info_lines(&err, &loc).len(), 1);
        assert!(info_lines(&err, &Localizer::new("ar"))[0].contains("JSON"));
    }

    #[test]
    fn layouts_fall_back_to_built_ins() {
        let one = vec![KeyboardLayout {
            id: 1,
            keys: vec![LayoutKey {
                scan: 0x10,
                shift: KeyShift::None,
                text: "q".into(),
            }],
        }];
        let l = layouts_from(one);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].id, Layout::US_ID);
        let fixed = layout::fix("dukd hgpdk", &l, None).expect("fixed");
        assert_eq!(fixed.text, "يعني الحين");
    }

    #[test]
    fn hotkey_without_enable_does_nothing() {
        let mut m = TextTools::new();
        assert!(m.on_hotkey(ACTION_MENU).is_ok());
        assert!(!m.busy.load(Ordering::Acquire));
    }

    /// End to end on a window of our own (never the user's apps): fixes the
    /// layout of a selection and of the current line, runs a menu action
    /// (the menu item is chosen by a synthesized `1` key), and checks that
    /// the user's clipboard text is the same afterwards. Needs US English
    /// and Arabic (101) installed.
    /// `cargo test -p samtix-module-text-tools -- --ignored --nocapture live`
    #[cfg(windows)]
    #[test]
    #[ignore = "types into a test window on the interactive desktop"]
    fn live_text_tools() {
        use samtix_platform::text_io::{TestEditWindow, clipboard_text};
        use std::time::Duration;

        let clipboard_before = clipboard_text().ok().flatten();
        let win = TestEditWindow::open("dukd hgpdk hkh [hgs h;jf fhguvfd").expect("window");
        let config = TextToolsConfig {
            // Switching would change the input language of the whole session.
            switch_layout: false,
            actions: vec![Transform::Upper],
            ..TextToolsConfig::default()
        };

        // 1. The selection, typed with the wrong layout.
        win.select(0, None);
        assert!(win.activate(), "test window must be in front");
        fix_layout(&config);
        assert_eq!(win.text(), "يعني الحين انا جالس اكتب بالعربي");

        // 2. Nothing selected: the line up to the caret.
        win.set_text("hello sghl");
        win.select(10, Some(10));
        assert!(win.activate());
        fix_layout(&config);
        assert_eq!(win.text(), "اثممخ سلام");

        // 3. The actions menu: press `1` (UPPERCASE) once the menu is open.
        win.set_text("hello world");
        win.select(0, None);
        assert!(win.activate());
        let chooser = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(900));
            TestEditWindow::press_key(0x31)
        });
        actions_menu_flow(&config, &Localizer::new("en"));
        let _ = chooser.join();
        assert_eq!(win.text(), "HELLO WORLD");

        assert_eq!(
            clipboard_text().ok().flatten(),
            clipboard_before,
            "the user's clipboard is given back"
        );
        println!("LIVE text_tools: layout fix, line fix and menu action OK");
    }
}
