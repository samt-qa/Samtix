//! Undo Close Window: reopen the windows you just closed.
//!
//! While enabled, `samtix_platform::closed_windows` follows top-level
//! windows with out-of-context WinEvent hooks and queues the ones that
//! close. This crate turns the queue into a short, in-memory history (never
//! written to disk: command lines can hold private data) and reopens
//! entries:
//! - File Explorer folders open again at the same folder and position;
//! - programs start again with the same command line and their new window
//!   is moved to the old place;
//! - a program that ran as administrator is only started again after the
//!   user confirms, and then through the normal UAC prompt.
//!
//! What is remembered and how to reopen it is pure logic in
//! `samtix_utilities_core::closed`.
//!
//! Threads: the platform tracks windows on a thread of its own and starts
//! reopened programs on a worker, so this module (on the event-loop thread)
//! only moves plain data: it collects closed windows and reopen outcomes
//! when a hotkey or tray action needs them. The confirmation box and the
//! list menu stay here, on the event-loop thread.

use samtix_core::i18n::{Direction, Localizer};
use samtix_core::module::{
    HotkeyBinding, Module, ModuleContext, ModuleError, Os, Result, TrayAction,
};
use samtix_platform::closed_windows as cw;
use samtix_platform::{Menu, MenuId};
use samtix_utilities_core::closed::{
    ClosedWindow, History, LaunchPlan, MAX_ENTRIES_RANGE, Placement, Policy, plan, restore_rect,
};
use serde_json::{Value, json};

pub const ID: &str = "undo_close";
pub const ACTION_REOPEN: &str = "reopen";
pub const ACTION_LIST: &str = "list";
const DEFAULT_HOTKEY: &str = "Win+Ctrl+Shift+Z";
const DEFAULT_LIST_HOTKEY: &str = "Win+Ctrl+Shift+H";

/// Longest entry text in the list menu.
const LABEL_MAX: usize = 60;
/// Reopen requests waiting for their outcome (a failed one goes back into
/// the history); more than this are forgotten.
const IN_FLIGHT_MAX: usize = 16;
/// Menu ids of the list: entries are `LIST_BASE + index`.
const LIST_BASE: u32 = 1;
const LIST_CLEAR: MenuId = MenuId(900);

pub fn default_settings() -> Value {
    json!({
        "hotkey": DEFAULT_HOTKEY,
        "list_enabled": true,
        "list_hotkey": DEFAULT_LIST_HOTKEY,
        "max_entries": 10,
        "include_explorer": true,
        "include_apps": true,
        "excluded_apps": [],
        "tray_entries": true
    })
}

/// Parsed settings. Bad values fall back to the defaults or are clamped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub policy: Policy,
    pub list_enabled: bool,
    pub tray_entries: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self::from_settings(&Value::Null)
    }
}

impl Config {
    pub fn from_settings(s: &Value) -> Self {
        let bool_or = |k: &str, d: bool| s.get(k).and_then(Value::as_bool).unwrap_or(d);
        let max_entries = s
            .get("max_entries")
            .and_then(Value::as_u64)
            .map_or(10, |v| {
                (v as usize).clamp(MAX_ENTRIES_RANGE.0, MAX_ENTRIES_RANGE.1)
            });
        let excluded_apps = match s.get("excluded_apps") {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
            Some(Value::String(t)) => t.lines().map(str::to_owned).collect(),
            _ => Vec::new(),
        }
        .into_iter()
        .map(|a: String| a.trim().to_owned())
        .filter(|a| !a.is_empty())
        .collect();
        Self {
            policy: Policy {
                max_entries,
                include_explorer: bool_or("include_explorer", true),
                include_apps: bool_or("include_apps", true),
                excluded_apps,
            },
            list_enabled: bool_or("list_enabled", true),
            tray_entries: bool_or("tray_entries", true),
        }
    }
}

fn hotkey_or(settings: &Value, key: &str, default: &str) -> Option<samtix_core::hotkey::Hotkey> {
    settings
        .get(key)
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .or_else(|| default.parse().ok())
}

/// What a reopen request did (for logs and tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The launch was handed to the platform; a failure reported later puts
    /// the entry back into the history.
    Reopened,
    /// Nothing to reopen.
    Empty,
    /// The user declined to start an administrator program again.
    Declined,
    Failed,
}

#[derive(Debug, Default)]
pub struct UndoClose {
    enabled: bool,
    config: Config,
    history: History,
    /// Entries being reopened, until the platform reports the outcome.
    in_flight: Vec<ClosedWindow>,
    language: String,
}

