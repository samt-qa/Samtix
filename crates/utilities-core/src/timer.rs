//! Floating timers: countdown, stopwatch and Pomodoro.
//!
//! A [`Timer`] never reads a clock: every call takes `now` in milliseconds
//! (any monotonic origin), so the state machine is fully testable. The timer
//! window calls [`Timer::tick`] a few times per second while running and
//! shows [`Timer::snapshot`].

use serde::{Deserialize, Serialize};

use crate::digits::Digits;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Countdown,
    Stopwatch,
    Pomodoro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Work,
    ShortBreak,
    LongBreak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PomodoroConfig {
    pub work_min: u32,
    pub short_break_min: u32,
    pub long_break_min: u32,
    /// Work sessions before a long break.
    pub cycles: u32,
    /// Start the next phase on its own when one ends.
    pub auto_start: bool,
}

impl Default for PomodoroConfig {
    fn default() -> Self {
        Self {
            work_min: 25,
            short_break_min: 5,
            long_break_min: 15,
            cycles: 4,
            auto_start: false,
        }
    }
}

impl PomodoroConfig {
    /// Clamp every value into its allowed range.
    pub fn clamped(self) -> Self {
        Self {
            work_min: self.work_min.clamp(1, 180),
            short_break_min: self.short_break_min.clamp(1, 60),
            long_break_min: self.long_break_min.clamp(1, 120),
            cycles: self.cycles.clamp(1, 12),
            auto_start: self.auto_start,
        }
    }

    fn phase_ms(&self, phase: Phase) -> u64 {
        let min = match phase {
            Phase::Work => self.work_min,
            Phase::ShortBreak => self.short_break_min,
            Phase::LongBreak => self.long_break_min,
        };
        u64::from(min) * 60_000
    }
}

/// Longest countdown: 24 hours.
pub const MAX_COUNTDOWN_MS: u64 = 24 * 3_600_000;

/// What happened during a [`Timer::tick`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Event {
    /// A countdown reached zero.
    Finished,
    /// A Pomodoro phase ended and the next one is ready (or running).
    PhaseChanged {
        from: Phase,
        to: Phase,
        auto_started: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Timer {
    mode: Mode,
    phase: Phase,
    total_ms: u64,
    accumulated_ms: u64,
    started_at: Option<u64>,
    completed_work: u32,
    finished: bool,
    pomodoro: PomodoroConfig,
}

/// What the window shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Snapshot {
    pub mode: Mode,
    pub phase: Phase,
    pub running: bool,
    pub finished: bool,
    /// `MM:SS` or `H:MM:SS` in the chosen digits.
    pub display: String,
    /// Elapsed share of the countdown or phase, 0–1 (0 for the stopwatch).
    pub progress: f64,
    /// Remaining ms (countdown, Pomodoro) or elapsed ms (stopwatch).
    pub value_ms: u64,
    pub completed_work: u32,
    pub cycles: u32,
}

impl Timer {
    pub fn countdown(ms: u64) -> Self {
        Self::with(Mode::Countdown, ms.clamp(1000, MAX_COUNTDOWN_MS))
    }

    pub fn stopwatch() -> Self {
        Self::with(Mode::Stopwatch, 0)
    }

    pub fn pomodoro(cfg: PomodoroConfig) -> Self {
        let cfg = cfg.clamped();
        let mut t = Self::with(Mode::Pomodoro, cfg.phase_ms(Phase::Work));
        t.pomodoro = cfg;
        t
    }

