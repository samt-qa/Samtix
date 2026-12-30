//! Live system load for the performance bar: CPU, memory, network, GPU and
//! disk. Windows reads the PDH counters (`windows/perf.rs`); elsewhere every
//! value is missing and the bar shows dashes.

use std::time::Duration;

/// The GPU counter (`GPU Engine(*)`, one instance per engine and process)
/// is by far the most expensive one to collect, so it is read at most this
/// often, whatever the refresh interval.
pub const GPU_EVERY: Duration = Duration::from_secs(3);

/// Which counters a [`Sampler`] reads. Memory is always read (one cheap
/// call); a counter that is off costs nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counters {
    pub cpu: bool,
    pub network: bool,
    pub gpu: bool,
    pub disk: bool,
    /// Temperatures (`crate::thermal`), read every few seconds on their own
    /// thread.
    pub gpu_temp: bool,
    pub disk_temp: bool,
}

impl Counters {
    pub const ALL: Counters = Counters {
        cpu: true,
        network: true,
        gpu: true,
        disk: true,
        gpu_temp: true,
        disk_temp: true,
    };
}

/// One reading. `None` means the counter is not available (or, right after
/// start, has no rate yet).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Sample {
    /// Percent, 0–100.
    pub cpu: Option<f64>,
    /// Bytes.
    pub mem_used: u64,
    pub mem_total: u64,
    /// Bytes per second, all network adapters.
    pub net_rx: Option<f64>,
    pub net_tx: Option<f64>,
    /// Percent of the busiest GPU engine type, like Task Manager.
    pub gpu: Option<f64>,
    /// Percent of time the disks were busy.
    pub disk: Option<f64>,
    /// Degrees Celsius of the hottest graphics card and disk.
    pub gpu_temp: Option<f64>,
    pub disk_temp: Option<f64>,
}

#[cfg(windows)]
pub use crate::windows::perf::Sampler;

/// Stand-in where no counters are read.
#[cfg(not(windows))]
#[derive(Debug)]
pub struct Sampler;

#[cfg(not(windows))]
impl Sampler {
    pub fn new() -> crate::Result<Self> {
        Ok(Self)
    }

    pub fn with(_counters: Counters) -> crate::Result<Self> {
        Ok(Self)
    }

    pub fn sample(&mut self) -> Sample {
        Sample::default()
    }
}

/// GPU load from the `GPU Engine(*)` instances
/// (`pid_<n>_luid_<a>_<b>_phys_<p>_eng_<e>_engtype_<type>`): add up the
/// processes per engine, then take the busiest engine, as Task Manager does.
pub fn gpu_busy(instances: &[(String, f64)]) -> f64 {
    let mut per_engine: std::collections::HashMap<&str, f64> = std::collections::HashMap::new();
    for (name, v) in instances {
        let engine = name.find("_luid_").map_or(name.as_str(), |i| &name[i..]);
        *per_engine.entry(engine).or_default() += v;
    }
    per_engine
        .values()
        .copied()
        .fold(0.0, f64::max)
        .clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_takes_the_busiest_engine() {
        let v = vec![
            (
                "pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_3D".to_owned(),
                20.0,
            ),
            (
                "pid_2_luid_0x0_0x1_phys_0_eng_0_engtype_3D".to_owned(),
                15.0,
            ),
            (
                "pid_2_luid_0x0_0x1_phys_0_eng_3_engtype_VideoDecode".to_owned(),
                30.0,
            ),
        ];
        assert_eq!(gpu_busy(&v), 35.0);
        assert_eq!(gpu_busy(&[]), 0.0);
        let over = vec![(
            "pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_3D".to_owned(),
            180.0,
        )];
        assert_eq!(gpu_busy(&over), 100.0);
    }

    #[test]
    #[ignore = "prints live readings"]
    fn live_readings() {
        let mut s = Sampler::new().expect("sampler");
        for _ in 0..2 {
            std::thread::sleep(std::time::Duration::from_secs(1));
            println!("{:?}", s.sample());
        }
    }

    #[test]
    fn sampler_reads_only_what_it_was_asked_for() {
        let none = Counters {
            cpu: false,
            network: false,
            gpu: false,
            disk: false,
            gpu_temp: false,
            disk_temp: false,
        };
        let mut s = Sampler::with(none).expect("sampler");
        std::thread::sleep(std::time::Duration::from_millis(100));
        let v = s.sample();
        assert_eq!((v.cpu, v.net_rx, v.gpu, v.disk), (None, None, None, None));
        assert_eq!((v.gpu_temp, v.disk_temp), (None, None));
        if cfg!(windows) {
            assert!(v.mem_total > 0, "{v:?}");
        }
    }

    #[test]
    fn sampler_reads_memory() {
        let mut s = Sampler::new().expect("sampler");
        let v = s.sample();
        if cfg!(windows) {
            assert!(v.mem_total > 0 && v.mem_used <= v.mem_total, "{v:?}");
        }
    }
}
