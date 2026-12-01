//! `MoveFileExW` without `MOVEFILE_REPLACE_EXISTING`: one call, never
//! replaces. PowerRename goes through `IFileOperation` instead
//! (`lib/PowerRenameManager.cpp`), which is far heavier per item.
//!
//! Recycle Bin: `SHFileOperationW(FO_DELETE)` with `FOF_ALLOWUNDO`;
//! `FOF_WANTNUKEWARNING` keeps Windows' own warning when an item cannot go to
//! the bin and would be deleted for good.

use std::io;
use std::path::Path;

use ::windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, MOVE_FILE_FLAGS,
    MoveFileExW,
};
// `GetDriveTypeW` results (WinBase.h).
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
use ::windows::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOCONFIRMMKDIR, FOF_WANTNUKEWARNING,
    SHFILEOPSTRUCTW, SHFileOperationW,
};
use ::windows::core::{HSTRING, PCWSTR, w};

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

pub fn move_to_recycle_bin(path: &Path) -> io::Result<()> {
    let abs = std::path::absolute(path)?;
    if !abs.exists() {
        return Err(io::Error::from(io::ErrorKind::NotFound));
    }
    // pFrom is a list: NUL-separated, ending with two NULs.
    let mut from: Vec<u16> =
        std::os::windows::ffi::OsStrExt::encode_wide(abs.as_os_str()).collect();
    from.extend([0, 0]);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOCONFIRMMKDIR | FOF_WANTNUKEWARNING).0
            as u16,
        ..Default::default()
    };
    // SAFETY: `from` is a double-NUL-terminated list that outlives the call;
    // the struct is fully initialised.
    let r = unsafe { SHFileOperationW(&mut op) };
    if op.fAnyOperationsAborted.as_bool() {
        return Err(io::Error::from(io::ErrorKind::Interrupted));
    }
    if r != 0 {
        return Err(io::Error::other(format!(
            "moving to the Recycle Bin failed (code {r:#x})"
        )));
    }
    Ok(())
}

pub fn reveal(path: &Path) -> io::Result<()> {
    let params = HSTRING::from(format!("/select,\"{}\"", path.display()));
    super::shell_execute(w!("open"), &HSTRING::from("explorer.exe"), &params)
        .map_err(|e| io::Error::other(e.to_string()))
}

pub fn drives() -> Vec<crate::fsops::Drive> {
    // SAFETY: no arguments; returns a bitmask of drive letters.
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = char::from(b'A' + i as u8);
        let root = format!("{letter}:\\");
        let h = HSTRING::from(root.as_str());
        // SAFETY: NUL-terminated root path, alive for the call.
        let kind = unsafe { GetDriveTypeW(&h) };
        let removable = match kind {
            DRIVE_FIXED => false,
            DRIVE_REMOVABLE | DRIVE_REMOTE => true,
            _ => continue, // CD/DVD, RAM disks, unknown
        };
        let (mut free, mut total) = (0u64, 0u64);
        // SAFETY: valid path; the out pointers are locals alive for the call.
        // Fails for drives without media, which are skipped.
        if unsafe { GetDiskFreeSpaceExW(&h, Some(&mut free), Some(&mut total), None) }.is_err() {
            continue;
        }
        let mut name = [0u16; 261];
        // SAFETY: `name` is a writable buffer whose length is passed through
        // the slice; the other outputs are not requested.
        let label = if unsafe { GetVolumeInformationW(&h, Some(&mut name), None, None, None, None) }
            .is_ok()
        {
            let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            String::from_utf16_lossy(&name[..len])
        } else {
            String::new()
        };
        out.push(crate::fsops::Drive {
            path: root,
            label,
            total,
            free,
            removable,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_the_system_drive() {
        let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
        let d = drives();
        let sys = d
            .iter()
            .find(|d| d.path.eq_ignore_ascii_case(&format!("{system}\\")))
            .expect("system drive listed");
        assert!(sys.total > 0 && sys.free <= sys.total, "{sys:?}");
    }

    /// Moves a temporary file of its own to the Recycle Bin.
    /// `cargo test -p samtix-platform -- --ignored recycle_temp_file`
    #[test]
    #[ignore = "adds a small temporary file to the Recycle Bin"]
    fn recycle_temp_file() {
        let dir = std::env::temp_dir().join(format!("samtix-recycle-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let f = dir.join("samtix-disk-map-test.txt");
        std::fs::write(&f, "test").expect("write");
        move_to_recycle_bin(&f).expect("recycle");
        assert!(!f.exists());
        assert_eq!(
            move_to_recycle_bin(&f).map_err(|e| e.kind()),
            Err(io::ErrorKind::NotFound)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
