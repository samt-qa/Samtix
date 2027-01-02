//! Windows implementation (Win32 via the `windows` crate).
//!
//! Behaviour derived from PowerToys:
//! - `src/runner/main.cpp`            — single-instance mutex, elevation restart
//! - `src/runner/tray_icon.cpp`       — tray icon, `TaskbarCreated`, context menu
//! - `src/runner/centralized_hotkeys.cpp` — `RegisterHotKey` on the runner window
//! - `src/runner/auto_start_helper.cpp`   — start with Windows
//! - `src/runner/restart_elevated.cpp`    — "run as administrator"

pub(crate) mod always_on_top;
mod autostart;
pub(crate) mod clip_formats;
pub(crate) mod clip_indicator;
pub(crate) mod clip_paste;
pub(crate) mod clip_popup;
pub(crate) mod clip_window;
pub(crate) mod clipboard;
pub(crate) mod closed_windows;
pub(crate) mod color_picker;
pub(crate) mod dpapi;
pub(crate) mod drop_shelf;
mod event_loop;
pub(crate) mod fsops;
mod icon;
mod instance;
mod keys;
pub(crate) mod modern_menu;
pub(crate) mod perf;
pub(crate) mod perf_bar;
pub(crate) mod ports;
pub(crate) mod screenshot;
pub(crate) mod shell_ext;
pub(crate) mod shell_menu;
pub(crate) mod sound;
pub(crate) mod store;
pub(crate) mod test_edit;
pub(crate) mod text_io;
pub(crate) mod thermal;
pub(crate) mod user_session;

use std::path::{Path, PathBuf};

use ::windows::Win32::Foundation::{CloseHandle, HANDLE};
use ::windows::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use ::windows::Win32::System::Com::CoTaskMemFree;
use ::windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use ::windows::Win32::UI::Shell::{
    FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellExecuteW,
};
use ::windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use ::windows::core::{HSTRING, PCWSTR, w};

use crate::{PlatformError, Result};

pub use event_loop::{NativePlatform, ProxyInner};
pub use instance::{InstanceGuard, acquire_single_instance};

pub(crate) fn os_err(e: ::windows::core::Error) -> PlatformError {
    PlatformError::Os(e.message())
}

/// `%APPDATA%\Samt\Samtix`
pub fn config_dir() -> Result<PathBuf> {
    // SAFETY: valid known-folder id; the returned buffer is freed below with
    // CoTaskMemFree as the API requires, after copying it into a String.
    let base = unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None)
            .map_err(os_err)?;
        let s = p.to_string();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map_err(|e| PlatformError::Os(e.to_string()))?
    };
    Ok(PathBuf::from(base)
        .join(samtix_core::brand::VENDOR_DIR)
        .join(samtix_core::brand::PRODUCT_DIR))
}

pub fn clipboard_text() -> Result<Option<String>> {
    clipboard::get_text()
}

pub fn remove_autostart() -> Result<()> {
    autostart::remove()
}

pub fn is_elevated() -> bool {
    let mut token = HANDLE::default();
    // SAFETY: pseudo-handle from GetCurrentProcess needs no closing; `token`
    // is closed below. The out buffer has the exact size of TOKEN_ELEVATION.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(std::ptr::from_mut(&mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

fn quote_arg(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '"']) {
        return a.to_owned();
    }
    format!("\"{}\"", a.replace('"', "\\\""))
}

fn shell_execute(verb: PCWSTR, file: &HSTRING, params: &HSTRING) -> Result<()> {
    // SAFETY: all strings are valid NUL-terminated wide strings that outlive
    // the call. ShellExecuteW returns a value > 32 on success.
    let r = unsafe { ShellExecuteW(None, verb, file, params, PCWSTR::null(), SW_SHOWNORMAL) };
    if r.0 as usize > 32 {
        Ok(())
    } else {
        Err(PlatformError::Os(format!(
            "ShellExecuteW failed ({})",
            r.0 as usize
        )))
    }
}

pub fn relaunch_elevated(args: &[String]) -> Result<bool> {
    if is_elevated() {
        return Ok(false);
    }
    let exe = std::env::current_exe()?;
    let params = args
        .iter()
        .map(|a| quote_arg(a))
        .collect::<Vec<_>>()
        .join(" ");
    match shell_execute(
        w!("runas"),
        &HSTRING::from(exe.as_os_str()),
        &HSTRING::from(params),
    ) {
        Ok(()) => Ok(true),
        // The user declined the UAC prompt: keep running unelevated.
        Err(e) => {
            tracing::warn!("elevated restart declined or failed: {e}");
            Ok(false)
        }
    }
}

pub fn open_path(path: &Path) -> Result<()> {
    shell_execute(
        w!("open"),
        &HSTRING::from(path.as_os_str()),
        &HSTRING::new(),
    )
}

/// Whether another program already owns `hotkey`. Registers it on this
/// thread for an instant and releases it again (same check PowerToys Settings
/// relies on through the runner's `RegisterHotKey` result).
pub fn hotkey_available(hotkey: &samtix_core::hotkey::Hotkey) -> Result<bool> {
    use ::windows::Win32::Foundation::ERROR_HOTKEY_ALREADY_REGISTERED;
    use ::windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
    const PROBE_ID: i32 = 0xBF00;
    let (mods, vk) = keys::split(hotkey);
    // SAFETY: a thread-level registration (no window) with a private id that is
    // released immediately below.
    match unsafe { RegisterHotKey(None, PROBE_ID, mods, vk) } {
        Ok(()) => {
            // SAFETY: same thread and id as the successful registration above.
            unsafe { UnregisterHotKey(None, PROBE_ID) }.map_err(os_err)?;
            Ok(true)
        }
        Err(e) if e.code() == ERROR_HOTKEY_ALREADY_REGISTERED.to_hresult() => Ok(false),
        Err(e) => Err(os_err(e)),
    }
}

/// NUL-terminated UTF-16.
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Copy `s` into a fixed wide buffer, truncating and NUL-terminating.
pub(crate) fn copy_wide<const N: usize>(dst: &mut [u16; N], s: &str) {
    let mut i = 0;
    for u in s.encode_utf16().take(N.saturating_sub(1)) {
        dst[i] = u;
        i += 1;
    }
    dst[i..].fill(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_dir_is_under_appdata() {
        let d = config_dir().expect("config dir");
        assert!(d.ends_with("Samt\\Samtix"), "{}", d.display());
    }

    #[test]
    fn copy_wide_truncates() {
        let mut buf = [1u16; 4];
        copy_wide(&mut buf, "abcdef");
        assert_eq!(buf, [b'a' as u16, b'b' as u16, b'c' as u16, 0]);
    }

    #[test]
    fn quoting() {
        assert_eq!(quote_arg("--x"), "--x");
        assert_eq!(quote_arg("a b"), "\"a b\"");
    }
}
