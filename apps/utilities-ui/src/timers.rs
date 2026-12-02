//! Floating timers: one countdown, stopwatch or Pomodoro session per
//! window. The engine is `samtix_utilities_core::timer`; this file keeps it
//! ticking while the window is open, rings the bell, asks the runner for a
//! Windows notification and remembers where the window was.

use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use samtix_core::i18n::Localizer;
use samtix_core::ipc::IpcMessage;
use samtix_module_utilities::timers;
use samtix_utilities_core::digits::Digits;
use samtix_utilities_core::timer::{
    Event, MAX_COUNTDOWN_MS, Phase, PomodoroConfig, Snapshot, Timer, format_clock, parse_duration,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, State, WebviewWindow, WindowEvent};

use crate::common::{Common, Config};

pub const LABEL: &str = "timers";
/// Display refresh while a timer runs. While none runs the ticker thread
/// sleeps until one is started (no wake-ups at all).
const TICK: Duration = Duration::from_millis(200);
/// Window sizes (logical pixels).
pub const NORMAL_SIZE: (f64, f64) = (340.0, 236.0);
pub const COMPACT_SIZE: (f64, f64) = (210.0, 64.0);
const POSITION_FILE: &str = "timers-window.json";

/// Settings of the timers module that the window uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerSettings {
    pub pomodoro: PomodoroConfig,
    pub sound: bool,
    pub notification: bool,
    pub always_on_top: bool,
    pub click_through: bool,
    pub digits: String,
}

impl TimerSettings {
    pub fn from_settings(s: &Value) -> Self {
        let num = |k: &str, d: u32| {
            s.get(k)
                .and_then(Value::as_u64)
                .map_or(d, |v| v.min(u64::from(u32::MAX)) as u32)
        };
        let flag = |k: &str, d: bool| s.get(k).and_then(Value::as_bool).unwrap_or(d);
        let p = PomodoroConfig::default();
        Self {
            pomodoro: PomodoroConfig {
                work_min: num("work_min", p.work_min),
                short_break_min: num("short_break_min", p.short_break_min),
                long_break_min: num("long_break_min", p.long_break_min),
                cycles: num("cycles", p.cycles),
                auto_start: flag("auto_start", p.auto_start),
            }
            .clamped(),
            sound: flag("sound", true),
            notification: flag("notification", true),
            always_on_top: flag("always_on_top", true),
            click_through: flag("click_through", false),
            digits: s
                .get("digits")
                .and_then(Value::as_str)
                .unwrap_or("auto")
                .to_owned(),
        }
    }
}

struct Inner {
    timer: Timer,
    settings: TimerSettings,
    lang: String,
    /// Length of the countdown last started (for the notification text).
    countdown_ms: u64,
    compact: bool,
    click_through: bool,
    position: Option<(i32, i32)>,
    /// Id of the ticker thread that should be running; a thread whose id
    /// no longer matches ends.
    ticker: u64,
}

pub struct TimerState {
    inner: Mutex<Inner>,
    /// Signalled when a timer starts or the ticker should end.
    wake: Condvar,
    base: Instant,
    config_dir: PathBuf,
}

