//! Port Inspector: rows of the TCP/UDP tables, search, sorting and how
//! risky it is to end the owning process.
//!
//! The platform layer reads the tables (`GetExtendedTcpTable` /
//! `GetExtendedUdpTable` on Windows) into [`Socket`]s and the process list
//! into [`ProcessInfo`]s; everything else happens here.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::exe_file_name;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Tcp,
    Udp,
}

/// TCP connection state (`MIB_TCP_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TcpState {
    Closed,
    Listen,
    SynSent,
    SynReceived,
    Established,
    FinWait1,
    FinWait2,
    CloseWait,
    Closing,
    LastAck,
    TimeWait,
    DeleteTcb,
    Unknown,
}

impl TcpState {
    /// From the `MIB_TCP_STATE` value (1 = CLOSED … 12 = DELETE_TCB).
    pub fn from_mib(v: u32) -> Self {
        match v {
            1 => Self::Closed,
            2 => Self::Listen,
            3 => Self::SynSent,
            4 => Self::SynReceived,
            5 => Self::Established,
            6 => Self::FinWait1,
            7 => Self::FinWait2,
            8 => Self::CloseWait,
            9 => Self::Closing,
            10 => Self::LastAck,
            11 => Self::TimeWait,
            12 => Self::DeleteTcb,
            _ => Self::Unknown,
        }
    }
}

/// Port number from a `dwLocalPort` / `dwRemotePort` field as read on a
/// little-endian machine (Windows): network byte order in the low 16 bits.
pub fn port_from_mib(v: u32) -> u16 {
    ((v & 0xFFFF) as u16).swap_bytes()
}

/// One socket from the system tables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Socket {
    pub protocol: Protocol,
    pub local_addr: IpAddr,
    pub local_port: u16,
    /// TCP only; `None` for listeners and UDP.
    pub remote: Option<(IpAddr, u16)>,
    /// TCP only.
    pub state: Option<TcpState>,
    pub pid: u32,
}

impl Socket {
    /// Listening TCP socket, or any UDP socket (UDP has no connections).
    pub fn is_listener(&self) -> bool {
        match self.protocol {
            Protocol::Tcp => self.state == Some(TcpState::Listen),
            Protocol::Udp => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    /// Executable file name (`node.exe`).
    pub name: String,
    /// Full path; empty when Windows does not tell (protected processes).
    pub exe: String,
}

/// How careful the user should be before ending a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Normal,
    /// A Windows service host or system tool: ending it may break things.
    System,
    /// Ending it crashes or locks Windows; never offered.
    Critical,
}

const CRITICAL: &[&str] = &[
    "system",
    "system idle process",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsaiso.exe",
    "memory compression",
    "secure system",
];

const SYSTEM: &[&str] = &[
    "svchost.exe",
    "spoolsv.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "searchindexer.exe",
    "msmpeng.exe",
    "nissrv.exe",
    "wudfhost.exe",
    "dashost.exe",
    "lsm.exe",
    "audiodg.exe",
    "taskhostw.exe",
    "sihost.exe",
    "ctfmon.exe",
    "mdnsresponder.exe",
];

/// Risk of ending process `pid` named `name` at `exe`.
pub fn risk(pid: u32, name: &str, exe: &str) -> Risk {
    if pid == 0 || pid == 4 {
        return Risk::Critical;
    }
    let name = name.to_lowercase();
    if CRITICAL.contains(&name.as_str()) {
        return Risk::Critical;
    }
    let exe_l = exe.to_lowercase();
    let in_windows = exe_l.contains("\\windows\\system32\\")
        || exe_l.contains("\\windows\\syswow64\\")
        || exe_l.contains("\\windows\\systemapps\\");
    if SYSTEM.contains(&name.as_str()) || in_windows || exe.is_empty() {
        return Risk::System;
    }
    Risk::Normal
}

/// A table row: socket plus its process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Row {
    pub protocol: Protocol,
    pub ipv6: bool,
    pub local: String,
    pub local_port: u16,
    pub remote: String,
    pub remote_port: Option<u16>,
    pub state: Option<TcpState>,
    pub listening: bool,
    pub pid: u32,
    pub process: String,
    pub exe: String,
    pub risk: Risk,
}

