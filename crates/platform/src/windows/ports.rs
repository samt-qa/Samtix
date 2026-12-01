//! TCP/UDP tables with owning processes (`GetExtendedTcpTable` /
//! `GetExtendedUdpTable`, IPv4 and IPv6), the process list (Tool Help
//! snapshot) and ending a process. Same data `netstat -ano` shows; no
//! PowerToys equivalent.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use ::windows::Win32::Foundation::{
    CloseHandle, E_ACCESSDENIED, ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_PARAMETER, HANDLE,
    NO_ERROR,
};
use ::windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, GetExtendedUdpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID,
    MIB_TCPROW_OWNER_PID, MIB_TCPTABLE_OWNER_PID, MIB_UDP6ROW_OWNER_PID, MIB_UDP6TABLE_OWNER_PID,
    MIB_UDPROW_OWNER_PID, MIB_UDPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
use ::windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use ::windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use ::windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess,
};
use ::windows::core::PWSTR;
use samtix_utilities_core::ports::{Protocol, TcpState, port_from_mib};

use crate::ports::{KillError, ProcessInfo, Socket};
use crate::{PlatformError, Result};

/// Ask `fill(buffer, size)` for a table, growing the buffer until it fits.
/// Returns the buffer (u64 elements keep the rows aligned) and its length
/// in bytes.
fn read_table(mut fill: impl FnMut(*mut core::ffi::c_void, &mut u32) -> u32) -> Result<Vec<u64>> {
    let mut size = 0u32;
    let mut buf: Vec<u64> = Vec::new();
    for _ in 0..8 {
        let ptr = if buf.is_empty() {
            std::ptr::null_mut()
        } else {
            buf.as_mut_ptr().cast()
        };
        let mut s = size;
        match fill(ptr, &mut s) {
            e if e == NO_ERROR.0 && !buf.is_empty() => return Ok(buf),
            e if e == ERROR_INSUFFICIENT_BUFFER.0 || (e == NO_ERROR.0 && buf.is_empty()) => {
                // The table may grow between calls: leave some room.
                size = s.saturating_add(4096);
                buf = vec![0u64; (size as usize).div_ceil(8)];
                size = (buf.len() * 8) as u32;
            }
            e => {
                return Err(PlatformError::Os(format!(
                    "reading the socket table failed ({e})"
                )));
            }
        }
    }
    Err(PlatformError::Os("socket table keeps growing".into()))
}

/// The rows of a `{ dwNumEntries; table[] }` structure in `buf`, which
/// start at `table_offset`. `T` must be the plain-data row type of that table.
fn rows<T: Copy>(buf: &[u64], table_offset: usize) -> Vec<T> {
    let bytes = buf.len() * 8;
    if bytes < 4 {
        return Vec::new();
    }
    // SAFETY: the buffer holds at least 4 bytes; the first field of every
    // table is the u32 entry count.
    let count = unsafe { std::ptr::read_unaligned(buf.as_ptr().cast::<u32>()) } as usize;
    let row = size_of::<T>();
    let available = bytes.saturating_sub(table_offset) / row.max(1);
    (0..count.min(available))
        .map(|i| {
            // SAFETY: `i < available`, so the row lies inside the buffer; the
            // rows are plain data written by the IP helper API.
            unsafe {
                std::ptr::read_unaligned(
                    buf.as_ptr()
                        .cast::<u8>()
                        .add(table_offset + i * row)
                        .cast::<T>(),
                )
            }
        })
        .collect()
}

fn v4(dw: u32) -> IpAddr {
    // The address is stored in network order: its bytes in memory order.
    IpAddr::V4(Ipv4Addr::from(dw.to_le_bytes()))
}

fn v6(b: [u8; 16]) -> IpAddr {
    IpAddr::V6(Ipv6Addr::from(b))
}