impl TimerState {
    pub fn new(cfg: &Config) -> Self {
        let settings =
            TimerSettings::from_settings(&cfg.module(timers::ID, timers::default_settings()));
        let lang = cfg.common().language;
        let countdown_ms = 5 * 60_000;
        Self {
            inner: Mutex::new(Inner {
                timer: Timer::countdown(countdown_ms),
                settings,
                lang,
                countdown_ms,
                compact: false,
                click_through: false,
                position: load_position(&cfg.dir),
                ticker: 0,
            }),
            wake: Condvar::new(),
            base: Instant::now(),
            config_dir: cfg.dir.clone(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn now(&self) -> u64 {
        self.base.elapsed().as_millis() as u64
    }

    fn digits(i: &Inner) -> Digits {
        Digits::from_setting(&i.settings.digits, &i.lang)
    }

    pub fn snapshot(&self) -> Snapshot {
        let now = self.now();
        let i = self.lock();
        i.timer.snapshot(now, Self::digits(&i))
    }

    pub fn settings(&self) -> TimerSettings {
        self.lock().settings.clone()
    }

    pub fn position(&self) -> Option<(i32, i32)> {
        self.lock().position
    }

    pub fn set_position(&self, x: i32, y: i32) {
        self.lock().position = Some((x, y));
    }

    pub fn save_position(&self) {
        let pos = self.lock().position;
        if let Some((x, y)) = pos {
            let path = self.config_dir.join(POSITION_FILE);
            if let Err(e) = samtix_core::settings::write_json_atomic(
                &path,
                &serde_json::json!({ "x": x, "y": y }),
            ) {
                tracing::warn!("cannot save the timer position: {e}");
            }
        }
    }

    /// A new ticker takes over; an older one still waiting ends.
    fn new_ticker(&self) -> u64 {
        let mut i = self.lock();
        i.ticker += 1;
        self.wake.notify_all();
        i.ticker
    }

    /// End the ticker (its window is gone).
    fn stop_ticker(&self) {
        self.lock().ticker += 1;
        self.wake.notify_all();
    }

    /// Block until a timer runs. `false` when ticker `id` should end.
    fn wait_running(&self, id: u64) -> bool {
        let mut i = self.lock();
        loop {
            if i.ticker != id {
                return false;
            }
            if i.timer.is_running() {
                return true;
            }
            i = self.wake.wait(i).unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub fn compact(&self) -> bool {
        self.lock().compact
    }

    pub fn click_through(&self) -> bool {
        self.lock().click_through
    }

    /// Advance the timer; the event and notification text when one ended.
    fn tick(&self) -> (Snapshot, bool, Option<(Event, Alert)>) {
        let now = self.now();
        let mut i = self.lock();
        let event = i.timer.tick(now);
        let digits = Self::digits(&i);
        let snap = i.timer.snapshot(now, digits);
        let alert = event.map(|e| (e, alert_for(&e, &i, digits)));
        (snap, i.timer.is_running(), alert)
    }

    fn apply(&self, cmd: Command) -> Snapshot {
        let now = self.now();
        let mut i = self.lock();
        match cmd {
            Command::Countdown(ms) => {
                let ms = ms.clamp(1000, MAX_COUNTDOWN_MS);
                i.countdown_ms = ms;
                i.timer = Timer::countdown(ms);
                i.timer.start(now);
            }
            Command::Stopwatch => {
                i.timer = Timer::stopwatch();
                i.timer.start(now);
            }
            Command::Pomodoro => {
                let cfg = i.settings.pomodoro;
                i.timer = Timer::pomodoro(cfg);
                i.timer.start(now);
            }
            Command::Toggle => i.timer.toggle(now),
            Command::Reset => i.timer.reset(),
            Command::Skip => {
                let _ = i.timer.skip(now);
            }
            Command::Add(ms) => i.timer.add(ms),
        }
        if i.timer.is_running() {
            self.wake.notify_all();
        }
        let digits = Self::digits(&i);
        i.timer.snapshot(now, digits)
    }
}

/// What the window asks the engine to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", content = "ms")]
pub enum Command {
    /// New countdown of `ms`, started.
    Countdown(u64),
    Stopwatch,
    Pomodoro,
    Toggle,
    Reset,
    /// End the current Pomodoro phase now.
    Skip,
    Add(u64),
}

/// Title and text of the notification for an event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Alert {
    pub title: String,
    pub body: String,
}

fn alert_for(e: &Event, i: &Inner, digits: Digits) -> Alert {
    let loc = Localizer::new(&i.lang);
    let body = match e {
        Event::Finished => {
            let d = digits.apply(&format_clock(i.countdown_ms, false));
            loc.t_args("tm-notify-countdown", &[("duration", &d)])
        }
        Event::PhaseChanged { from, .. } => loc.t(match from {
            Phase::Work => "tm-notify-work-done",
            Phase::ShortBreak => "tm-notify-break-done",
            Phase::LongBreak => "tm-notify-cycle-done",
        }),
    };
    Alert {
        title: loc.t("tm-notify-title"),
        body,
    }
}

fn load_position(dir: &Path) -> Option<(i32, i32)> {
    let text = std::fs::read_to_string(dir.join(POSITION_FILE)).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let x = i32::try_from(v.get("x")?.as_i64()?).ok()?;
    let y = i32::try_from(v.get("y")?.as_i64()?).ok()?;
    Some((x, y))
}

/// Keep the timer running while the window exists; the thread ends with it.
/// It ticks only while a timer runs and otherwise waits for one to start.
pub fn spawn_ticker(app: AppHandle) {
    let Some(w) = app.get_webview_window(LABEL) else {
        return;
    };
    let id = app.state::<TimerState>().new_ticker();
    let handle = app.clone();
    w.on_window_event(move |e| {
        if matches!(e, WindowEvent::Destroyed) {
            handle.state::<TimerState>().stop_ticker();
        }
    });
    std::thread::spawn(move || {
        loop {
            if !app.state::<TimerState>().wait_running(id) {
                break;
            }
            std::thread::sleep(TICK);
            let Some(w) = app.get_webview_window(LABEL) else {
                break;
            };
            let state = app.state::<TimerState>();
            let (snap, running, alert) = state.tick();
            if running || alert.is_some() {
                let _ = w.emit("tm-state", &snap);
            }
            if let Some((event, alert)) = alert {
                ring(&state.settings(), &alert);
                let _ = w.emit("tm-event", event);
            }
        }
    });
}

fn ring(settings: &TimerSettings, alert: &Alert) {
    if settings.sound {
        samtix_platform::sound::play_alert();
    }
    if settings.notification {
        // The runner shows it from the tray icon; without a runner there is
        // still the bell and the window's own highlight.
        let msg = IpcMessage::Notify {
            title: alert.title.clone(),
            body: alert.body.clone(),
        };
        if let Err(e) = samtix_platform::ipc::send(&msg) {
            tracing::debug!("no notification (runner not reachable): {e}");
        }
    }
}

#[derive(Serialize)]
pub struct TmStartup {
    #[serde(flatten)]
    common: Common,
    settings: Value,
    snapshot: Snapshot,
    compact: bool,
    click_through: bool,
}

#[tauri::command(async)]
pub fn tm_startup(cfg: State<'_, Config>, st: State<'_, TimerState>) -> TmStartup {
    TmStartup {
        common: cfg.common(),
        settings: cfg.module(timers::ID, timers::default_settings()),
        snapshot: st.snapshot(),
        compact: st.compact(),
        click_through: st.click_through(),
    }
}

#[tauri::command(async)]
pub fn tm_command(st: State<'_, TimerState>, cmd: Command) -> Snapshot {
    st.apply(cmd)
}

#[tauri::command(async)]
pub fn tm_snapshot(st: State<'_, TimerState>) -> Snapshot {
    st.snapshot()
}

/// Milliseconds for a typed duration ("25", "1:30", "٤٥", "1h30m").
#[tauri::command(async)]
pub fn tm_parse(input: String) -> Option<u64> {
    parse_duration(&input)
}

fn window(app: &AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window(LABEL)
        .ok_or_else(|| "no timer window".to_owned())
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct WindowMode {
    compact: bool,
    click_through: bool,
}

/// Switch between the full and the compact window. Leaving compact mode
/// also ends click-through.
#[tauri::command(async)]
pub fn tm_set_compact(
    app: AppHandle,
    st: State<'_, TimerState>,
    on: bool,
) -> Result<WindowMode, String> {
    let w = window(&app)?;
    let (width, height) = if on { COMPACT_SIZE } else { NORMAL_SIZE };
    w.set_size(LogicalSize::new(width, height))
        .map_err(|e| e.to_string())?;
    let mut i = st.lock();
    i.compact = on;
    if !on && i.click_through {
        i.click_through = false;
        w.set_ignore_cursor_events(false)
            .map_err(|e| e.to_string())?;
    }
    Ok(WindowMode {
        compact: i.compact,
        click_through: i.click_through,
    })
}

/// Let clicks pass through the compact window. Turned off again by the
/// timers shortcut (or the tray entry).
#[tauri::command(async)]
pub fn tm_set_click_through(
    app: AppHandle,
    st: State<'_, TimerState>,
    on: bool,
) -> Result<WindowMode, String> {
    let w = window(&app)?;
    let mut i = st.lock();
    let on = on && i.compact && i.settings.click_through;
    w.set_ignore_cursor_events(on).map_err(|e| e.to_string())?;
    i.click_through = on;
    Ok(WindowMode {
        compact: i.compact,
        click_through: i.click_through,
    })
}

/// The shortcut was pressed again while the window is open: make it
/// clickable and bring it forward.
pub fn on_forward(app: &AppHandle) {
    let Some(w) = app.get_webview_window(LABEL) else {
        return;
    };
    let state = app.state::<TimerState>();
    let mut i = state.lock();
    if i.click_through {
        i.click_through = false;
        let _ = w.set_ignore_cursor_events(false);
        let _ = w.emit(
            "tm-mode",
            WindowMode {
                compact: i.compact,
                click_through: false,
            },
        );
    }
    drop(i);
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

#[cfg(test)]
mod tests {
    use super::*;
    use samtix_utilities_core::timer::Mode;
    use serde_json::json;

    fn inner(lang: &str) -> Inner {
        Inner {
            timer: Timer::stopwatch(),
            settings: TimerSettings::from_settings(&timers::default_settings()),
            lang: lang.into(),
            countdown_ms: 25 * 60_000,
            compact: false,
            click_through: false,
            position: None,
            ticker: 0,
        }
    }

    #[test]
    fn ticker_sleeps_until_a_timer_runs() {
        let d = tempfile::tempdir().expect("tempdir");
        let st = std::sync::Arc::new(TimerState::new(&Config {
            dir: d.path().to_owned(),
        }));
        let id = st.new_ticker();
        let waiter = {
            let st = std::sync::Arc::clone(&st);
            std::thread::spawn(move || st.wait_running(id))
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(!waiter.is_finished(), "nothing runs: it waits");
        st.apply(Command::Countdown(60_000));
        assert!(waiter.join().expect("join"), "a started timer wakes it");
        // Paused: waits again; the window closing ends it.
        st.apply(Command::Toggle);
        let waiter = {
            let st = std::sync::Arc::clone(&st);
            std::thread::spawn(move || st.wait_running(id))
        };
        std::thread::sleep(Duration::from_millis(50));
        assert!(!waiter.is_finished());
        st.stop_ticker();
        assert!(!waiter.join().expect("join"), "ends with the window");
        // A newer ticker replaces an older one.
        let old = st.new_ticker();
        let new = st.new_ticker();
        st.apply(Command::Stopwatch);
        assert!(!st.wait_running(old) && st.wait_running(new));
    }

    #[test]
    fn settings_parse_and_clamp() {
        let s = TimerSettings::from_settings(&timers::default_settings());
        assert_eq!(s.pomodoro, PomodoroConfig::default());
        assert!(s.sound && s.notification && s.always_on_top && !s.click_through);
        let s = TimerSettings::from_settings(&json!({
            "work_min": 0, "cycles": 99, "long_break_min": 9999, "sound": false,
            "digits": "arabic_indic"
        }));
        assert_eq!(s.pomodoro.work_min, 1);
        assert_eq!(s.pomodoro.cycles, 12);
        assert_eq!(s.pomodoro.long_break_min, 120);
        assert!(!s.sound);
        assert_eq!(s.digits, "arabic_indic");
    }

    #[test]
    fn alerts_are_localized_with_digits() {
        let en = alert_for(&Event::Finished, &inner("en"), Digits::Latin);
        assert_eq!(en.body, "Your 25:00 timer has finished.");
        assert!(en.title.contains("Samtix"));
        let ar = alert_for(&Event::Finished, &inner("ar"), Digits::ArabicIndic);
        assert!(ar.body.contains("٢٥:٠٠"), "{}", ar.body);
        let p = |from| Event::PhaseChanged {
            from,
            to: Phase::Work,
            auto_started: false,
        };
        let i = inner("en");
        assert!(
            alert_for(&p(Phase::Work), &i, Digits::Latin)
                .body
                .contains("break")
        );
        assert!(
            alert_for(&p(Phase::ShortBreak), &i, Digits::Latin)
                .body
                .contains("focus")
        );
        assert!(
            alert_for(&p(Phase::LongBreak), &i, Digits::Latin)
                .body
                .contains("cycle")
        );
    }

    #[test]
    fn commands_drive_the_engine() {
        let d = tempfile::tempdir().expect("tempdir");
        let st = TimerState::new(&Config {
            dir: d.path().to_owned(),
        });
        let s = st.apply(Command::Countdown(90_000));
        assert_eq!((s.mode, s.running), (Mode::Countdown, true));
        let s = st.apply(Command::Toggle);
        assert!(!s.running);
        let s = st.apply(Command::Add(60_000));
        assert!(s.value_ms > 90_000);
        // Reset restarts the (extended) countdown, paused.
        let s = st.apply(Command::Reset);
        assert_eq!((s.running, s.value_ms), (false, 150_000));
        // Out-of-range lengths are clamped.
        assert_eq!(st.apply(Command::Countdown(0)).value_ms, 1000);
        assert_eq!(st.apply(Command::Pomodoro).mode, Mode::Pomodoro);
        assert_eq!(st.apply(Command::Stopwatch).mode, Mode::Stopwatch);
        let cmd: Command =
            serde_json::from_value(json!({"kind": "countdown", "ms": 5000})).expect("json");
        assert_eq!(cmd, Command::Countdown(5000));
        let cmd: Command = serde_json::from_value(json!({"kind": "toggle"})).expect("json");
        assert_eq!(cmd, Command::Toggle);
    }

    #[test]
    fn position_is_remembered() {
        let d = tempfile::tempdir().expect("tempdir");
        let cfg = Config {
            dir: d.path().to_owned(),
        };
        let st = TimerState::new(&cfg);
        assert_eq!(st.position(), None);
        st.set_position(-1200, 340);
        st.save_position();
        assert_eq!(TimerState::new(&cfg).position(), Some((-1200, 340)));
        std::fs::write(d.path().join(POSITION_FILE), "garbage").expect("write");
        assert_eq!(TimerState::new(&cfg).position(), None);
    }
}
