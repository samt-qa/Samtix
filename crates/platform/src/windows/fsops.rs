//! `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING`: one call, never
//! replaces. PowerRename goes through `IFileOperation` instead
//! (`lib/PowerRenameManager.cpp`), which is far heavier per item.

use std::io;
use std::path::Path;

use ::windows::Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW};
use ::windows::core::HSTRING;

pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    let from = HSTRING::from(from.as_os_str());
    let to = HSTRING::from(to.as_os_str());
    // SAFETY: both paths are NUL-terminated wide strings that outlive the
    // call. Flags 0 = same volume only, fail if the target exists.
    unsafe { MoveFileExW(&from, &to, MOVE_FILE_FLAGS(0)) }.map_err(|e| {
        // HRESULT_FROM_WIN32: the low 16 bits are the Win32 error code, which
        // io::Error maps to a kind (ERROR_ALREADY_EXISTS → AlreadyExists).
        let code = e.code().0;
        if (code as u32) & 0xFFFF_0000 == 0x8007_0000 {
            io::Error::from_raw_os_error(code & 0xFFFF)
        } else {
            io::Error::other(e.message())
        }
    })
}
