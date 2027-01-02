//! Port Inspector commands: list sockets with their processes, end a
//! process after the UI asked the user, restart elevated on request.

use std::collections::BTreeSet;

use samtix_module_utilities::port_inspector;
use samtix_platform::ports::{self, KillError};
use samtix_utilities_core::ports::{Filter, Risk, Row, SortKey, filter_and_sort, risk, rows};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::common::{CmdResult, Common, Config};

#[derive(Serialize)]
pub struct PiStartup {
    #[serde(flatten)]
    common: Common,
    settings: Value,
    elevated: bool,
    /// Whether a restart as administrator is offered (not in the Store build).
    can_elevate: bool,
}

#[derive(Serialize)]
pub struct Listing {
    rows: Vec<Row>,
    /// Rows before filtering.
    total: usize,
}

#[tauri::command(async)]
pub fn pi_startup(cfg: State<'_, Config>) -> PiStartup {
    PiStartup {
        common: cfg.common(),
        settings: cfg.module(port_inspector::ID, port_inspector::default_settings()),
        elevated: samtix_platform::is_elevated(),
        can_elevate: !samtix_platform::store::is_store(),
    }
}

/// Sockets and their processes, filtered and sorted.
#[tauri::command(async)]
pub fn pi_list(filter: Filter, sort: SortKey, descending: bool) -> CmdResult<Listing> {
    let sockets = ports::sockets().map_err(|e| e.to_string())?;
    let pids: Vec<u32> = sockets
        .iter()
        .map(|s| s.pid)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let procs = ports::processes(&pids).map_err(|e| e.to_string())?;
    let all = rows(&sockets, &procs);
    let total = all.len();
    Ok(Listing {
        rows: filter_and_sort(all, &filter, sort, descending),
        total,
    })
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "status")]
pub enum KillResult {
    Ended,
    /// Needs administrator rights (or the process is protected).
    AccessDenied {
        elevated: bool,
    },
    /// It already exited, or the id now belongs to another program.
    NotFound,
    /// Ending it would crash Windows: never done.
    Refused,
    Failed {
        error: String,
    },
}

/// End `pid`, which the UI showed as `name`. The UI has asked the user.
#[tauri::command(async)]
pub fn pi_kill(pid: u32, name: String) -> KillResult {
    let current = match ports::processes(&[pid]) {
        Ok(p) => p.into_iter().find(|p| p.pid == pid),
        Err(e) => {
            return KillResult::Failed {
                error: e.to_string(),
            };
        }
    };
    let Some(current) = current else {
        return KillResult::NotFound;
    };
    // The id may have been reused since the list was drawn.
    if !current.name.eq_ignore_ascii_case(&name) {
        return KillResult::NotFound;
    }
    if risk(pid, &current.name, &current.exe) == Risk::Critical {
        return KillResult::Refused;
    }
    match ports::end_process(pid) {
        Ok(()) => {
            tracing::info!(pid, name = %current.name, "process ended by the user");
            KillResult::Ended
        }
        Err(KillError::AccessDenied) => KillResult::AccessDenied {
            elevated: samtix_platform::is_elevated(),
        },
        Err(KillError::NotFound) => KillResult::NotFound,
        Err(e) => KillResult::Failed {
            error: e.to_string(),
        },
    }
}

/// Restart this window as administrator (UAC prompt). Only called after
/// the user clicked the button; returns whether the elevated copy started
/// (then this one exits).
#[tauri::command(async)]
pub fn pi_restart_elevated(app: AppHandle) -> bool {
    if samtix_platform::store::is_store() {
        return false;
    }
    let args = [
        "--page".to_owned(),
        "ports".to_owned(),
        crate::ELEVATED_RESTART.to_owned(),
    ];
    match samtix_platform::relaunch_elevated(&args) {
        Ok(true) => {
            app.exit(0);
            true
        }
        Ok(false) => false,
        Err(e) => {
            tracing::warn!("elevated restart failed: {e}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lists a listener this test opened, found by port like the UI does.
    #[test]
    fn finds_our_own_listener_by_port() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = l.local_addr().expect("addr").port();
        let listing = pi_list(
            Filter {
                query: port.to_string(),
                ..Filter::default()
            },
            SortKey::LocalPort,
            false,
        );
        if cfg!(windows) {
            let listing = listing.expect("list");
            assert!(listing.total >= listing.rows.len());
            let row = listing
                .rows
                .iter()
                .find(|r| r.local_port == port && r.listening)
                .expect("our listener");
            assert_eq!(row.pid, std::process::id());
        } else {
            assert!(listing.is_err());
        }
    }

    #[test]
    fn refuses_unknown_and_renamed_processes() {
        if cfg!(windows) {
            // An id no process has (ids are multiples of 4 on Windows).
            assert_eq!(pi_kill(u32::MAX - 2, "x.exe".into()), KillResult::NotFound);
            // Our own id under another name: treated as reused, nothing ended.
            assert_eq!(
                pi_kill(std::process::id(), "not-this.exe".into()),
                KillResult::NotFound
            );
        }
    }
}
