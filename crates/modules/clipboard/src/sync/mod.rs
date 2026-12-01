//! Local clipboard sync between the user's own PCs.
//!
//! Off by default. Nothing leaves the local network: PCs find each other by
//! UDP broadcast on the local subnet, only private/link-local addresses are
//! accepted, and every item travels over a Noise session that only paired
//! PCs can complete (see [`session`]). Pairing needs a 6-digit code shown on
//! one PC and typed on the other ([`pair`]).
//!
//! Ports (Windows Firewall asks once per program the first time it listens):
//! UDP 47850 discovery and TCP 47851 items (the runner, `samtix.exe`, only
//! while sync is on); UDP 47852 and TCP 47853 while a pairing code is shown
//! (the settings app, `samtix-settings.exe`).

pub mod identity;
pub mod pair;
pub mod service;
pub mod session;

pub use identity::{FileKeys, FixedKeys, Identity, Keys, Peer};
pub use service::{Ports, SyncService};

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("network: {0}")]
    Io(#[from] std::io::Error),
    #[error("encryption: {0}")]
    Noise(String),
    #[error("the other PC is not paired")]
    Rejected,
    #[error("wrong pairing code")]
    WrongCode,
    #[error("no PC is showing a pairing code on this network")]
    NotFound,
    #[error("message: {0}")]
    Proto(#[from] samtix_clipboard_core::proto::ProtoError),
    #[error("key storage: {0}")]
    Storage(String),
}

impl SyncError {
    pub(crate) fn noise(e: snow::Error) -> Self {
        Self::Noise(e.to_string())
    }
}

/// Unix time in milliseconds.
pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
