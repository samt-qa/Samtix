//! Measurement harness for the native performance bar: a process that shows
//! the bar (default readings, click-through, position saved in a throwaway
//! folder) or keeps it hidden, then sleeps, for sampling with `Get-Process`.
//!
//! ```powershell
//! cargo run --release -p samtix-platform --example perf_bar_cost -- shown 40
//! cargo run --release -p samtix-platform --example perf_bar_cost -- hidden 40
//! cargo run --release -p samtix-platform --example perf_bar_cost -- no-gpu 40
//! cargo run --release -p samtix-platform --example perf_bar_cost -- temps 40
//! ```

use std::time::Duration;

use samtix_platform::perf_bar::{self, BarConfig, Metric};

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "shown".into());
    let secs: u64 = args.next().and_then(|s| s.parse().ok()).unwrap_or(40);
    let dir = std::env::temp_dir().join(format!("samtix-perfbar-bench-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    println!("pid {} mode {mode} for {secs} s", std::process::id());
    if mode != "hidden" {
        let mut cfg = BarConfig {
            click_through: true,
            state_dir: dir.clone(),
            ..BarConfig::default()
        };
        if mode == "no-gpu" {
            cfg.metrics.retain(|m| *m != Metric::Gpu);
        }
        if mode == "temps" {
            cfg.metrics.extend([Metric::GpuTemp, Metric::DiskTemp]);
        }
        if let Err(e) = perf_bar::show(cfg) {
            eprintln!("show: {e}");
            return;
        }
    }
    std::thread::sleep(Duration::from_secs(secs));
    perf_bar::hide();
    let _ = std::fs::remove_dir_all(&dir);
}
