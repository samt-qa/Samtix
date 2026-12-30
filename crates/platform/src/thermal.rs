//! Temperatures of the graphics cards and disks, for the performance bar and
//! the System Info window. Only what Windows itself offers without a kernel
//! driver or administrator rights (`windows/thermal.rs`); processor and
//! board sensors need a driver and are not read.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// Temperatures change slowly: they are read this often, whatever the
/// refresh interval of the bar.
pub const EVERY: Duration = Duration::from_secs(3);

/// One graphics card. `None`: the driver does not report the reading.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GpuReading {
    pub name: String,
    /// Degrees Celsius.
    pub celsius: Option<f64>,
    pub fan_rpm: Option<u32>,
    /// Percent of the card's power limit.
    pub power_percent: Option<f64>,
}

/// One physical disk.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DiskReading {
    /// Number in `\\.\PhysicalDrive<n>`.
    pub index: u32,
    pub celsius: Option<f64>,
    /// Percent of the rated life already used (NVMe only; may pass 100).
    pub life_used: Option<u8>,
}

#[cfg(windows)]
pub use crate::windows::thermal::{disks, gpus};

#[cfg(not(windows))]
pub fn gpus() -> Vec<GpuReading> {
    Vec::new()
}

#[cfg(not(windows))]
pub fn disks(_spinning: bool) -> Vec<DiskReading> {
    Vec::new()
}

/// A believable temperature: drivers without a sensor report 0 or nonsense.
pub fn plausible(celsius: f64) -> Option<f64> {
    (celsius > 0.0 && celsius < 150.0).then_some(celsius)
}

pub fn hottest(values: impl IntoIterator<Item = Option<f64>>) -> Option<f64> {
    values.into_iter().flatten().reduce(f64::max)
}

/// The hottest graphics card and disk.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hottest {
    pub gpu: Option<f64>,
    pub disk: Option<f64>,
}

/// Reads temperatures on its own thread, so a slow disk never holds up the
/// bar. The thread ends when this is dropped.
#[derive(Debug)]
pub struct Watcher {
    latest: Arc<Mutex<Hottest>>,
    /// Dropping it wakes and ends the thread.
    _stop: mpsc::Sender<()>,
}

impl Watcher {
    pub fn start(gpu: bool, disk: bool) -> std::io::Result<Self> {
        let latest = Arc::new(Mutex::new(Hottest::default()));
        let (stop, stopped) = mpsc::channel::<()>();
        let out = Arc::clone(&latest);
        std::thread::Builder::new()
            .name("samtix-thermal".into())
            .spawn(move || {
                loop {
                    let now = Hottest {
                        gpu: gpu
                            .then(gpus)
                            .and_then(|v| hottest(v.iter().map(|g| g.celsius))),
                        // Asking a hard disk again and again could keep it
                        // from going to sleep.
                        disk: disk
                            .then(|| disks(false))
                            .and_then(|v| hottest(v.iter().map(|d| d.celsius))),
                    };
                    *out.lock().unwrap_or_else(PoisonError::into_inner) = now;
                    if stopped.recv_timeout(EVERY) != Err(RecvTimeoutError::Timeout) {
                        break;
                    }
                }
            })?;
        Ok(Self {
            latest,
            _stop: stop,
        })
    }

    pub fn latest(&self) -> Hottest {
        *self.latest.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_sensors_are_not_zero_degrees() {
        assert_eq!(plausible(0.0), None);
        assert_eq!(plausible(-273.0), None);
        assert_eq!(plausible(6553.5), None);
        assert_eq!(plausible(44.4), Some(44.4));
        assert_eq!(hottest([None, Some(40.0), Some(51.0)]), Some(51.0));
        assert_eq!(hottest([None, None]), None);
    }

    #[test]
    fn watcher_reads_only_what_it_was_asked_for_and_stops() {
        let w = Watcher::start(false, false).expect("thread");
        let latest = Arc::downgrade(&w.latest);
        assert_eq!(w.latest(), Hottest::default());
        drop(w);
        for _ in 0..100 {
            if latest.strong_count() == 0 {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("the thread is still running");
    }

    #[test]
    #[ignore = "prints live readings"]
    fn thermal_live() {
        let t = std::time::Instant::now();
        println!("{:#?} {:?}", gpus(), t.elapsed());
        let t = std::time::Instant::now();
        println!("{:#?} {:?}", disks(true), t.elapsed());
    }
}
