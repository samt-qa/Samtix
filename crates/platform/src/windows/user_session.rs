//! Who we run as, and starting programs as the signed-in user.
//!
//! - [`endpoint_id`]: the current user's SID plus the session id, used to name
//!   the IPC pipe so it is unique per user *and* per logon session.
//! - [`pipe_bytes_available`]: non-blocking look at the IPC pipe.
//! - [`spawn_unelevated`]: when Samtix runs as administrator, helper
//!   executables are started through the desktop's shell (Explorer, which
//!   runs at medium integrity) instead of inheriting our admin token. The
//!   install folder may be writable by the user, so a helper swapped there
//!   must never get admin rights from us. Same approach as
//!   `closed_windows::shell_execute_unelevated` (the "launch unelevated from
//!   an elevated process" technique, `IShellDispatch2::ShellExecute` on the
//!   desktop folder view).

use std::ffi::OsString;
use std::io;
use std::os::windows::io::{AsRawHandle, BorrowedHandle};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use ::windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use ::windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use ::windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use ::windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IDispatch, IServiceProvider,
};
use ::windows::Win32::System::Pipes::PeekNamedPipe;
use ::windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use ::windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcessToken,
};
use ::windows::Win32::System::Variant::VARIANT;
use ::windows::Win32::UI::Shell::{
    IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellWindows, SID_STopLevelBrowser,
    SVGIO_BACKGROUND, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use ::windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use ::windows::core::{BSTR, Interface, PCWSTR, PWSTR};
use interprocess::os::windows::security_descriptor::{
    AsSecurityDescriptorExt, BorrowedSecurityDescriptor, SecurityDescriptor,
};

/// How long to wait for Explorer to accept the launch request.
const SHELL_TIMEOUT: Duration = Duration::from_secs(10);

/// `"<user SID>-<session id>"`, e.g. `S-1-5-21-…-1001-1`. `None` when the
/// token or session cannot be queried.
pub(crate) fn endpoint_id() -> Option<String> {
    let sid = current_user_sid()?;
    let mut session = 0u32;
    // SAFETY: `session` is a valid out pointer for the duration of the call.
    unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) }.ok()?;
    let id = format!("{sid}-{session}");
    // A string SID only has `S`, digits and dashes; refuse anything else so
    // the pipe name stays well-formed.
    id.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-')
        .then_some(id)
}

/// The string form of the SID of the user this process runs as.
fn current_user_sid() -> Option<String> {
    let mut token = HANDLE::default();
    // SAFETY: the pseudo-handle from GetCurrentProcess needs no closing;
    // `token` is closed below on every path.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.ok()?;
    let sid = token_user_sid(token);
    // SAFETY: `token` was opened above and is not used afterwards.
    unsafe {
        let _ = CloseHandle(token);
    }
    sid
}

/// Access rule for the IPC pipe: only the current user (and SYSTEM) may
/// open it, so another account on the machine can neither talk to the
/// runner nor read from it. `None` when the SID cannot be read; the caller
/// then keeps the default rule.
pub(crate) fn owner_only_pipe_security() -> Option<SecurityDescriptor> {
    let sid = current_user_sid()?;
    let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)")
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let mut psd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `sddl` is NUL-terminated and outlives the call; `psd` receives
    // a self-relative descriptor that we free with LocalFree below.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut psd,
            None,
        )
    }
    .ok()?;
    // SAFETY: `psd` is a valid, non-null self-relative security descriptor
    // just produced by the API; it is copied before being freed.
    let owned = unsafe { BorrowedSecurityDescriptor::from_ptr(psd.0) }.to_owned_sd();
    // SAFETY: `psd` came from ConvertStringSecurityDescriptor... and is not
    // used after this.
    unsafe {
        let _ = LocalFree(Some(HLOCAL(psd.0)));
    }
    owned.ok()
}

fn token_user_sid(token: HANDLE) -> Option<String> {
    let mut len = 0u32;
    // SAFETY: size query only (no buffer); it fails with
    // ERROR_INSUFFICIENT_BUFFER and reports the needed size in `len`.
    let _ = unsafe { GetTokenInformation(token, TokenUser, None, 0, &mut len) };
    if (len as usize) < size_of::<TOKEN_USER>() {
        return None;
    }
    // u64 elements keep the buffer aligned for TOKEN_USER (pointer-aligned).
    let mut buf = vec![0u64; (len as usize).div_ceil(size_of::<u64>())];
    // SAFETY: `buf` is writable, at least `len` bytes long and outlives the
    // call.
    unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            len,
            &mut len,
        )
    }
    .ok()?;
    // SAFETY: the call above filled `buf` with a TOKEN_USER (its SID points
    // into `buf` itself); `buf` is suitably aligned and stays alive while
    // `user` is used.
    let user = unsafe { &*buf.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    // SAFETY: `user.User.Sid` is a valid SID inside `buf`; `text` receives a
    // LocalAlloc'ed string that is freed below.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) }.ok()?;
    // SAFETY: `text` is a NUL-terminated wide string from the call above; it
    // is copied before being released with LocalFree as the API requires.
    unsafe {
        let s = text.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        s
    }
}

/// Bytes waiting to be read on the named pipe `pipe`, without blocking.
/// Used by the IPC server to enforce a per-connection deadline (named pipes
/// have no read timeouts). An error usually means the client disconnected.
pub(crate) fn pipe_bytes_available(pipe: BorrowedHandle<'_>) -> io::Result<u32> {
    let mut avail = 0u32;
    // SAFETY: `pipe` is a live pipe handle borrowed for the duration of the
    // call; no data buffer is passed, only the `avail` out pointer, which is
    // valid for the call.
    unsafe {
        PeekNamedPipe(
            HANDLE(pipe.as_raw_handle()),
            None,
            0,
            None,
            Some(&mut avail),
            None,
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xFFFF))?;
    Ok(avail)
}

