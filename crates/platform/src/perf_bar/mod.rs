//! Performance bar ("شريط الأداء"): a small always-on-top pill with live
//! CPU, memory, network, GPU and disk load.
//!
//! On Windows it is a native layered window with its own thread, message
//! loop and timer inside the runner (`windows/perf_bar.rs`): no WebView, a
//! few hundred KB of pixels and one PDH sample per refresh. The thread and
//! its counters exist only while the bar is shown.
//!
//! This file holds what does not touch the OS: the configuration, the texts
//! of each reading, the saved position and the colours; [`layout`] places
//! everything and [`raster`] draws the shapes and icons.

pub mod layout;
pub mod raster;

use std::path::{Path, PathBuf};
use std::time::Duration;

use samtix_core::i18n::{self, Direction, Localizer};

use crate::Rect;
use crate::perf::{Counters, Sample};

/// One reading of the bar, in its default order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Metric {
    Cpu,
    Memory,
    Network,
    Gpu,
    GpuTemp,
    Disk,
    DiskTemp,
}

impl Metric {
    pub const ALL: [Metric; 7] = [
        Metric::Cpu,
        Metric::Memory,
        Metric::Network,
        Metric::Gpu,
        Metric::GpuTemp,
        Metric::Disk,
        Metric::DiskTemp,
    ];

    /// Settings key suffix (`bar_<key>`).
    pub fn key(self) -> &'static str {
        match self {
            Metric::Cpu => "cpu",
            Metric::Memory => "memory",
            Metric::Network => "network",
            Metric::Gpu => "gpu",
            Metric::GpuTemp => "gpu_temp",
            Metric::Disk => "disk",
            Metric::DiskTemp => "disk_temp",
        }
    }

    /// Shown until the user chooses otherwise.
    pub fn on_by_default(self) -> bool {
        matches!(
            self,
            Metric::Cpu | Metric::Memory | Metric::Network | Metric::Gpu
        )
    }
}

pub const REFRESH_MIN_MS: u32 = 500;
pub const REFRESH_MAX_MS: u32 = 5000;
pub const REFRESH_DEFAULT_MS: u32 = 1000;

/// File (in the settings folder) that remembers where the bar was dragged.
pub const POSITION_FILE: &str = "perf-bar-window.json";

/// Everything the bar needs from the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarConfig {
    /// Shown readings, in logical order (mirrored on screen in RTL).
    pub metrics: Vec<Metric>,
    /// Small caption under each value.
    pub labels: bool,
    pub refresh_ms: u32,
    /// Clicks go to the window underneath; no drag, no close button.
    pub click_through: bool,
    /// UI language (`"ar"` or `"en"`).
    pub language: String,
    /// Settings folder, for [`POSITION_FILE`].
    pub state_dir: PathBuf,
}

impl Default for BarConfig {
    fn default() -> Self {
        Self {
            metrics: vec![Metric::Cpu, Metric::Memory, Metric::Network, Metric::Gpu],
            labels: true,
            refresh_ms: REFRESH_DEFAULT_MS,
            click_through: false,
            language: i18n::FALLBACK.to_owned(),
            state_dir: PathBuf::new(),
        }
    }
}

impl BarConfig {
    pub fn shows(&self, m: Metric) -> bool {
        self.metrics.contains(&m)
    }

    /// Refresh interval, clamped to 0.5–5 s.
    pub fn refresh(&self) -> Duration {
        Duration::from_millis(u64::from(
            self.refresh_ms.clamp(REFRESH_MIN_MS, REFRESH_MAX_MS),
        ))
    }

    /// Counters to read: hidden readings add none.
    pub fn counters(&self) -> Counters {
        Counters {
            cpu: self.shows(Metric::Cpu),
            network: self.shows(Metric::Network),
            gpu: self.shows(Metric::Gpu),
            disk: self.shows(Metric::Disk),
            gpu_temp: self.shows(Metric::GpuTemp),
            disk_temp: self.shows(Metric::DiskTemp),
        }
    }

    pub fn rtl(&self) -> bool {
        i18n::direction(&self.language) == Direction::Rtl
    }
}

/// How loaded a reading is: values turn amber from 70 % and red from 90 %.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Low,
    Mid,
    High,
}

