//! Start with Windows through the per-user `Run` key (no admin needed), or
//! the package's startup task in the Microsoft Store build.
//! PowerToys uses a scheduled task (`auto_start_helper.cpp`) so it can start
//! elevated; that variant is used here only when "run as administrator" is on
//! and is planned together with the installer (Phase 5).

use ::windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use ::windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use ::windows::core::{HSTRING, w};

use std::path::Path;

use super::event_loop::NativePlatform;
use crate::{Autostart, ExplorerMenu, PlatformError, Result};

const RUN_KEY: ::windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

fn value_name() -> HSTRING {
    HSTRING::from(samtix_core::brand::APP_ID)
}

fn check(e: WIN32_ERROR) -> Result<()> {
    if e.is_ok() {
        Ok(())
    } else {
        Err(PlatformError::Os(e.to_hresult().message()))
    }
}

/// Delete the `Run` value (a missing value is not an error).
pub(crate) fn remove() -> Result<()> {
    let name = value_name();
    // SAFETY: valid key and value names.
    let e = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, &name) };
    if e == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        check(e)
    }
}

impl Autostart for NativePlatform {
    fn autostart_enabled(&self) -> Result<bool> {
        if crate::store::is_store() {
            return super::store::startup_enabled();
        }
        let name = value_name();
        // SAFETY: querying only the size (no data buffer); strings are valid.
        let e = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                &name,
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            )
        };
        if e == ERROR_FILE_NOT_FOUND {
            return Ok(false);
        }
        check(e).map(|()| true)
    }

    fn set_autostart(&mut self, enabled: bool) -> Result<()> {
        if crate::store::is_store() {
            return super::store::set_startup(enabled);
        }
        if !enabled {
            return remove();
        }
        let name = value_name();
        let exe = std::env::current_exe()?;
        let cmd = format!("\"{}\" --autostart", exe.display());
        let data = super::wide(&cmd);
        // SAFETY: `data` is a NUL-terminated UTF-16 buffer and the byte count
        // passed matches its length.
        let e = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN_KEY,
                &name,
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                (data.len() * 2) as u32,
            )
        };
        check(e)
    }
}

impl ExplorerMenu for NativePlatform {
    fn sync_explorer_menu(
        &mut self,
        want: bool,
        report: Box<dyn FnOnce(crate::shell_menu::modern_menu::Status) + Send>,
    ) {
        use crate::shell_menu::modern_menu::{self, Status};
        let dir = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(Path::to_path_buf));
        let spawned = std::thread::Builder::new()
            .name("explorer-menu".into())
            .spawn(move || {
                let status = match dir {
                    Some(dir) => modern_menu::sync(want, &dir)
                        .unwrap_or_else(|e| Status::Unavailable(e.to_string())),
                    None => Status::Unavailable("cannot locate the Samtix folder".into()),
                };
                report(status);
            });
        if let Err(e) = spawned {
            tracing::error!("cannot start the Explorer menu thread: {e}");
        }
    }
}
