//! System Info window: the device's details, collected once per request by
//! `sysinfo.ps1` (read-only CIM/WMI queries; about two seconds) and shown
//! as-is by the page, which formats every value.

use serde::Serialize;
use serde_json::{Value, json};
use tauri::State;

use crate::common::{CmdResult, Common, Config};
use samtix_module_utilities::system_info;
use samtix_platform::thermal;

#[cfg(windows)]
const SCRIPT: &str = include_str!("sysinfo.ps1");

#[derive(Debug, Serialize)]
pub struct SiStartup {
    #[serde(flatten)]
    pub common: Common,
    pub settings: Value,
}

#[tauri::command(async)]
pub fn si_startup(cfg: State<'_, Config>) -> SiStartup {
    SiStartup {
        common: cfg.common(),
        settings: cfg.module(system_info::ID, system_info::default_settings()),
    }
}

/// Windows PowerShell from the system folder (not whatever `PATH` finds).
#[cfg(windows)]
fn powershell() -> std::path::PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    std::path::PathBuf::from(root).join("System32\\WindowsPowerShell\\v1.0\\powershell.exe")
}

#[cfg(windows)]
fn run_script() -> Result<String, String> {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut child = Command::new(powershell())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(SCRIPT.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.trim_start_matches('\u{feff}').trim().to_owned())
}

#[cfg(not(windows))]
fn run_script() -> Result<String, String> {
    Err("not supported on this system".into())
}

/// The last line that parses as a JSON object (PowerShell may print
/// warnings before it).
fn parse(text: &str) -> CmdResult<Value> {
    text.lines()
        .rev()
        .find_map(|l| {
            serde_json::from_str::<Value>(l.trim())
                .ok()
                .filter(Value::is_object)
        })
        .ok_or_else(|| "no device details were returned".to_owned())
}

#[tauri::command(async)]
pub fn si_collect() -> CmdResult<Value> {
    parse(&run_script()?)
}

/// Temperatures now. Hard disks are included: the window is open only
/// while someone is looking at it.
#[tauri::command(async)]
pub fn si_sensors() -> Value {
    json!({
        "gpus": thermal::gpus().iter().map(|g| json!({
            "name": g.name,
            "celsius": g.celsius,
            "fan_rpm": g.fan_rpm,
            "power_percent": g.power_percent,
        })).collect::<Vec<_>>(),
        "disks": thermal::disks(true).iter().map(|d| json!({
            "index": d.index,
            "celsius": d.celsius,
            "life_used": d.life_used,
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_takes_the_json_line() {
        let v = parse("WARNING: something\n{\"os\":{\"name\":\"Windows\"}}\n").expect("json");
        assert_eq!(v["os"]["name"], "Windows");
        assert!(parse("nothing here").is_err());
        assert!(parse("[1,2]").is_err());
    }

    #[test]
    #[ignore = "live: runs PowerShell (about two seconds)"]
    fn collects_this_pc() {
        let v = si_collect().expect("collect");
        assert!(v["cpu"].as_array().is_some_and(|a| !a.is_empty()), "{v}");
        assert!(v["memory"]["total"].as_u64().unwrap_or(0) > 0);
    }
}