pub fn level(percent: Option<f64>) -> Level {
    match percent {
        Some(v) if v >= 90.0 => Level::High,
        Some(v) if v >= 70.0 => Level::Mid,
        _ => Level::Low,
    }
}

/// Graphics cards run hotter than disks: they start to slow down around
/// 85–90 °C, NVMe disks around 70–80 °C.
pub fn temp_level(m: Metric, celsius: Option<f64>) -> Level {
    let (mid, high) = if m == Metric::DiskTemp {
        (60.0, 70.0)
    } else {
        (75.0, 85.0)
    };
    match celsius {
        Some(v) if v >= high => Level::High,
        Some(v) if v >= mid => Level::Mid,
        _ => Level::Low,
    }
}

/// `51°C`, Latin digits in both languages.
pub fn temp_text(celsius: Option<f64>) -> String {
    match celsius {
        Some(v) if v.is_finite() => format!("{}°C", v.round() as i64),
        _ => DASH.to_owned(),
    }
}

/// Shown for a reading that is not available (yet).
pub const DASH: &str = "–";

/// `42%`, Latin digits in both languages (values must read at a glance).
pub fn pct_text(v: Option<f64>) -> String {
    match v {
        Some(v) if v.is_finite() => format!("{}%", v.clamp(0.0, 100.0).round() as i64),
        _ => DASH.to_owned(),
    }
}

/// Network rate in bits per second: message id and the number to put in it.
pub fn rate_parts(bytes_per_sec: f64) -> (&'static str, String) {
    let b = (bytes_per_sec * 8.0).max(0.0);
    if b >= 1e9 {
        ("pb-gbps", format!("{:.1}", b / 1e9))
    } else if b >= 1e6 {
        ("pb-mbps", format!("{:.1}", b / 1e6))
    } else {
        ("pb-kbps", format!("{:.1}", b / 1e3))
    }
}

pub fn rate_text(loc: &Localizer, bytes_per_sec: Option<f64>) -> String {
    match bytes_per_sec {
        Some(v) if v.is_finite() => {
            let (id, value) = rate_parts(v);
            loc.t_args(id, &[("value", &value)])
        }
        _ => DASH.to_owned(),
    }
}

/// Whether `text` reads right to left, judged by its first strong letter
/// (like HTML's `dir="auto"`): "↑ 2.0 Mbps" stays left to right in Arabic.
pub fn starts_rtl(text: &str) -> bool {
    for c in text.chars() {
        let u = u32::from(c);
        if matches!(u, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF) {
            return true;
        }
        if c.is_alphabetic() {
            return false;
        }
    }
    false
}

/// What one reading shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemView {
    pub metric: Metric,
    pub value: String,
    /// Caption under the value; empty when captions are off.
    pub label: String,
    /// Tooltip.
    pub tip: String,
    pub level: Level,
    /// The widest value and caption this reading is expected to show; the
    /// layout reserves room for them so the bar does not jump every second.
    pub value_room: String,
    pub label_room: String,
}