impl UndoClose {
    pub fn new() -> Self {
        Self::default()
    }

    fn loc(&self) -> Localizer {
        Localizer::new(&self.language)
    }

    fn rtl(&self) -> bool {
        self.loc().direction() == Direction::Rtl
    }

    /// Move newly closed windows from the platform queue into the history,
    /// and put back the entries whose reopening failed.
    fn collect(&mut self) {
        for w in cw::take_closed() {
            self.remember(w);
        }
        for (ticket, outcome) in cw::take_reopened() {
            self.finish_reopen(ticket, outcome);
        }
    }

    /// The platform finished reopening the entry with id `ticket`.
    pub fn finish_reopen(&mut self, ticket: u64, outcome: std::result::Result<(), String>) {
        let Some(i) = self.in_flight.iter().position(|w| w.id == ticket) else {
            return;
        };
        let w = self.in_flight.remove(i);
        match outcome {
            Ok(()) => tracing::debug!(module = ID, ticket, "reopen finished"),
            Err(e) => {
                tracing::debug!(module = ID, ticket, "reopen failed ({e}); kept in the list");
                // Keep it so the user can try again.
                self.history.restore(w, &self.config.policy);
            }
        }
    }

    /// Entries handed to the platform and not finished yet.
    pub fn in_flight(&self) -> usize {
        self.in_flight.len()
    }

    /// Add one closed window if the settings allow it.
    pub fn remember(&mut self, w: ClosedWindow) -> Option<u64> {
        self.history.push(w, &self.config.policy)
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// Reopen the most recently closed window.
    pub fn reopen_latest(&mut self) -> Outcome {
        self.collect();
        match self.history.pop_latest() {
            Some(w) => self.reopen(w),
            None => {
                cw::beep();
                Outcome::Empty
            }
        }
    }

    /// Show the list of recently closed windows and reopen the chosen one.
    fn show_list(&mut self) {
        self.collect();
        let loc = self.loc();
        let menu = list_menu(&self.history, &loc);
        let Some(choice) = cw::popup_menu(&menu, self.rtl()) else {
            return;
        };
        if choice == LIST_CLEAR {
            self.history.clear();
            tracing::info!(module = ID, "history cleared");
            return;
        }
        let id = self
            .history
            .entries()
            .nth(choice.0.saturating_sub(LIST_BASE) as usize)
            .map(|w| w.id);
        if let Some(w) = id.and_then(|id| self.history.take(id)) {
            let outcome = self.reopen(w);
            tracing::debug!(module = ID, ?outcome, "list choice");
        }
    }

    fn reopen(&mut self, w: ClosedWindow) -> Outcome {
        let Some(launch) = plan(&w) else {
            return Outcome::Failed;
        };
        if let LaunchPlan::Process { elevated: true, .. } = launch {
            let loc = self.loc();
            let body = loc.t_args("uc-confirm-elevated-body", &[("app", &w.label(LABEL_MAX))]);
            if !cw::confirm(&loc.t("uc-confirm-elevated-title"), &body, self.rtl()) {
                return Outcome::Declined;
            }
        }
        let placement = Placement {
            rect: restore_rect(w.placement.rect, &cw::monitors()),
            maximized: w.placement.maximized,
        };
        let placement =
            (placement.rect.width > 0 && placement.rect.height > 0).then_some(placement);
        match cw::reopen(&launch, &w.class_name, placement, w.id) {
            Ok(()) => {
                tracing::info!(
                    module = ID,
                    explorer = w.is_explorer_folder(),
                    left = self.history.len(),
                    "reopening"
                );
                self.in_flight.push(w);
                if self.in_flight.len() > IN_FLIGHT_MAX {
                    self.in_flight.remove(0);
                }
                Outcome::Reopened
            }
            Err(e) => {
                tracing::warn!(module = ID, "cannot reopen {}: {e}", w.label(LABEL_MAX));
                cw::beep();
                // Keep it so the user can try again.
                self.history.restore(w, &self.config.policy);
                Outcome::Failed
            }
        }
    }
}

/// The list popup: newest first, then "Clear list".
fn list_menu(history: &History, loc: &Localizer) -> Menu {
    let mut menu = Menu::new();
    if history.is_empty() {
        return menu.check(MenuId(LIST_BASE), loc.t("uc-list-empty"), false, false);
    }
    for (i, w) in history.entries().enumerate() {
        let mut label = w.label(LABEL_MAX);
        if w.elevated {
            label = format!("{label} ({})", loc.t("uc-list-admin"));
        }
        // `&` would underline the next letter in a Win32 menu.
        menu = menu.action(MenuId(LIST_BASE + i as u32), label.replace('&', "&&"));
    }
    menu.separator().action(LIST_CLEAR, loc.t("uc-list-clear"))
}

impl Module for UndoClose {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        default_settings()
    }