/// `127.0.0.1:3000`, `[::1]:3000`, `*:5353` for the unspecified address.
pub fn endpoint(addr: &IpAddr, port: u16) -> String {
    if addr.is_unspecified() {
        return format!("*:{port}");
    }
    match addr {
        IpAddr::V4(a) => format!("{a}:{port}"),
        IpAddr::V6(a) => format!("[{a}]:{port}"),
    }
}

/// Join sockets with their processes.
pub fn rows(sockets: &[Socket], processes: &[ProcessInfo]) -> Vec<Row> {
    let by_pid: HashMap<u32, &ProcessInfo> = processes.iter().map(|p| (p.pid, p)).collect();
    sockets
        .iter()
        .map(|s| {
            let p = by_pid.get(&s.pid);
            let name = match (p, s.pid) {
                (Some(p), _) if !p.name.is_empty() => p.name.clone(),
                (Some(p), _) if !p.exe.is_empty() => exe_file_name(&p.exe),
                (_, 0) => "System Idle Process".to_owned(),
                (_, 4) => "System".to_owned(),
                _ => String::new(),
            };
            let exe = p.map(|p| p.exe.clone()).unwrap_or_default();
            Row {
                protocol: s.protocol,
                ipv6: s.local_addr.is_ipv6(),
                local: endpoint(&s.local_addr, s.local_port),
                local_port: s.local_port,
                remote: s.remote.map(|(a, p)| endpoint(&a, p)).unwrap_or_default(),
                remote_port: s.remote.map(|(_, p)| p),
                state: s.state,
                listening: s.is_listener(),
                pid: s.pid,
                risk: risk(s.pid, &name, &exe),
                process: name,
                exe,
            }
        })
        .collect()
}

/// What the user typed into the search box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Query {
    All,
    /// A number: matches the local or remote port, or the PID.
    Number(u32),
    /// `:3000` — a port only.
    Port(u16),
    /// Any other text: process name, path or address, case-insensitive.
    Text(String),
}

impl Query {
    pub fn parse(s: &str) -> Self {
        let s = s.trim();
        if s.is_empty() {
            return Self::All;
        }
        if let Some(p) = s.strip_prefix(':')
            && let Ok(port) = p.trim().parse::<u16>()
        {
            return Self::Port(port);
        }
        // Arabic-Indic digits typed on an Arabic keyboard count too.
        let latin: String = s
            .chars()
            .map(|c| match c {
                '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
                '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
                _ => c,
            })
            .collect();
        if let Ok(n) = latin.parse::<u32>() {
            return Self::Number(n);
        }
        Self::Text(s.to_lowercase())
    }

    pub fn matches(&self, r: &Row) -> bool {
        match self {
            Self::All => true,
            Self::Port(p) => r.local_port == *p || r.remote_port == Some(*p),
            Self::Number(n) => {
                u32::from(r.local_port) == *n
                    || r.remote_port.map(u32::from) == Some(*n)
                    || r.pid == *n
            }
            Self::Text(t) => {
                r.process.to_lowercase().contains(t)
                    || r.exe.to_lowercase().contains(t)
                    || r.local.contains(t.as_str())
                    || r.remote.contains(t.as_str())
            }
        }
    }
}

/// Which rows to show.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Filter {
    pub query: String,
    pub tcp: bool,
    pub udp: bool,
    /// Only listening TCP sockets (and UDP).
    pub listening_only: bool,
}

