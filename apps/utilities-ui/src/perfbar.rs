//! Performance bar: a small always-on-top strip with live CPU, memory,
//! network, GPU and disk load. A thread samples the PDH counters
//! (`samtix_platform::perf`) while the window is open and sends each
//! reading to the page; it also re-reads the settings so switches made in
//! Settings apply at once. The window remembers where it was dragged.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use samtix_module_utilities::system_info;
use samtix_platform::perf::{Sample, Sampler};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, State};

use crate::common::{Common, Config};

pub const LABEL: &str = "perf-bar";
/// Logical size before the page measures itself.
pub const INITIAL_SIZE: (f64, f64) = (420.0, 52.0);
const POSITION_FILE: &str = "perf-bar-window.json";
const SETTINGS_EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Default)]
pub struct BarState {
    running: AtomicBool,
    position: Mutex<Option<(i32, i32)>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct Position {
    x: i32,
    y: i32,
}

fn position_file(dir: &Path) -> PathBuf {
    dir.join(POSITION_FILE)
}

impl BarState {
    pub fn load(dir: &Path) -> Self {
        let pos = std::fs::read(position_file(dir))
            .ok()
            .and_then(|b| serde_json::from_slice::<Position>(&b).ok())
            .map(|p| (p.x, p.y));
        Self {
            running: AtomicBool::new(false),
            position: Mutex::new(pos),
        }
    }

    pub fn position(&self) -> Option<(i32, i32)> {
        *self.position.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_position(&self, x: i32, y: i32) {
        *self.position.lock().unwrap_or_else(PoisonError::into_inner) = Some((x, y));
    }

    pub fn save_position(&self, dir: &Path) {
        if let Some((x, y)) = self.position() {
            let json = serde_json::to_vec(&Position { x, y }).unwrap_or_default();
            if let Err(e) = std::fs::write(position_file(dir), json) {
                tracing::warn!("perf bar: cannot save the position: {e}");
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct BarSample {
    pub cpu: Option<f64>,
    pub mem_used: u64,
    pub mem_total: u64,
    pub net_rx: Option<f64>,
    pub net_tx: Option<f64>,
    pub gpu: Option<f64>,
    pub disk: Option<f64>,
}

impl From<Sample> for BarSample {
    fn from(s: Sample) -> Self {
        Self {
            cpu: s.cpu,
            mem_used: s.mem_used,
            mem_total: s.mem_total,
            net_rx: s.net_rx,
            net_tx: s.net_tx,
            gpu: s.gpu,
            disk: s.disk,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PbStartup {
    #[serde(flatten)]
    pub common: Common,
    pub settings: Value,
}

fn settings(cfg: &Config) -> Value {
    cfg.module(system_info::ID, system_info::default_settings())
}

fn refresh(settings: &Value) -> Duration {
    let ms = settings
        .get("bar_refresh_ms")
        .and_then(Value::as_u64)
        .unwrap_or(1000)
        .clamp(500, 5000);
    Duration::from_millis(ms)
}

fn click_through(settings: &Value) -> bool {
    settings
        .get("bar_click_through")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

#[tauri::command(async)]
pub fn pb_startup(cfg: State<'_, Config>) -> PbStartup {
    PbStartup {
        common: cfg.common(),
        settings: settings(&cfg),
    }
}

/// The page measured its content: fit the window to it (logical pixels).
#[tauri::command(async)]
pub fn pb_resize(app: AppHandle, width: f64, height: f64) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let size = LogicalSize::new(width.clamp(80.0, 1600.0), height.clamp(28.0, 200.0));
        let _ = w.set_size(size);
    }
}

/// Sample until the window closes. One thread per open window.
pub fn spawn_sampler(app: AppHandle) {
    let state = app.state::<BarState>();
    if state.running.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let cfg = app.state::<Config>().inner().clone();
        let mut sampler = match Sampler::new() {
            Ok(s) => Some(s),
            Err(e) => {
                tracing::error!("perf bar: counters unavailable: {e}");
                None
            }
        };
        let mut current = settings(&cfg);
        let mut through = click_through(&current);
        let mut last_settings = Instant::now();
        if let Some(w) = app.get_webview_window(LABEL) {
            let _ = w.set_ignore_cursor_events(through);
        }
        loop {
            std::thread::sleep(refresh(&current));
            let Some(w) = app.get_webview_window(LABEL) else {
                break;
            };
            if last_settings.elapsed() >= SETTINGS_EVERY {
                last_settings = Instant::now();
                let fresh = settings(&cfg);
                if fresh != current {
                    current = fresh;
                    let _ = w.emit("pb-settings", &current);
                    let now = click_through(&current);
                    if now != through {
                        through = now;
                        let _ = w.set_ignore_cursor_events(through);
                    }
                }
            }
            let sample = sampler.as_mut().map(Sampler::sample).unwrap_or_default();
            let _ = w.emit("pb-sample", BarSample::from(sample));
        }
        app.state::<BarState>()
            .running
            .store(false, Ordering::SeqCst);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_is_clamped() {
        assert_eq!(refresh(&serde_json::json!({})), Duration::from_millis(1000));
        assert_eq!(
            refresh(&serde_json::json!({"bar_refresh_ms": 10})),
            Duration::from_millis(500)
        );
        assert_eq!(
            refresh(&serde_json::json!({"bar_refresh_ms": 99_999})),
            Duration::from_millis(5000)
        );
    }

    #[test]
    fn position_round_trips() {
        let dir = tempfile::tempdir().expect("dir");
        let s = BarState::load(dir.path());
        assert_eq!(s.position(), None);
        s.set_position(-1200, 40);
        s.save_position(dir.path());
        assert_eq!(BarState::load(dir.path()).position(), Some((-1200, 40)));
    }
}