/// Every TCP connection and listener and every UDP socket, IPv4 and IPv6.
pub fn sockets() -> Result<Vec<Socket>> {
    let mut out = Vec::new();

    let tcp4 = read_table(|p, s| {
        // SAFETY: `p` is null or a writable buffer of `*s` bytes.
        unsafe {
            GetExtendedTcpTable(
                Some(p),
                s,
                false,
                u32::from(AF_INET.0),
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        }
    })?;
    let off = std::mem::offset_of!(MIB_TCPTABLE_OWNER_PID, table);
    for r in rows::<MIB_TCPROW_OWNER_PID>(&tcp4, off) {
        let state = TcpState::from_mib(r.dwState);
        out.push(Socket {
            protocol: Protocol::Tcp,
            local_addr: v4(r.dwLocalAddr),
            local_port: port_from_mib(r.dwLocalPort),
            remote: (state != TcpState::Listen)
                .then(|| (v4(r.dwRemoteAddr), port_from_mib(r.dwRemotePort))),
            state: Some(state),
            pid: r.dwOwningPid,
        });
    }

    let tcp6 = read_table(|p, s| {
        // SAFETY: as above.
        unsafe {
            GetExtendedTcpTable(
                Some(p),
                s,
                false,
                u32::from(AF_INET6.0),
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        }
    })?;
    let off = std::mem::offset_of!(MIB_TCP6TABLE_OWNER_PID, table);
    for r in rows::<MIB_TCP6ROW_OWNER_PID>(&tcp6, off) {
        let state = TcpState::from_mib(r.dwState);
        out.push(Socket {
            protocol: Protocol::Tcp,
            local_addr: v6(r.ucLocalAddr),
            local_port: port_from_mib(r.dwLocalPort),
            remote: (state != TcpState::Listen)
                .then(|| (v6(r.ucRemoteAddr), port_from_mib(r.dwRemotePort))),
            state: Some(state),
            pid: r.dwOwningPid,
        });
    }

    let udp4 = read_table(|p, s| {
        // SAFETY: as above.
        unsafe {
            GetExtendedUdpTable(
                Some(p),
                s,
                false,
                u32::from(AF_INET.0),
                UDP_TABLE_OWNER_PID,
                0,
            )
        }
    })?;
    let off = std::mem::offset_of!(MIB_UDPTABLE_OWNER_PID, table);
    for r in rows::<MIB_UDPROW_OWNER_PID>(&udp4, off) {
        out.push(Socket {
            protocol: Protocol::Udp,
            local_addr: v4(r.dwLocalAddr),
            local_port: port_from_mib(r.dwLocalPort),
            remote: None,
            state: None,
            pid: r.dwOwningPid,
        });
    }

    let udp6 = read_table(|p, s| {
        // SAFETY: as above.
        unsafe {
            GetExtendedUdpTable(
                Some(p),
                s,
                false,
                u32::from(AF_INET6.0),
                UDP_TABLE_OWNER_PID,
                0,
            )
        }
    })?;
    let off = std::mem::offset_of!(MIB_UDP6TABLE_OWNER_PID, table);
    for r in rows::<MIB_UDP6ROW_OWNER_PID>(&udp6, off) {
        out.push(Socket {
            protocol: Protocol::Udp,
            local_addr: v6(r.ucLocalAddr),
            local_port: port_from_mib(r.dwLocalPort),
            remote: None,
            state: None,
            pid: r.dwOwningPid,
        });
    }
    Ok(out)
}

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: a handle we opened, closed exactly once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn image_path(pid: u32) -> Option<String> {
    // SAFETY: the handle is closed on drop; the buffer outlives the call and
    // `len` holds its capacity in characters.
    unsafe {
        let h = Owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        QueryFullProcessImageNameW(h.0, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .ok()?;
        Some(String::from_utf16_lossy(
            &buf[..(len as usize).min(buf.len())],
        ))
    }
}

/// Running processes with their executable names; the full path is read
/// only for the ids in `with_path` (it costs one OpenProcess each).
pub fn processes(with_path: &[u32]) -> Result<Vec<ProcessInfo>> {
    let wanted: HashSet<u32> = with_path.iter().copied().collect();
    // SAFETY: a process snapshot handle, closed on drop; `entry` has its
    // size set as Process32FirstW/NextW require.
    let snapshot =
        unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }.map_err(super::os_err)?;
    let snapshot = Owned(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    // SAFETY: see above.
    let mut ok = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while ok {
        let n = entry
            .szExeFile
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(entry.szExeFile.len());
        let pid = entry.th32ProcessID;
        out.push(ProcessInfo {
            pid,
            name: String::from_utf16_lossy(&entry.szExeFile[..n]),
            exe: if wanted.contains(&pid) {
                image_path(pid).unwrap_or_default()
            } else {
                String::new()
            },
        });
        // SAFETY: see above.
        ok = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    Ok(out)
}

/// End process `pid`. Never elevates: without the rights Windows answers
/// "access denied" and the caller tells the user.
pub fn end_process(pid: u32) -> std::result::Result<(), KillError> {
    if pid == 0 || pid == 4 || pid == std::process::id() {
        return Err(KillError::AccessDenied);
    }
    // SAFETY: the handle is closed on drop; TerminateProcess only targets the
    // process the user confirmed.
    unsafe {
        let h = match OpenProcess(PROCESS_TERMINATE, false, pid) {
            Ok(h) => Owned(h),
            Err(e) if e.code() == E_ACCESSDENIED => return Err(KillError::AccessDenied),
            Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => {
                return Err(KillError::NotFound);
            }
            Err(e) => return Err(KillError::Other(e.message())),
        };
        match TerminateProcess(h.0, 1) {
            Ok(()) => Ok(()),
            Err(e) if e.code() == E_ACCESSDENIED => Err(KillError::AccessDenied),
            Err(e) => Err(KillError::Other(e.message())),
        }
    }
}

#[cfg(test)]
mod tests {
    //! Live tests against sockets and processes this test creates itself.
    use super::*;
    use std::net::{TcpListener, UdpSocket};

    #[test]
    fn finds_our_own_listeners_v4_and_v6() {
        let me = std::process::id();
        let tcp4 = TcpListener::bind("127.0.0.1:0").expect("bind v4");
        let p4 = tcp4.local_addr().expect("addr").port();
        let tcp6 = TcpListener::bind("[::1]:0").ok();
        let p6 = tcp6
            .as_ref()
            .and_then(|l| l.local_addr().ok())
            .map(|a| a.port());
        let udp = UdpSocket::bind("127.0.0.1:0").expect("udp");
        let pu = udp.local_addr().expect("addr").port();
        // An established connection to our own listener.
        let client = std::net::TcpStream::connect(("127.0.0.1", p4)).expect("connect");
        let (_server_side, _) = tcp4.accept().expect("accept");

        let all = sockets().expect("sockets");
        let ours: Vec<&Socket> = all.iter().filter(|s| s.pid == me).collect();
        assert!(
            ours.iter().any(|s| s.protocol == Protocol::Tcp
                && s.local_port == p4
                && s.state == Some(TcpState::Listen)
                && s.local_addr == IpAddr::V4(Ipv4Addr::LOCALHOST)),
            "tcp4 listener {p4} in {ours:?}"
        );
        if let Some(p6) = p6 {
            assert!(
                ours.iter()
                    .any(|s| s.local_port == p6 && s.local_addr == IpAddr::V6(Ipv6Addr::LOCALHOST)),
                "tcp6 listener"
            );
        }
        assert!(
            ours.iter()
                .any(|s| s.protocol == Protocol::Udp && s.local_port == pu),
            "udp socket"
        );
        let cport = client.local_addr().expect("addr").port();
        assert!(
            ours.iter().any(|s| s.local_port == cport
                && s.state == Some(TcpState::Established)
                && s.remote == Some((IpAddr::V4(Ipv4Addr::LOCALHOST), p4))),
            "established connection with its remote end"
        );

        let procs = processes(&[me]).expect("processes");
        let me_info = procs.iter().find(|p| p.pid == me).expect("own process");
        assert!(me_info.name.to_lowercase().ends_with(".exe"));
        assert!(
            me_info
                .exe
                .to_lowercase()
                .ends_with(&me_info.name.to_lowercase())
        );
        assert!(procs.iter().any(|p| p.pid == 4), "System");
    }

    #[test]
    fn refuses_to_end_system_and_self() {
        assert_eq!(end_process(0), Err(KillError::AccessDenied));
        assert_eq!(end_process(4), Err(KillError::AccessDenied));
        assert_eq!(
            end_process(std::process::id()),
            Err(KillError::AccessDenied)
        );
    }

    /// Start a child process of our own that listens on a random port, find
    /// it by port and end it. Only the child this test started is touched.
    #[test]
    fn ends_a_test_process_found_by_port() {
        // `powershell` is not needed: our own test binary in helper mode.
        let exe = std::env::current_exe().expect("exe");
        let mut child = std::process::Command::new(exe)
            .args([
                "--ignored",
                "--exact",
                "windows::ports::tests::listener_helper",
            ])
            .env("SAMTIX_PORTS_HELPER", "1")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn helper");
        let pid = child.id();
        let mut port = None;
        for _ in 0..100 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            port = sockets()
                .expect("sockets")
                .into_iter()
                .find(|s| s.pid == pid && s.state == Some(TcpState::Listen))
                .map(|s| s.local_port);
            if port.is_some() {
                break;
            }
        }
        let port = port.expect("helper listens");
        assert!(port > 0);
        end_process(pid).expect("end our helper");
        let status = child.wait().expect("wait");
        assert!(!status.success());
        drop(child);
        assert!(end_process(pid).is_err(), "already gone");
    }

    #[test]
    #[ignore = "helper process for ends_a_test_process_found_by_port"]
    fn listener_helper() {
        if std::env::var_os("SAMTIX_PORTS_HELPER").is_none() {
            return;
        }
        let _l = TcpListener::bind("127.0.0.1:0").expect("bind");
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
}