impl Default for Filter {
    fn default() -> Self {
        Self {
            query: String::new(),
            tcp: true,
            udp: true,
            listening_only: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortKey {
    #[default]
    LocalPort,
    Protocol,
    Process,
    Pid,
    Remote,
    State,
}

pub fn filter_and_sort(mut rows: Vec<Row>, f: &Filter, key: SortKey, descending: bool) -> Vec<Row> {
    let q = Query::parse(&f.query);
    rows.retain(|r| {
        let proto = match r.protocol {
            Protocol::Tcp => f.tcp,
            Protocol::Udp => f.udp,
        };
        proto && (!f.listening_only || r.listening) && q.matches(r)
    });
    let state_rank = |s: Option<TcpState>| s.map_or(99, |s| s as u8);
    rows.sort_by(|a, b| {
        let o = match key {
            SortKey::LocalPort => a.local_port.cmp(&b.local_port),
            SortKey::Protocol => (a.protocol as u8).cmp(&(b.protocol as u8)),
            SortKey::Process => a.process.to_lowercase().cmp(&b.process.to_lowercase()),
            SortKey::Pid => a.pid.cmp(&b.pid),
            SortKey::Remote => a.remote.cmp(&b.remote),
            SortKey::State => state_rank(a.state).cmp(&state_rank(b.state)),
        };
        let o = if descending { o.reverse() } else { o };
        // Stable, readable tie-break: port, then protocol, then address.
        o.then_with(|| a.local_port.cmp(&b.local_port))
            .then_with(|| (a.protocol as u8).cmp(&(b.protocol as u8)))
            .then_with(|| a.local.cmp(&b.local))
            .then_with(|| a.remote.cmp(&b.remote))
            .then(Ordering::Equal)
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, Ipv6Addr};

    fn tcp(port: u16, state: u32, pid: u32) -> Socket {
        Socket {
            protocol: Protocol::Tcp,
            local_addr: IpAddr::V4(Ipv4Addr::LOCALHOST),
            local_port: port,
            remote: (state != 2).then_some((IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2)), 443)),
            state: Some(TcpState::from_mib(state)),
            pid,
        }
    }

    fn procs() -> Vec<ProcessInfo> {
        vec![
            ProcessInfo {
                pid: 100,
                name: "node.exe".into(),
                exe: "C:\\Program Files\\nodejs\\node.exe".into(),
            },
            ProcessInfo {
                pid: 200,
                name: "svchost.exe".into(),
                exe: "C:\\Windows\\System32\\svchost.exe".into(),
            },
        ]
    }

    #[test]
    fn mib_conversions() {
        assert_eq!(port_from_mib(0x0000_B80B), 3000, "0x0BB8 in network order");
        assert_eq!(port_from_mib(0xFFFF_5000), 80);
        assert_eq!(TcpState::from_mib(2), TcpState::Listen);
        assert_eq!(TcpState::from_mib(5), TcpState::Established);
        assert_eq!(TcpState::from_mib(42), TcpState::Unknown);
    }

    #[test]
    fn endpoints() {
        assert_eq!(
            endpoint(&IpAddr::V4(Ipv4Addr::LOCALHOST), 3000),
            "127.0.0.1:3000"
        );
        assert_eq!(
            endpoint(&IpAddr::V6(Ipv6Addr::LOCALHOST), 3000),
            "[::1]:3000"
        );
        assert_eq!(endpoint(&IpAddr::V4(Ipv4Addr::UNSPECIFIED), 80), "*:80");
        assert_eq!(endpoint(&IpAddr::V6(Ipv6Addr::UNSPECIFIED), 80), "*:80");
    }

    #[test]
    fn joins_processes_and_risk() {
        let sockets = vec![
            tcp(3000, 2, 100),
            tcp(135, 2, 200),
            tcp(445, 2, 4),
            tcp(5000, 2, 999),
        ];
        let r = rows(&sockets, &procs());
        assert_eq!(r[0].process, "node.exe");
        assert_eq!(r[0].risk, Risk::Normal);
        assert!(r[0].listening);
        assert_eq!(r[0].local, "127.0.0.1:3000");
        assert_eq!(r[1].risk, Risk::System);
        assert_eq!(
            (r[2].process.as_str(), r[2].risk),
            ("System", Risk::Critical)
        );
        assert_eq!(r[3].process, "", "process gone or hidden");
        assert_eq!(r[3].risk, Risk::System, "unknown path: be careful");
    }

    #[test]
    fn risk_rules() {
        assert_eq!(risk(0, "", ""), Risk::Critical);
        assert_eq!(
            risk(612, "lsass.exe", "C:\\Windows\\System32\\lsass.exe"),
            Risk::Critical
        );
        assert_eq!(
            risk(9, "Code.exe", "C:\\Users\\me\\Code\\Code.exe"),
            Risk::Normal
        );
        assert_eq!(
            risk(9, "foo.exe", "C:\\Windows\\System32\\foo.exe"),
            Risk::System
        );
        assert_eq!(
            risk(9, "explorer.exe", "C:\\Windows\\explorer.exe"),
            Risk::System
        );
    }

    #[test]
    fn query_parsing_and_matching() {
        assert_eq!(Query::parse("  "), Query::All);
        assert_eq!(Query::parse("3000"), Query::Number(3000));
        assert_eq!(
            Query::parse("٣٠٠٠"),
            Query::Number(3000),
            "Arabic-Indic digits"
        );
        assert_eq!(Query::parse("۸۰"), Query::Number(80), "Persian digits");
        assert_eq!(Query::parse(":443"), Query::Port(443));
        assert_eq!(Query::parse("Node"), Query::Text("node".into()));

        let r = rows(&[tcp(3000, 5, 100)], &procs());
        assert!(Query::parse("3000").matches(&r[0]));
        assert!(Query::parse("443").matches(&r[0]), "remote port");
        assert!(Query::parse("100").matches(&r[0]), "pid");
        assert!(!Query::parse(":100").matches(&r[0]), "port only");
        assert!(Query::parse("nodejs").matches(&r[0]), "path");
        assert!(Query::parse("10.0.0.2").matches(&r[0]), "remote address");
        assert!(!Query::parse("python").matches(&r[0]));
    }

    #[test]
    fn filtering_and_sorting() {
        let mut sockets = vec![tcp(8080, 2, 100), tcp(3000, 5, 100), tcp(22, 2, 200)];
        sockets.push(Socket {
            protocol: Protocol::Udp,
            local_addr: IpAddr::V6(Ipv6Addr::UNSPECIFIED),
            local_port: 5353,
            remote: None,
            state: None,
            pid: 200,
        });
        let all = rows(&sockets, &procs());

        let by_port = filter_and_sort(all.clone(), &Filter::default(), SortKey::LocalPort, false);
        let ports: Vec<u16> = by_port.iter().map(|r| r.local_port).collect();
        assert_eq!(ports, [22, 3000, 5353, 8080]);

        let desc = filter_and_sort(all.clone(), &Filter::default(), SortKey::LocalPort, true);
        assert_eq!(desc[0].local_port, 8080);

        let listening = Filter {
            listening_only: true,
            ..Default::default()
        };
        let l = filter_and_sort(all.clone(), &listening, SortKey::LocalPort, false);
        assert_eq!(l.len(), 3, "established 3000 hidden, UDP kept");

        let udp_only = Filter {
            tcp: false,
            ..Default::default()
        };
        let u = filter_and_sort(all.clone(), &udp_only, SortKey::Process, false);
        assert_eq!(u.len(), 1);
        assert!(u[0].ipv6);
        assert_eq!(u[0].local, "*:5353");

        let search = Filter {
            query: "8080".into(),
            ..Default::default()
        };
        assert_eq!(
            filter_and_sort(all.clone(), &search, SortKey::Pid, false).len(),
            1
        );

        let by_proc = filter_and_sort(all, &Filter::default(), SortKey::Process, false);
        assert_eq!(by_proc[0].process, "node.exe");
    }

    #[test]
    fn row_serializes_for_the_ui() {
        let r = rows(&[tcp(3000, 2, 100)], &procs());
        let v = serde_json::to_value(&r[0]).expect("json");
        assert_eq!(v["protocol"], "tcp");
        assert_eq!(v["state"], "listen");
        assert_eq!(v["risk"], "normal");
        let f: Filter =
            serde_json::from_str(r#"{"query":"x","tcp":true,"udp":false,"listening_only":true}"#)
                .expect("filter");
        assert!(f.listening_only && !f.udp);
        let k: SortKey = serde_json::from_str("\"local_port\"").expect("key");
        assert_eq!(k, SortKey::LocalPort);
    }
}