    fn enable(&mut self, ctx: &ModuleContext, settings: &Value) -> Result<()> {
        self.config = Config::from_settings(settings);
        self.language = ctx.language.clone();
        cw::start().map_err(|e| ModuleError::Other(e.to_string()))?;
        self.enabled = true;
        tracing::info!(
            module = ID,
            hooks = cw::active_hooks(),
            tracked = cw::tracked_windows(),
            "tracking windows"
        );
        Ok(())
    }

    fn disable(&mut self) -> Result<()> {
        // Removes every hook and forgets the cached window facts.
        cw::stop();
        self.history.clear();
        self.in_flight.clear();
        self.enabled = false;
        Ok(())
    }

    fn on_settings_changed(&mut self, settings: &Value) -> Result<()> {
        self.config = Config::from_settings(settings);
        self.history.apply(&self.config.policy);
        Ok(())
    }

    fn on_hotkey(&mut self, action: &str) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }
        match action {
            ACTION_REOPEN => {
                let outcome = self.reopen_latest();
                tracing::debug!(module = ID, ?outcome, "hotkey");
            }
            ACTION_LIST if self.config.list_enabled => self.show_list(),
            _ => {}
        }
        Ok(())
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        let config = Config::from_settings(settings);
        let mut out: Vec<HotkeyBinding> = hotkey_or(settings, "hotkey", DEFAULT_HOTKEY)
            .map(|hotkey| HotkeyBinding::new(ACTION_REOPEN, hotkey))
            .into_iter()
            .collect();
        if config.list_enabled
            && let Some(hotkey) = hotkey_or(settings, "list_hotkey", DEFAULT_LIST_HOTKEY)
            && out.first().is_none_or(|b| b.hotkey != hotkey)
        {
            out.push(HotkeyBinding::new(ACTION_LIST, hotkey));
        }
        out
    }

    fn tray_actions(&self, settings: &Value) -> Vec<TrayAction> {
        let config = Config::from_settings(settings);
        if !config.tray_entries {
            return Vec::new();
        }
        let mut out = vec![TrayAction {
            action: ACTION_REOPEN,
            label: "uc-tray-reopen",
        }];
        if config.list_enabled {
            out.push(TrayAction {
                action: ACTION_LIST,
                label: "uc-tray-list",
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use samtix_utilities_core::Rect;

    fn app(id: u64, exe: &str) -> ClosedWindow {
        ClosedWindow {
            id,
            title: format!("Doc {id}"),
            class_name: "Notepad".into(),
            exe: exe.into(),
            command_line: Some(format!("\"{exe}\" C:\\a.txt")),
            placement: Placement {
                rect: Rect::new(10, 10, 500, 400),
                maximized: false,
            },
            lifetime_ms: 60_000,
            ..Default::default()
        }
    }

    #[test]
    fn defaults_round_trip() {
        let m = UndoClose::new();
        let c = Config::from_settings(&m.default_settings());
        assert_eq!(c, Config::default());
        assert_eq!(c.policy, Policy::default());
        assert!(c.list_enabled && c.tray_entries);
        let keys: Vec<String> = m
            .hotkeys(&m.default_settings())
            .iter()
            .map(|b| format!("{}={}", b.action, b.hotkey))
            .collect();
        assert_eq!(keys, ["reopen=Win+Ctrl+Shift+Z", "list=Win+Ctrl+Shift+H"]);
        assert_eq!(m.tray_actions(&m.default_settings()).len(), 2);
    }

    #[test]
    fn settings_are_parsed_and_clamped() {
        let c = Config::from_settings(&json!({
            "max_entries": 500,
            "include_explorer": false,
            "include_apps": false,
            "excluded_apps": [" keepass.exe ", ""],
            "list_enabled": false,
            "tray_entries": false
        }));
        assert_eq!(c.policy.max_entries, MAX_ENTRIES_RANGE.1);
        assert!(!c.policy.include_explorer && !c.policy.include_apps);
        assert_eq!(c.policy.excluded_apps, ["keepass.exe"]);
        assert!(!c.list_enabled && !c.tray_entries);
        assert_eq!(
            Config::from_settings(&json!({"max_entries": 0}))
                .policy
                .max_entries,
            1
        );
        let c = Config::from_settings(&json!({"excluded_apps": "a.exe\n\nb"}));
        assert_eq!(c.policy.excluded_apps, ["a.exe", "b"]);
    }

    #[test]
    fn list_switch_drops_hotkey_and_tray_entry() {
        let m = UndoClose::new();
        let s = json!({"list_enabled": false, "hotkey": "Ctrl+Alt+U"});
        let hk = m.hotkeys(&s);
        assert_eq!(hk.len(), 1);
        assert_eq!(hk[0].hotkey.to_string(), "Ctrl+Alt+U");
        assert_eq!(m.tray_actions(&s).len(), 1);
        assert!(m.tray_actions(&json!({"tray_entries": false})).is_empty());
        // Same key for both: only the reopen action is bound.
        let same = json!({"hotkey": "Ctrl+Alt+U", "list_hotkey": "Ctrl+Alt+U"});
        assert_eq!(m.hotkeys(&same).len(), 1);
        // Garbage falls back to the defaults.
        let bad = json!({"hotkey": "nope", "list_hotkey": 3});
        assert_eq!(m.hotkeys(&bad).len(), 2);
    }

    #[test]
    fn history_follows_settings_changes() {
        let mut m = UndoClose::new();
        for i in 0..5 {
            assert!(
                m.remember(app(i, &format!("C:\\Apps\\app{i}.exe")))
                    .is_some()
            );
        }
        assert_eq!(m.history().len(), 5);
        m.on_settings_changed(&json!({"max_entries": 3, "excluded_apps": ["app4"]}))
            .expect("settings");
        // app4 (newest) is now excluded; the rest are trimmed to 3.
        let exes: Vec<&str> = m.history().entries().map(|w| w.exe.as_str()).collect();
        assert_eq!(
            exes,
            [
                "C:\\Apps\\app3.exe",
                "C:\\Apps\\app2.exe",
                "C:\\Apps\\app1.exe"
            ]
        );
        assert!(m.remember(app(9, "C:\\Apps\\app4.exe")).is_none());
    }

    #[test]
    fn list_menu_has_entries_and_clear() {
        let loc = Localizer::new("en");
        let empty = list_menu(&History::new(), &loc);
        assert_eq!(empty.items.len(), 1);

        let mut h = History::new();
        let policy = Policy::default();
        let mut w = app(1, "C:\\Apps\\a&b.exe");
        w.title = "R&D notes".into();
        h.push(w, &policy);
        let mut admin = app(2, "C:\\Apps\\tool.exe");
        admin.elevated = true;
        h.push(admin, &policy);
        let menu = list_menu(&h, &loc);
        // two entries, a separator and "Clear list"
        assert_eq!(menu.items.len(), 4);
        let text = format!("{:?}", menu.items);
        assert!(text.contains("R&&D notes"), "{text}");
        assert!(text.contains("administrator"), "{text}");
    }

    #[test]
    fn hotkeys_do_nothing_while_disabled() {
        let mut m = UndoClose::new();
        m.remember(app(1, "C:\\Apps\\x.exe"));
        m.on_hotkey(ACTION_REOPEN).expect("hotkey");
        assert_eq!(m.history().len(), 1, "a disabled module never reopens");
        assert_eq!(cw::active_hooks(), 0);
    }

    #[test]
    fn failed_reopen_goes_back_into_the_history() {
        let mut m = UndoClose::new();
        let a = m.remember(app(1, "C:\\Apps\\a.exe")).expect("a");
        let b = m.remember(app(2, "C:\\Apps\\b.exe")).expect("b");
        // As if both were handed to the platform.
        for id in [a, b] {
            let w = m.history.take(id).expect("entry");
            m.in_flight.push(w);
        }
        assert!(m.history().is_empty());
        m.finish_reopen(a, Ok(()));
        m.finish_reopen(b, Err("not found".into()));
        m.finish_reopen(99, Err("unknown ticket".into()));
        assert_eq!(m.in_flight(), 0);
        let ids: Vec<u64> = m.history().entries().map(|w| w.id).collect();
        assert_eq!(ids, [b], "only the failed one is back");
    }

    #[test]
    fn strings_exist_in_both_languages() {
        for lang in ["en", "ar"] {
            let loc = Localizer::new(lang);
            for id in [
                "uc-tray-reopen",
                "uc-tray-list",
                "uc-list-empty",
                "uc-list-clear",
                "uc-list-admin",
                "uc-confirm-elevated-title",
            ] {
                assert_ne!(loc.t(id), id, "{lang}: {id}");
            }
            let body = loc.t_args("uc-confirm-elevated-body", &[("app", "Tool")]);
            assert!(body.contains("Tool"), "{lang}: {body}");
        }
    }
}