    fn with(mode: Mode, total_ms: u64) -> Self {
        Self {
            mode,
            phase: Phase::Work,
            total_ms,
            accumulated_ms: 0,
            started_at: None,
            completed_work: 0,
            finished: false,
            pomodoro: PomodoroConfig::default(),
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn is_running(&self) -> bool {
        self.started_at.is_some()
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    pub fn elapsed(&self, now: u64) -> u64 {
        self.accumulated_ms + self.started_at.map_or(0, |s| now.saturating_sub(s))
    }

    /// Remaining time of a countdown or Pomodoro phase (0 for the stopwatch).
    pub fn remaining(&self, now: u64) -> u64 {
        match self.mode {
            Mode::Stopwatch => 0,
            _ => self.total_ms.saturating_sub(self.elapsed(now)),
        }
    }

    pub fn start(&mut self, now: u64) {
        if self.started_at.is_none() && !self.finished {
            self.started_at = Some(now);
        }
    }

    pub fn pause(&mut self, now: u64) {
        if let Some(s) = self.started_at.take() {
            self.accumulated_ms += now.saturating_sub(s);
        }
    }

    pub fn toggle(&mut self, now: u64) {
        if self.is_running() {
            self.pause(now);
        } else {
            self.start(now);
        }
    }

    /// Back to the start of the countdown or current phase, paused.
    pub fn reset(&mut self) {
        self.accumulated_ms = 0;
        self.started_at = None;
        self.finished = false;
    }

    /// Add time to a countdown or phase (e.g. "+1 min"); also revives a
    /// finished countdown.
    pub fn add(&mut self, ms: u64) {
        if self.mode == Mode::Stopwatch {
            return;
        }
        self.total_ms = (self.total_ms + ms).min(MAX_COUNTDOWN_MS);
        self.finished = false;
    }

    /// Advance the state; call regularly while running.
    pub fn tick(&mut self, now: u64) -> Option<Event> {
        if !self.is_running() || self.mode == Mode::Stopwatch || self.remaining(now) > 0 {
            return None;
        }
        match self.mode {
            Mode::Countdown => {
                self.pause(now);
                self.accumulated_ms = self.total_ms;
                self.finished = true;
                Some(Event::Finished)
            }
            Mode::Pomodoro => Some(self.next_phase(now)),
            Mode::Stopwatch => None,
        }
    }

    /// End the current Pomodoro phase now and move to the next one.
    pub fn skip(&mut self, now: u64) -> Option<Event> {
        (self.mode == Mode::Pomodoro).then(|| self.next_phase(now))
    }

    fn next_phase(&mut self, now: u64) -> Event {
        let from = self.phase;
        if from == Phase::Work {
            self.completed_work += 1;
        }
        let to = next_phase(from, self.completed_work, self.pomodoro.cycles);
        self.phase = to;
        self.total_ms = self.pomodoro.phase_ms(to);
        self.accumulated_ms = 0;
        self.started_at = self.pomodoro.auto_start.then_some(now);
        Event::PhaseChanged {
            from,
            to,
            auto_started: self.pomodoro.auto_start,
        }
    }

    pub fn snapshot(&self, now: u64, digits: Digits) -> Snapshot {
        let value_ms = match self.mode {
            Mode::Stopwatch => self.elapsed(now),
            _ => self.remaining(now),
        };
        let progress = if self.total_ms == 0 {
            0.0
        } else {
            (self.elapsed(now).min(self.total_ms) as f64) / (self.total_ms as f64)
        };
        Snapshot {
            mode: self.mode,
            phase: self.phase,
            running: self.is_running(),
            finished: self.finished,
            display: digits.apply(&format_clock(value_ms, self.mode != Mode::Stopwatch)),
            progress,
            value_ms,
            completed_work: self.completed_work,
            cycles: self.pomodoro.cycles,
        }
    }
}

/// Phase after `from`, given how many work sessions are done.
pub fn next_phase(from: Phase, completed_work: u32, cycles: u32) -> Phase {
    match from {
        Phase::Work if completed_work > 0 && completed_work.is_multiple_of(cycles.max(1)) => {
            Phase::LongBreak
        }
        Phase::Work => Phase::ShortBreak,
        Phase::ShortBreak | Phase::LongBreak => Phase::Work,
    }
}

/// `MM:SS`, or `H:MM:SS` from one hour. A countdown rounds up (it shows
/// `00:01` until the last millisecond is gone); a stopwatch rounds down.
pub fn format_clock(ms: u64, round_up: bool) -> String {
    let secs = if round_up {
        ms.div_ceil(1000)
    } else {
        ms / 1000
    };
    let (h, m, s) = (secs / 3600, (secs / 60) % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Parse a duration typed by the user: `25` (minutes), `1:30` (m:s),
/// `1:00:00` (h:m:s), or units `90s`, `10m`, `2h`, `1h30m`. Arabic-Indic
/// digits are accepted. `None` for zero, nonsense or more than 24 hours.
pub fn parse_duration(input: &str) -> Option<u64> {
    let s: String = input
        .trim()
        .chars()
        .map(|c| match c {
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            '٫' | '،' => ':',
            c => c.to_ascii_lowercase(),
        })
        .filter(|c| !c.is_whitespace())
        .collect();
    if s.is_empty() {
        return None;
    }
    let ms = if s.contains(':') {
        let parts: Vec<u64> = s
            .split(':')
            .map(|p| p.parse::<u64>().ok())
            .collect::<Option<_>>()?;
        match parts.as_slice() {
            [m, sec] if *sec < 60 => (m * 60 + sec) * 1000,
            [h, m, sec] if *m < 60 && *sec < 60 => (h * 3600 + m * 60 + sec) * 1000,
            _ => return None,
        }
    } else if s.chars().all(|c| c.is_ascii_digit()) {
        s.parse::<u64>().ok()? * 60_000
    } else {
        let mut total = 0u64;
        let mut num = String::new();
        for c in s.chars() {
            if c.is_ascii_digit() {
                num.push(c);
                continue;
            }
            let n: u64 = num.parse().ok()?;
            num.clear();
            total += match c {
                'h' => n * 3_600_000,
                'm' => n * 60_000,
                's' => n * 1000,
                _ => return None,
            };
        }
        if !num.is_empty() {
            return None;
        }
        total
    };
    (ms > 0 && ms <= MAX_COUNTDOWN_MS).then_some(ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_runs_pauses_and_finishes() {
        let mut t = Timer::countdown(5_000);
        assert!(!t.is_running());
        assert_eq!(t.tick(0), None, "not started");
        t.start(1_000);
        assert_eq!(t.remaining(3_000), 3_000);
        t.pause(3_000);
        assert_eq!(t.remaining(60_000), 3_000, "paused time does not count");
        t.start(10_000);
        assert_eq!(t.tick(12_999), None);
        assert_eq!(t.snapshot(12_999, Digits::Latin).display, "00:01");
        assert_eq!(t.tick(13_000), Some(Event::Finished));
        assert!(t.is_finished() && !t.is_running());
        assert_eq!(t.tick(14_000), None, "only once");
        t.start(15_000);
        assert!(!t.is_running(), "a finished countdown does not restart");
        t.add(60_000);
        assert!(!t.is_finished());
        assert_eq!(t.remaining(15_000), 60_000);
        t.reset();
        assert_eq!(t.remaining(0), 65_000);
    }

    #[test]
    fn countdown_is_clamped() {
        assert_eq!(Timer::countdown(0).remaining(0), 1000);
        assert_eq!(Timer::countdown(u64::MAX).remaining(0), MAX_COUNTDOWN_MS);
    }

    #[test]
    fn stopwatch_counts_up() {
        let mut t = Timer::stopwatch();
        t.toggle(0);
        assert_eq!(t.tick(10_000_000), None);
        let s = t.snapshot(61_500, Digits::Latin);
        assert_eq!(s.display, "01:01");
        assert_eq!(s.value_ms, 61_500);
        assert_eq!(s.progress, 0.0);
        t.toggle(61_500);
        assert!(!t.is_running());
        t.add(1000);
        assert_eq!(t.elapsed(99_999_999), 61_500);
        assert_eq!(t.skip(0), None);
    }

    #[test]
    fn pomodoro_cycles() {
        let cfg = PomodoroConfig {
            work_min: 25,
            short_break_min: 5,
            long_break_min: 15,
            cycles: 2,
            auto_start: false,
        };
        let mut t = Timer::pomodoro(cfg);
        let mut now = 0;
        let mut phases = Vec::new();
        for _ in 0..5 {
            t.start(now);
            now += t.remaining(now);
            match t.tick(now) {
                Some(Event::PhaseChanged {
                    to, auto_started, ..
                }) => {
                    assert!(!auto_started);
                    assert!(!t.is_running(), "waits for the user");
                    phases.push(to);
                }
                other => panic!("unexpected {other:?}"),
            }
        }
        assert_eq!(
            phases,
            [
                Phase::ShortBreak,
                Phase::Work,
                Phase::LongBreak,
                Phase::Work,
                Phase::ShortBreak
            ]
        );
        assert_eq!(t.snapshot(now, Digits::Latin).completed_work, 3);
        assert_eq!(t.remaining(now), 5 * 60_000);
    }

    #[test]
    fn pomodoro_auto_start_and_skip() {
        let mut t = Timer::pomodoro(PomodoroConfig {
            auto_start: true,
            ..Default::default()
        });
        t.start(0);
        assert_eq!(
            t.skip(1_000),
            Some(Event::PhaseChanged {
                from: Phase::Work,
                to: Phase::ShortBreak,
                auto_started: true
            })
        );
        assert!(t.is_running());
        assert_eq!(t.remaining(1_000), 5 * 60_000);
        assert_eq!(t.phase(), Phase::ShortBreak);
        let snap = t.snapshot(1_000 + 150_000, Digits::Latin);
        assert!((snap.progress - 0.5).abs() < 1e-9);
    }

    #[test]
    fn pomodoro_config_is_clamped() {
        let t = Timer::pomodoro(PomodoroConfig {
            work_min: 0,
            short_break_min: 999,
            long_break_min: 0,
            cycles: 0,
            auto_start: false,
        });
        assert_eq!(t.remaining(0), 60_000);
        assert_eq!(t.snapshot(0, Digits::Latin).cycles, 1);
    }

    #[test]
    fn phase_order() {
        assert_eq!(next_phase(Phase::Work, 1, 4), Phase::ShortBreak);
        assert_eq!(next_phase(Phase::Work, 4, 4), Phase::LongBreak);
        assert_eq!(next_phase(Phase::Work, 8, 4), Phase::LongBreak);
        assert_eq!(next_phase(Phase::ShortBreak, 1, 4), Phase::Work);
        assert_eq!(next_phase(Phase::LongBreak, 4, 4), Phase::Work);
        assert_eq!(
            next_phase(Phase::Work, 1, 0),
            Phase::LongBreak,
            "cycles 0 acts as 1"
        );
    }

    #[test]
    fn clock_format() {
        assert_eq!(format_clock(0, true), "00:00");
        assert_eq!(format_clock(1, true), "00:01");
        assert_eq!(format_clock(1, false), "00:00");
        assert_eq!(format_clock(25 * 60_000, true), "25:00");
        assert_eq!(format_clock(3_600_000 + 61_000, false), "1:01:01");
        let t = Timer::countdown(90_000);
        assert_eq!(t.snapshot(0, Digits::ArabicIndic).display, "٠١:٣٠");
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("25"), Some(25 * 60_000));
        assert_eq!(parse_duration(" 1:30 "), Some(90_000));
        assert_eq!(parse_duration("1:00:00"), Some(3_600_000));
        assert_eq!(parse_duration("90s"), Some(90_000));
        assert_eq!(parse_duration("1h30m"), Some(5_400_000));
        assert_eq!(parse_duration("2H"), Some(7_200_000));
        assert_eq!(parse_duration("١٠"), Some(600_000), "Arabic-Indic digits");
        assert_eq!(parse_duration("0"), None);
        assert_eq!(parse_duration("1:75"), None);
        assert_eq!(parse_duration("abc"), None);
        assert_eq!(parse_duration("10x"), None);
        assert_eq!(parse_duration("5m3"), None);
        assert_eq!(parse_duration("25h"), None, "more than 24 hours");
        assert_eq!(parse_duration(""), None);
    }

    #[test]
    fn snapshot_serializes() {
        let v = serde_json::to_value(Timer::stopwatch().snapshot(0, Digits::Latin)).expect("json");
        assert_eq!(v["mode"], "stopwatch");
        assert_eq!(v["phase"], "work");
        let e = serde_json::to_value(Event::Finished).expect("json");
        assert_eq!(e["kind"], "finished");
    }
}
