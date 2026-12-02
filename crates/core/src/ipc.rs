//! Messages exchanged between the settings app (or a second runner instance)
//! and the runner. Wire format: one JSON object per line (UTF-8, `\n`).
//!
//! Behaviour derived from PowerToys `src/runner/settings_window.cpp`
//! (`dispatch_json_action_to_module`, `send_json_config_to_module`): the settings
//! UI writes a file and tells the runner which module changed; the runner
//! re-reads it and applies it live, without a restart.
//!
//! The transport (named pipe / local socket) lives in `samtix-platform::ipc`.

use serde::{Deserialize, Serialize};

/// Bump when the wire format changes incompatibly.
pub const PROTOCOL_VERSION: u32 = 1;

/// Upper bound for one line, protects the runner from garbage input.
pub const MAX_MESSAGE_LEN: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IpcMessage {
    /// `general.json` changed (language, theme, enabled modules, startup...).
    GeneralSettingsChanged,
    /// `<module>.json` changed.
    ModuleSettingsChanged { module: String },
    /// Enable/disable a module (runner persists it in `general.json`).
    SetModuleEnabled { module: String, enabled: bool },
    /// Bring up the settings window, optionally on a given page.
    OpenSettings { page: Option<String> },
    /// Ask the runner to exit (used by the installer/updater).
    Quit,
    /// Show a Windows notification from the tray icon (used by tool windows
    /// that have no icon of their own, e.g. the timers).
    Notify { title: String, body: String },
    /// Run one of a tool's actions, as its shortcut would (the "Quick
    /// access" buttons of the settings Home page). Ignored while the tool is
    /// off.
    RunAction { module: String, action: String },
    /// Liveness check; no effect.
    Ping,
}

#[derive(Debug, thiserror::Error)]
pub enum IpcError {
    #[error("message too long ({0} bytes)")]
    TooLong(usize),
    #[error("malformed message: {0}")]
    Malformed(#[from] serde_json::Error),
}

/// Serialize to one line including the trailing `\n`.
pub fn encode(msg: &IpcMessage) -> Result<String, IpcError> {
    let mut s = serde_json::to_string(msg)?;
    if s.len() > MAX_MESSAGE_LEN {
        return Err(IpcError::TooLong(s.len()));
    }
    s.push('\n');
    Ok(s)
}

pub fn decode(line: &str) -> Result<IpcMessage, IpcError> {
    if line.len() > MAX_MESSAGE_LEN {
        return Err(IpcError::TooLong(line.len()));
    }
    Ok(serde_json::from_str(line.trim())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_all() {
        let msgs = [
            IpcMessage::GeneralSettingsChanged,
            IpcMessage::ModuleSettingsChanged {
                module: "color_picker".into(),
            },
            IpcMessage::SetModuleEnabled {
                module: "always_on_top".into(),
                enabled: false,
            },
            IpcMessage::OpenSettings { page: None },
            IpcMessage::Quit,
            IpcMessage::Ping,
            IpcMessage::Notify {
                title: "Samtix".into(),
                body: "انتهى الوقت".into(),
            },
        ];
        for m in msgs {
            let line = encode(&m).expect("encode");
            assert!(line.ends_with('\n'));
            assert_eq!(line.matches('\n').count(), 1);
            assert_eq!(decode(&line).expect("decode"), m);
        }
    }

    #[test]
    fn stable_wire_format() {
        let line = encode(&IpcMessage::ModuleSettingsChanged {
            module: "rename".into(),
        })
        .expect("encode");
        assert_eq!(
            line,
            "{\"type\":\"module_settings_changed\",\"module\":\"rename\"}\n"
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode("hello").is_err());
        assert!(decode("{\"type\":\"nope\"}").is_err());
        assert!(matches!(
            decode(&"x".repeat(MAX_MESSAGE_LEN + 1)),
            Err(IpcError::TooLong(_))
        ));
    }
}
