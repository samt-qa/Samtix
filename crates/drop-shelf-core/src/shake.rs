//! Recognizing a "shake" of the mouse while something is being dragged.
//!
//! A shake is a quick left-right zig-zag: the pointer changes horizontal
//! direction several times, each stroke at least `min_stroke` pixels long,
//! all within `window_ms`. Small jitter (shorter than a stroke) never counts,
//! and slow back-and-forth movement (one change every second, say while
//! looking for a folder) falls out of the time window.
//!
//! [`DragTracker`] only feeds the detector while the left button is held and
//! the pointer has left the system drag rectangle, i.e. while a drag is in
//! progress; plain movement costs one comparison.

use std::collections::VecDeque;

/// How easily a shake opens the shelf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sensitivity {
    Low,
    #[default]
    Medium,
    High,
}

impl Sensitivity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            _ => None,
        }
    }

    /// Detection thresholds at 96 DPI.
    pub fn params(self) -> ShakeParams {
        match self {
            Self::Low => ShakeParams {
                min_stroke: 60,
                reversals: 5,
                window_ms: 800,
            },
            Self::Medium => ShakeParams {
                min_stroke: 40,
                reversals: 4,
                window_ms: 800,
            },
            Self::High => ShakeParams {
                min_stroke: 25,
                reversals: 3,
                window_ms: 900,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShakeParams {
    /// Shortest stroke (pixels) that counts as a change of direction.
    pub min_stroke: i32,
    /// Direction changes needed within `window_ms`.
    pub reversals: usize,
    pub window_ms: u64,
}

impl ShakeParams {
    /// The same thresholds for a screen at `dpi`.
    pub fn scaled(self, dpi: u32) -> Self {
        let dpi = i64::from(dpi.max(48));
        Self {
            min_stroke: ((i64::from(self.min_stroke) * dpi + 48) / 96) as i32,
            ..self
        }
    }
}

/// Quiet time after a shake was recognized, so one long shake opens the
/// shelf once.
pub const COOLDOWN_MS: u64 = 1_200;

#[derive(Debug, Clone)]
pub struct ShakeDetector {
    params: ShakeParams,
    /// Current horizontal direction: -1, 0 (not decided yet) or +1.
    dir: i8,
    /// Where the current stroke started (dir 0) or its furthest point.
    extreme: i32,
    last_t: Option<u64>,
    reversals: VecDeque<u64>,
    cooldown_until: u64,
}

impl ShakeDetector {
    pub fn new(params: ShakeParams) -> Self {
        Self {
            params,
            dir: 0,
            extreme: 0,
            last_t: None,
            reversals: VecDeque::new(),
            cooldown_until: 0,
        }
    }

    pub fn params(&self) -> ShakeParams {
        self.params
    }

    /// Forget the current movement (not the cooldown).
    pub fn reset(&mut self) {
        self.dir = 0;
        self.last_t = None;
        self.reversals.clear();
    }

    /// Feed one pointer position (`t` in milliseconds, any monotonic
    /// clock). Returns `true` once when a shake is recognized.
    pub fn feed(&mut self, x: i32, _y: i32, t: u64) -> bool {
        let stale = self
            .last_t
            .is_none_or(|last| t < last || t - last > self.params.window_ms);
        self.last_t = Some(t);
        if stale {
            self.dir = 0;
            self.extreme = x;
            self.reversals.clear();
            return false;
        }
        let stroke = self.params.min_stroke.max(1);
        match self.dir {
            0 => {
                if (x - self.extreme).abs() >= stroke {
                    self.dir = if x > self.extreme { 1 } else { -1 };
                    self.extreme = x;
                }
            }
            d => {
                let further = if d > 0 {
                    x > self.extreme
                } else {
                    x < self.extreme
                };
                if further {
                    self.extreme = x;
                } else if (self.extreme - x).abs() >= stroke {
                    self.dir = -d;
                    self.extreme = x;
                    self.reversals.push_back(t);
                }
            }
        }
        while self
            .reversals
            .front()
            .is_some_and(|&r| t.saturating_sub(r) > self.params.window_ms)
        {
            self.reversals.pop_front();
        }
        if self.reversals.len() >= self.params.reversals && t >= self.cooldown_until {
            self.reset();
            self.cooldown_until = t + COOLDOWN_MS;
            return true;
        }
        false
    }
}

/// Follows the left mouse button and feeds the [`ShakeDetector`] only while
/// a drag is in progress (button held, pointer moved past the drag
/// threshold).
#[derive(Debug, Clone)]
pub struct DragTracker {
    detector: ShakeDetector,
    /// Half-size of the rectangle the pointer must leave to start a drag.
    threshold: (i32, i32),
    down: Option<(i32, i32)>,
    dragging: bool,
}

impl DragTracker {
    pub fn new(params: ShakeParams, threshold: (i32, i32)) -> Self {
        Self {
            detector: ShakeDetector::new(params),
            threshold: (threshold.0.max(1), threshold.1.max(1)),
            down: None,
            dragging: false,
        }
    }

    pub fn button_down(&mut self, x: i32, y: i32) {
        self.down = Some((x, y));
        self.dragging = false;
        self.detector.reset();
    }

    pub fn button_up(&mut self) {
        self.down = None;
        self.dragging = false;
        self.detector.reset();
    }

    /// Whether a drag is in progress.
    pub fn dragging(&self) -> bool {
        self.dragging
    }

    /// The pointer moved. Returns `true` when a shake is recognized.
    pub fn moved(&mut self, x: i32, y: i32, t: u64) -> bool {
        let Some((dx0, dy0)) = self.down else {
            return false;
        };
        if !self.dragging {
            if (x - dx0).abs() < self.threshold.0 && (y - dy0).abs() < self.threshold.1 {
                return false;
            }
            self.dragging = true;
        }
        self.detector.feed(x, y, t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Zig-zag of `n` strokes of `amp` pixels, `step_ms` per sample, 5
    /// samples per stroke. Returns the time index of the first `true`.
    fn zigzag(d: &mut ShakeDetector, n: usize, amp: i32, stroke_ms: u64, t0: u64) -> Option<u64> {
        let mut t = t0;
        let mut x = 500;
        let mut dir = 1;
        for _ in 0..n {
            for _ in 0..5 {
                x += dir * amp / 5;
                t += stroke_ms / 5;
                if d.feed(x, 300, t) {
                    return Some(t);
                }
            }
            dir = -dir;
        }
        None
    }

    #[test]
    fn quick_shake_is_recognized() {
        let mut d = ShakeDetector::new(Sensitivity::Medium.params());
        assert!(!d.feed(500, 300, 1_000));
        assert!(zigzag(&mut d, 8, 80, 100, 1_000).is_some());
    }

    #[test]
    fn small_jitter_is_ignored() {
        let mut d = ShakeDetector::new(Sensitivity::Medium.params());
        d.feed(500, 300, 0);
        // 20 px strokes are shorter than the 40 px minimum.
        assert_eq!(zigzag(&mut d, 30, 20, 60, 0), None);
    }

    #[test]
    fn slow_back_and_forth_is_ignored() {
        let mut d = ShakeDetector::new(Sensitivity::Medium.params());
        d.feed(500, 300, 0);
        // One stroke per 600 ms: never 4 changes within 800 ms.
        assert_eq!(zigzag(&mut d, 20, 200, 600, 0), None);
    }

    #[test]
    fn straight_drag_is_not_a_shake() {
        let mut d = ShakeDetector::new(Sensitivity::High.params());
        for i in 0..200 {
            assert!(!d.feed(i * 10, 300, i as u64 * 8));
        }
    }

    #[test]
    fn sensitivity_changes_the_threshold() {
        // 30 px strokes: enough for High, not for Medium or Low.
        let run = |s: Sensitivity| {
            let mut d = ShakeDetector::new(s.params());
            d.feed(500, 300, 0);
            zigzag(&mut d, 12, 30, 80, 0).is_some()
        };
        assert!(run(Sensitivity::High));
        assert!(!run(Sensitivity::Medium));
        assert!(!run(Sensitivity::Low));
        assert!(Sensitivity::Low.params().reversals > Sensitivity::High.params().reversals);
    }

    #[test]
    fn one_long_shake_fires_once() {
        let mut d = ShakeDetector::new(Sensitivity::High.params());
        d.feed(500, 300, 0);
        let mut fired = 0;
        let mut t = 0;
        let mut x = 500;
        let mut dir = 1;
        // 1 s of continuous shaking (shorter than cooldown + a new shake).
        for _ in 0..10 {
            for _ in 0..5 {
                x += dir * 12;
                t += 20;
                if d.feed(x, 300, t) {
                    fired += 1;
                }
            }
            dir = -dir;
        }
        assert_eq!(fired, 1);
    }

    #[test]
    fn pause_resets_the_count() {
        let p = Sensitivity::Medium.params();
        let mut d = ShakeDetector::new(p);
        d.feed(500, 300, 0);
        // Three strokes (two changes), a long pause, then three more.
        assert_eq!(zigzag(&mut d, 3, 80, 100, 0), None);
        assert_eq!(zigzag(&mut d, 3, 80, 100, 5_000), None);
    }

    #[test]
    fn scaled_for_dpi() {
        let p = Sensitivity::Medium.params();
        assert_eq!(p.scaled(96), p);
        assert_eq!(p.scaled(192).min_stroke, 80);
        assert_eq!(p.scaled(144).min_stroke, 60);
    }

    #[test]
    fn tracker_only_counts_while_dragging() {
        let mut tr = DragTracker::new(Sensitivity::High.params(), (4, 4));
        // No button: shaking does nothing.
        let mut t = 0;
        let mut fired = false;
        for i in 0..40 {
            t += 20;
            let x = if i % 4 < 2 { 500 } else { 560 };
            fired |= tr.moved(x, 300, t);
        }
        assert!(!fired);
        assert!(!tr.dragging());

        // Button down, tiny movement: not a drag yet.
        tr.button_down(500, 300);
        assert!(!tr.moved(502, 301, t + 10));
        assert!(!tr.dragging());

        // Real drag with a shake.
        let mut x = 500;
        let mut dir = 1;
        for _ in 0..12 {
            for _ in 0..4 {
                x += dir * 15;
                t += 20;
                fired |= tr.moved(x, 300, t);
            }
            dir = -dir;
        }
        assert!(tr.dragging());
        assert!(fired);

        tr.button_up();
        assert!(!tr.dragging());
    }
}