/// The texts of every shown reading for `sample` (`None` before the first
/// one: dashes).
pub fn views(sample: Option<&Sample>, cfg: &BarConfig, loc: &Localizer) -> Vec<ItemView> {
    let s = sample.copied().unwrap_or_default();
    let have = sample.is_some();
    let caption = |id: &str| if cfg.labels { loc.t(id) } else { String::new() };
    let pct_room = "100%".to_owned();
    let rate_room = loc.t_args("pb-mbps", &[("value", "888.8")]);
    cfg.metrics
        .iter()
        .map(|&metric| match metric {
            Metric::Cpu | Metric::Gpu | Metric::Disk => {
                let (v, id) = match metric {
                    Metric::Cpu => (s.cpu, "pb-cpu"),
                    Metric::Gpu => (s.gpu, "pb-gpu"),
                    _ => (s.disk, "pb-disk"),
                };
                ItemView {
                    metric,
                    value: pct_text(v),
                    label: caption(id),
                    tip: loc.t(id),
                    level: level(v),
                    value_room: pct_room.clone(),
                    label_room: String::new(),
                }
            }
            Metric::GpuTemp | Metric::DiskTemp => {
                let (v, id, tip) = if metric == Metric::GpuTemp {
                    (s.gpu_temp, "pb-gpu", "pb-gpu-temp")
                } else {
                    (s.disk_temp, "pb-disk", "pb-disk-temp")
                };
                ItemView {
                    metric,
                    value: temp_text(v),
                    label: caption(id),
                    tip: loc.t(tip),
                    level: temp_level(metric, v),
                    value_room: "100°C".to_owned(),
                    label_room: String::new(),
                }
            }
            Metric::Memory => {
                let pct = (have && s.mem_total > 0)
                    .then_some(s.mem_used as f64 / s.mem_total as f64 * 100.0);
                const GB: f64 = 1024.0 * 1024.0 * 1024.0;
                let tip = if have && s.mem_total > 0 {
                    loc.t_args(
                        "pb-memory-detail",
                        &[
                            ("used", &format!("{:.1}", s.mem_used as f64 / GB)),
                            ("total", &format!("{:.0}", s.mem_total as f64 / GB)),
                        ],
                    )
                } else {
                    loc.t("pb-memory")
                };
                ItemView {
                    metric,
                    value: pct_text(pct),
                    label: caption("pb-memory"),
                    tip,
                    level: level(pct),
                    value_room: pct_room.clone(),
                    label_room: String::new(),
                }
            }
            Metric::Network => {
                let down = rate_text(loc, s.net_rx);
                let up = rate_text(loc, s.net_tx);
                let label = if cfg.labels {
                    loc.t_args("pb-upload", &[("value", &up)])
                } else {
                    String::new()
                };
                let label_room = if cfg.labels {
                    loc.t_args("pb-upload", &[("value", &rate_room)])
                } else {
                    String::new()
                };
                ItemView {
                    metric,
                    tip: format!(
                        "{}: {down} · {}: {up}",
                        loc.t("pb-download"),
                        loc.t("pb-upload-title")
                    ),
                    value: down,
                    label,
                    level: Level::Low,
                    value_room: rate_room.clone(),
                    label_room,
                }
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Colours
// ---------------------------------------------------------------------------

/// Colours of the bar (`0xRRGGBB`), as in the old web version.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub bg: u32,
    /// Opacity of the pill.
    pub bg_alpha: f32,
    /// Border and separators (already mixed over `bg`).
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub icon: u32,
    pub mid: u32,
    pub high: u32,
}

/// `a` mixed over `b` at `t` (0–1).
pub fn mix(b: u32, a: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let x = ((a >> s) & 0xFF) as f32;
        let y = ((b >> s) & 0xFF) as f32;
        ((x * t + y * (1.0 - t)).round() as u32).min(255) << s
    };
    ch(16) | ch(8) | ch(0)
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        let bg = 0x24_23_28;
        Palette {
            bg,
            bg_alpha: 0.9,
            border: mix(bg, 0xFF_FF_FF, 0.1),
            text: 0xF2_F2_F4,
            muted: 0xB4_B2_BA,
            icon: 0xD4_B4_65,
            mid: 0xF2_C1_4E,
            high: 0xFF_8A_80,
        }
    } else {
        let bg = 0xFA_FA_FC;
        Palette {
            bg,
            bg_alpha: 0.92,
            border: mix(bg, 0x00_00_00, 0.08),
            text: 0x1A_1A_1A,
            muted: 0x5F_5F_66,
            icon: 0x8A_15_38,
            mid: 0xB0_76_00,
            high: 0xC4_2B_1C,
        }
    }
}

impl Palette {
    pub fn value_color(&self, l: Level) -> u32 {
        match l {
            Level::Low => self.text,
            Level::Mid => self.mid,
            Level::High => self.high,
        }
    }
}

// ---------------------------------------------------------------------------
// Position
// ---------------------------------------------------------------------------

/// Read the saved top-left corner (physical pixels).
pub fn load_position(dir: &Path) -> Option<(i32, i32)> {
    let text = std::fs::read_to_string(dir.join(POSITION_FILE)).ok()?;
    parse_position(&text)
}

pub fn save_position(dir: &Path, (x, y): (i32, i32)) -> std::io::Result<()> {
    std::fs::write(dir.join(POSITION_FILE), format!("{{\"x\":{x},\"y\":{y}}}"))
}

/// `{"x": -1200, "y": 40}` → `(-1200, 40)`. Tolerates spaces and decimals.
fn parse_position(text: &str) -> Option<(i32, i32)> {
    let num = |key: &str| -> Option<i32> {
        let at = text.find(&format!("\"{key}\""))? + key.len() + 2;
        let rest = text[at..].trim_start().strip_prefix(':')?.trim_start();
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')))
            .unwrap_or(rest.len());
        let v: f64 = rest[..end].parse().ok()?;
        (v.is_finite() && v.abs() < 1e7).then_some(v.round() as i32)
    };
    Some((num("x")?, num("y")?))
}

/// Keep a window of `size` at `pos` inside `area` (pulled back in when it
/// sticks out; aligned to the top-left when it is larger than the area).
pub fn clamp_into(pos: (i32, i32), size: (i32, i32), area: Rect) -> (i32, i32) {
    let fit = |p: i32, len: i32, start: i32, avail: i32| {
        let max = start + (avail - len).max(0);
        p.clamp(start, max)
    };
    (
        fit(pos.0, size.0, area.x, area.width),
        fit(pos.1, size.1, area.y, area.height),
    )
}

/// Where the bar first appears: centred near the top of `area`.
pub fn top_center(size: (i32, i32), area: Rect, dpi: u32) -> (i32, i32) {
    (
        area.x + (area.width - size.0) / 2,
        area.y + crate::picker::scale(12, dpi),
    )
}

// ---------------------------------------------------------------------------
// Control
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub use crate::windows::perf_bar::{hide, is_shown, show, toggle, update};

#[cfg(not(windows))]
mod unsupported {
    use super::BarConfig;
    use crate::{PlatformError, Result};

    pub fn show(_cfg: BarConfig) -> Result<()> {
        Err(PlatformError::Unsupported)
    }

    pub fn toggle(_cfg: BarConfig) -> Result<bool> {
        Err(PlatformError::Unsupported)
    }

    pub fn update(_cfg: BarConfig) {}

    pub fn hide() {}

    pub fn is_shown() -> bool {
        false
    }
}

#[cfg(not(windows))]
pub use unsupported::{hide, is_shown, show, toggle, update};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_and_percentages() {
        assert_eq!(level(None), Level::Low);
        assert_eq!(level(Some(69.9)), Level::Low);
        assert_eq!(level(Some(70.0)), Level::Mid);
        assert_eq!(level(Some(90.0)), Level::High);
        assert_eq!(pct_text(Some(41.6)), "42%");
        assert_eq!(pct_text(Some(140.0)), "100%");
        assert_eq!(pct_text(None), DASH);
        assert_eq!(pct_text(Some(f64::NAN)), DASH);
    }

    #[test]
    fn network_rates_use_bits_and_latin_digits() {
        assert_eq!(rate_parts(0.0), ("pb-kbps", "0.0".to_owned()));
        assert_eq!(rate_parts(1_500.0), ("pb-kbps", "12.0".to_owned()));
        assert_eq!(rate_parts(250_000.0), ("pb-mbps", "2.0".to_owned()));
        assert_eq!(rate_parts(200_000_000.0), ("pb-gbps", "1.6".to_owned()));
        let ar = Localizer::new("ar");
        assert_eq!(rate_text(&ar, Some(250_000.0)), "2.0 Mbps");
        assert_eq!(rate_text(&ar, None), DASH);
    }

    #[test]
    fn config_refresh_and_counters() {
        let mut c = BarConfig::default();
        assert_eq!(c.refresh(), Duration::from_millis(1000));
        c.refresh_ms = 10;
        assert_eq!(c.refresh(), Duration::from_millis(500));
        c.refresh_ms = 99_999;
        assert_eq!(c.refresh(), Duration::from_secs(5));
        assert_eq!(
            c.counters(),
            Counters {
                cpu: true,
                network: true,
                gpu: true,
                disk: false,
                gpu_temp: false,
                disk_temp: false,
            }
        );
        c.metrics = vec![Metric::Memory];
        let none = c.counters();
        assert!(!none.cpu && !none.network && !none.gpu && !none.disk);
        assert!(!c.rtl());
        c.language = "ar".into();
        assert!(c.rtl());
    }

    #[test]
    fn views_follow_the_settings() {
        let loc = Localizer::new("en");
        let mut cfg = BarConfig::default();
        let before = views(None, &cfg, &loc);
        assert_eq!(before.len(), 4);
        assert!(before.iter().all(|v| v.value == DASH), "{before:?}");
        let s = Sample {
            cpu: Some(95.0),
            mem_used: 8 << 30,
            mem_total: 16 << 30,
            net_rx: Some(125_000.0),
            net_tx: Some(1_000.0),
            gpu: Some(71.0),
            disk: None,
            gpu_temp: Some(51.4),
            disk_temp: Some(70.0),
        };
        let v = views(Some(&s), &cfg, &loc);
        assert_eq!(v[0].value, "95%");
        assert_eq!(v[0].level, Level::High);
        assert_eq!(v[0].label, "CPU");
        assert_eq!(v[1].value, "50%");
        assert_eq!(v[1].tip, "Memory: 8.0 of 16 GB");
        assert_eq!(v[2].value, "1.0 Mbps");
        assert_eq!(v[2].label, "↑ 8.0 Kbps");
        assert_eq!(v[2].tip, "Download: 1.0 Mbps · Upload: 8.0 Kbps");
        assert_eq!(v[3].level, Level::Mid);
        cfg.labels = false;
        cfg.metrics = vec![Metric::Disk];
        let v = views(Some(&s), &cfg, &loc);
        assert_eq!(
            (v.len(), v[0].value.as_str(), v[0].label.as_str()),
            (1, DASH, "")
        );
        cfg.metrics = vec![Metric::GpuTemp, Metric::DiskTemp];
        let v = views(Some(&s), &cfg, &loc);
        assert_eq!((v[0].value.as_str(), v[0].level), ("51°C", Level::Low));
        // Disks count as hot much earlier than graphics cards.
        assert_eq!((v[1].value.as_str(), v[1].level), ("70°C", Level::High));
        assert_eq!(temp_level(Metric::GpuTemp, Some(70.0)), Level::Low);
        assert_eq!(temp_text(None), DASH);
        // Every id exists in both languages (no raw ids on screen).
        for lang in ["en", "ar"] {
            let loc = Localizer::new(lang);
            for id in [
                "pb-cpu",
                "pb-memory",
                "pb-gpu",
                "pb-disk",
                "pb-gpu-temp",
                "pb-disk-temp",
                "pb-download",
                "pb-upload-title",
                "pb-nothing",
                "pb-close",
            ] {
                assert_ne!(loc.t(id), id, "{lang}");
            }
            assert!(!loc.t_args("pb-upload", &[("value", "x")]).contains("pb-"));
        }
    }

    #[test]
    fn direction_of_captions() {
        assert!(starts_rtl("المعالج"));
        assert!(!starts_rtl("↑ 2.0 Mbps"));
        assert!(!starts_rtl("CPU"));
        assert!(!starts_rtl("12%"));
        assert!(starts_rtl("12 ميغا"));
    }

    #[test]
    fn colours() {
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.5), 0x808080);
        let l = palette(false);
        assert_eq!(l.value_color(Level::High), 0xC42B1C);
        assert_ne!(palette(true).bg, l.bg);
    }

    #[test]
    fn position_round_trips() {
        let dir = tempdir();
        assert_eq!(load_position(&dir), None);
        save_position(&dir, (-1200, 40)).expect("save");
        assert_eq!(load_position(&dir), Some((-1200, 40)));
        assert_eq!(parse_position(r#"{ "x" : 12.6, "y": -3 }"#), Some((13, -3)));
        assert_eq!(parse_position(r#"{"x":1}"#), None);
        assert_eq!(parse_position("garbage"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn tempdir() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "samtix-perfbar-test-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("temp dir");
        d
    }

    #[test]
    fn positions_are_kept_on_screen() {
        let area = Rect {
            x: -1920,
            y: 0,
            width: 1920,
            height: 1040,
        };
        assert_eq!(clamp_into((-1000, 100), (400, 50), area), (-1000, 100));
        assert_eq!(clamp_into((-100, -20), (400, 50), area), (-400, 0));
        assert_eq!(clamp_into((-5000, 2000), (400, 50), area), (-1920, 990));
        // Larger than the area: top-left.
        assert_eq!(clamp_into((10, 10), (4000, 50), area), (-1920, 10));
        assert_eq!(top_center((400, 50), area, 144), (-1160, 18));
    }
}
