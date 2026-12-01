//! File logging with daily rotation. Nothing is ever sent over the network.
//! Level comes from `SAMTIX_LOG` (`error|warn|info|debug|trace`, default `info`).

use std::path::Path;

use tracing::level_filters::LevelFilter;
use tracing_appender::rolling::{RollingFileAppender, Rotation};

/// Keep the returned value alive for the life of the process.
pub struct LogGuard;

pub fn init(dir: &Path) -> Option<LogGuard> {
    let level = std::env::var("SAMTIX_LOG")
        .ok()
        .and_then(|l| l.parse::<LevelFilter>().ok())
        .unwrap_or(LevelFilter::INFO);

    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("runner")
        .filename_suffix("log")
        .max_log_files(7)
        .build(dir)
        .ok()?;

    tracing_subscriber::fmt()
        .with_writer(appender)
        .with_ansi(false)
        .with_max_level(level)
        .with_target(false)
        .try_init()
        .ok()?;

    std::panic::set_hook(Box::new(|info| {
        tracing::error!("panic: {info}");
    }));
    Some(LogGuard)
}
