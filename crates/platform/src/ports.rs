//! Port Inspector: the system's TCP/UDP tables and the processes that own
//! them. Rows, search and risk rules are in `samtix_utilities_core::ports`.

pub use samtix_utilities_core::ports::{ProcessInfo, Socket};

/// Why a process could not be ended.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KillError {
    /// Needs administrator rights (or the process is protected).
    #[error("access denied")]
    AccessDenied,
    /// The process has already exited.
    #[error("the process is not running")]
    NotFound,
    #[error("not supported on this operating system yet")]
    Unsupported,
    #[error("{0}")]
    Other(String),
}

#[cfg(windows)]
pub use crate::windows::ports::{end_process, processes, sockets};

#[cfg(not(windows))]
pub use self::unsupported::*;

#[cfg(not(windows))]
mod unsupported {
    use super::{KillError, ProcessInfo, Socket};
    use crate::{PlatformError, Result};

    pub fn sockets() -> Result<Vec<Socket>> {
        Err(PlatformError::Unsupported)
    }
    pub fn processes(_with_path: &[u32]) -> Result<Vec<ProcessInfo>> {
        Err(PlatformError::Unsupported)
    }
    pub fn end_process(_pid: u32) -> std::result::Result<(), KillError> {
        Err(KillError::Unsupported)
    }
}
