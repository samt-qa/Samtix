//! Single instance via a named mutex (PowerToys `src/common/utils/appMutex.h`).

use ::windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use ::windows::Win32::System::Threading::CreateMutexW;
use ::windows::core::HSTRING;

use super::os_err;
use crate::Result;

/// Owns the instance mutex; released when dropped (or when the process ends).
#[derive(Debug)]
pub struct InstanceGuard {
    handle: HANDLE,
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        // SAFETY: `handle` was returned by CreateMutexW and is closed once.
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

/// `Ok(None)` when another runner of the same user session already runs.
pub fn acquire_single_instance() -> Result<Option<InstanceGuard>> {
    // `Local\` scopes the mutex to the current logon session.
    let name = HSTRING::from(format!("Local\\{}-runner", samtix_core::brand::APP_ID));
    // SAFETY: valid name; default security attributes. GetLastError is read
    // immediately after CreateMutexW, as documented.
    unsafe {
        let handle = CreateMutexW(None, false, &name).map_err(os_err)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return Ok(None);
        }
        Ok(Some(InstanceGuard { handle }))
    }
}