/// Start `exe` with `args` as the signed-in, unelevated user, through the
/// desktop's Explorer. Fails (and starts nothing) when no Explorer desktop is
/// available: never falls back to an elevated start.
pub(crate) fn spawn_unelevated(exe: &Path, args: &[OsString]) -> io::Result<()> {
    let file = exe
        .to_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path is not valid UTF-16"))?
        .to_owned();
    let params = command_line(args)?;
    let dir = exe
        .parent()
        .and_then(Path::to_str)
        .unwrap_or_default()
        .to_owned();
    // COM work on a fresh STA thread, so the caller's apartment does not
    // matter; a hung Explorer cannot block the caller for longer than
    // SHELL_TIMEOUT.
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("samtix-unelevated".into())
        .spawn(move || {
            let _ = tx.send(on_sta_thread(&file, &params, &dir));
        })?;
    match rx.recv_timeout(SHELL_TIMEOUT) {
        Ok(r) => {
            r.map_err(|e| io::Error::other(format!("unelevated start failed: {}", e.message())))
        }
        Err(_) => Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the desktop shell did not answer",
        )),
    }
}

fn on_sta_thread(file: &str, params: &str, dir: &str) -> ::windows::core::Result<()> {
    // SAFETY: initialising COM on this freshly spawned thread; balanced by
    // CoUninitialize below once every interface has been released (they all
    // live inside `desktop_shell_execute`).
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let r = desktop_shell_execute(file, params, dir);
    if hr.is_ok() {
        // SAFETY: balances the successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
    r
}

fn desktop_shell_execute(file: &str, params: &str, dir: &str) -> ::windows::core::Result<()> {
    // SAFETY: COM calls on interfaces obtained from the shell on this
    // COM-initialised thread; the VARIANTs and BSTRs own their data and
    // outlive the calls.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let desktop = VARIANT::from(0i32); // CSIDL_DESKTOP
        let empty = VARIANT::default();
        let mut found = 0i32;
        let disp =
            windows.FindWindowSW(&desktop, &empty, SWC_DESKTOP, &mut found, SWFO_NEEDDISPATCH)?;
        let sp: IServiceProvider = disp.cast()?;
        let browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser)?;
        let view = browser.QueryActiveShellView()?;
        let background: IDispatch = view.GetItemObject(SVGIO_BACKGROUND)?;
        let folder_view: IShellFolderViewDual = background.cast()?;
        let shell: IShellDispatch2 = folder_view.Application()?.cast()?;
        shell.ShellExecute(
            &BSTR::from(file),
            &VARIANT::from(params),
            &VARIANT::from(dir),
            &VARIANT::from("open"),
            &VARIANT::from(SW_SHOWNORMAL.0),
        )
    }
}

/// Join `args` into one command line that `CommandLineToArgvW` (and the Rust
/// / MSVC runtimes) split back into exactly the same arguments.
fn command_line(args: &[OsString]) -> io::Result<String> {
    let mut out = String::new();
    for (i, a) in args.iter().enumerate() {
        let a = a.to_str().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "argument is not valid Unicode")
        })?;
        if i > 0 {
            out.push(' ');
        }
        quote_into(a, &mut out);
    }
    Ok(out)
}

fn quote_into(arg: &str, out: &mut String) {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\u{b}', '"']) {
        out.push_str(arg);
        return;
    }
    out.push('"');
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                // Escape the pending backslashes and the quote itself.
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    // Backslashes before the closing quote must be doubled.
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::windows::Win32::UI::Shell::CommandLineToArgvW;
    use ::windows::core::HSTRING;

    /// Split with the real Windows parser (prefixing a dummy program name,
    /// whose parsing rules differ).
    fn split(cmd: &str) -> Vec<String> {
        let line = HSTRING::from(format!("prog {cmd}"));
        let mut n = 0i32;
        // SAFETY: `line` is a NUL-terminated wide string that outlives the
        // call; the returned array is read within bounds and freed with
        // LocalFree as documented.
        unsafe {
            let argv = CommandLineToArgvW(&line, &mut n);
            assert!(!argv.is_null());
            let out = (1..n as usize)
                .map(|i| (*argv.add(i)).to_string().expect("utf-16"))
                .collect();
            let _ = LocalFree(Some(HLOCAL(argv.cast())));
            out
        }
    }

    #[test]
    fn command_line_roundtrips() {
        let cases: &[&[&str]] = &[
            &["--page", "color_picker_editor"],
            &[""],
            &["a b", "c\"d", "e\\f", "g\\\"h", "trail\\", "sp ace\\"],
            &["C:\\Program Files\\Samtix\\", "x"],
        ];
        for args in cases {
            let os: Vec<OsString> = args.iter().map(OsString::from).collect();
            let cmd = command_line(&os).expect("cmd");
            assert_eq!(split(&cmd), *args, "{cmd}");
        }
    }

    #[test]
    fn endpoint_id_is_sid_and_session() {
        let id = endpoint_id().expect("id");
        assert!(id.starts_with("S-1-"), "{id}");
        // Stable across calls (client and server must agree).
        assert_eq!(endpoint_id().as_deref(), Some(id.as_str()));
    }
}
