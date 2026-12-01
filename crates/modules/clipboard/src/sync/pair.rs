//! Pairing two PCs with a 6-digit code (runs in the settings app).
//!
//! The PC that shows the code ([`PairHost`]) answers broadcast queries and
//! waits for one connection; the other PC ([`join`]) broadcasts, connects
//! and runs the handshake in [`super::session`]. A code is good for one
//! pairing, five minutes and three wrong attempts; there is no offline
//! guessing, so three online guesses are the attacker's whole chance
//! (3 in a million).

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use samtix_clipboard_core::proto::{
    Datagram, PAIR_DISCOVERY_PORT, PAIR_PORT, code_from_random, is_lan,
};
use serde::Serialize;

use super::identity::Identity;
use super::session::{Paired, pair_initiate, pair_respond};
use super::{SyncError, now_ms};

pub const CODE_LIFETIME: Duration = Duration::from_secs(5 * 60);
pub const MAX_ATTEMPTS: u32 = 3;
const POLL: Duration = Duration::from_millis(100);
const IO_TIMEOUT: Duration = Duration::from_secs(10);
const JOIN_WAIT: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PairState {
    Waiting { code: String, attempts_left: u32 },
    Paired { name: String },
    Failed { reason: String },
    Expired,
    Cancelled,
}

/// Where the host listens and where a join asks (overridable for tests).
#[derive(Debug, Clone)]
pub struct PairPorts {
    pub discovery: u16,
    pub pair: u16,
    pub bind: IpAddr,
    pub query_targets: Vec<SocketAddr>,
}

impl Default for PairPorts {
    fn default() -> Self {
        Self {
            discovery: PAIR_DISCOVERY_PORT,
            pair: PAIR_PORT,
            bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            query_targets: vec![SocketAddr::from((Ipv4Addr::BROADCAST, PAIR_DISCOVERY_PORT))],
        }
    }
}

/// Saves a new pairing (into the identity file in the app).
pub type Store = Box<dyn FnMut(&Paired) -> Result<(), SyncError> + Send>;

pub struct PairHost {
    state: Arc<Mutex<PairState>>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    pub ports: PairPorts,
}

impl std::fmt::Debug for PairHost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairHost").finish_non_exhaustive()
    }
}

fn random_code() -> Result<String, SyncError> {
    let r = getrandom::u32().map_err(|e| SyncError::Noise(e.to_string()))?;
    Ok(code_from_random(r))
}

impl PairHost {
    /// Show a new code and wait for the other PC.
    pub fn start(
        private_key: Vec<u8>,
        name: String,
        ports: PairPorts,
        store: Store,
    ) -> Result<Self, SyncError> {
        let code = random_code()?;
        Self::start_with_code(code, private_key, name, ports, store)
    }

    pub(crate) fn start_with_code(
        code: String,
        private_key: Vec<u8>,
        name: String,
        ports: PairPorts,
        mut store: Store,
    ) -> Result<Self, SyncError> {
        let udp = UdpSocket::bind((ports.bind, ports.discovery))?;
        let tcp = TcpListener::bind((ports.bind, ports.pair))?;
        udp.set_read_timeout(Some(POLL))?;
        tcp.set_nonblocking(true)?;
        let ports = PairPorts {
            discovery: udp.local_addr()?.port(),
            pair: tcp.local_addr()?.port(),
            ..ports
        };
        let state = Arc::new(Mutex::new(PairState::Waiting {
            code: code.clone(),
            attempts_left: MAX_ATTEMPTS,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        let mut threads = Vec::new();
        {
            let (stop, name) = (Arc::clone(&stop), name.clone());
            let port = ports.pair;
            threads.push(
                std::thread::Builder::new()
                    .name("samtix-pair-discovery".into())
                    .spawn(move || {
                        let reply = Datagram::PairReply { port, name }.encode();
                        let mut buf = [0u8; 256];
                        while !stop.load(Ordering::SeqCst) {
                            if let Ok((n, from)) = udp.recv_from(&mut buf)
                                && is_lan(from.ip())
                                && Datagram::decode(&buf[..n]) == Ok(Datagram::PairQuery)
                            {
                                let _ = udp.send_to(&reply, from);
                            }
                        }
                    })?,
            );
        }
        {
            let (stop, state) = (Arc::clone(&stop), Arc::clone(&state));
            threads.push(
                std::thread::Builder::new()
                    .name("samtix-pair-host".into())
                    .spawn(move || {
                        let mut attempts = 0;
                        let set = |s: PairState| {
                            if let Ok(mut g) = state.lock() {
                                *g = s;
                            }
                        };
                        loop {
                            if stop.load(Ordering::SeqCst) {
                                break;
                            }
                            if started.elapsed() > CODE_LIFETIME {
                                set(PairState::Expired);
                                break;
                            }
                            let (stream, from) = match tcp.accept() {
                                Ok(c) => c,
                                Err(_) => {
                                    std::thread::sleep(POLL);
                                    continue;
                                }
                            };
                            if !is_lan(from.ip()) {
                                continue;
                            }
                            let ready = stream.set_nonblocking(false).is_ok()
                                && stream.set_read_timeout(Some(IO_TIMEOUT)).is_ok()
                                && stream.set_write_timeout(Some(IO_TIMEOUT)).is_ok();
                            if !ready {
                                continue;
                            }
                            match pair_respond(stream, &code, &private_key, &name, &mut store) {
                                Ok(p) => {
                                    tracing::info!("clipboard sync: paired with a new PC");
                                    set(PairState::Paired { name: p.name });
                                    break;
                                }
                                Err(e) => {
                                    attempts += 1;
                                    tracing::info!("clipboard sync: pairing attempt failed: {e}");
                                    if attempts >= MAX_ATTEMPTS {
                                        set(PairState::Failed {
                                            reason: "attempts".into(),
                                        });
                                        break;
                                    }
                                    set(PairState::Waiting {
                                        code: code.clone(),
                                        attempts_left: MAX_ATTEMPTS - attempts,
                                    });
                                }
                            }
                        }
                        // Stop answering queries too.
                        stop.store(true, Ordering::SeqCst);
                    })?,
            );
        }
        Ok(Self {
            state,
            stop,
            threads,
            ports,
        })
    }

    pub fn state(&self) -> PairState {
        self.state
            .lock()
            .map(|s| s.clone())
            .unwrap_or(PairState::Cancelled)
    }

    pub fn is_running(&self) -> bool {
        !self.stop.load(Ordering::SeqCst)
    }

    pub fn cancel(mut self) {
        self.shutdown(true);
    }

    fn shutdown(&mut self, cancelled: bool) {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        if cancelled
            && let Ok(mut s) = self.state.lock()
            && matches!(*s, PairState::Waiting { .. })
        {
            *s = PairState::Cancelled;
        }
    }
}

impl Drop for PairHost {
    fn drop(&mut self) {
        if !self.threads.is_empty() {
            self.shutdown(true);
        }
    }
}

/// Find the PCs showing a code on this network.
fn find_hosts(targets: &[SocketAddr]) -> Result<Vec<SocketAddr>, SyncError> {
    let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    udp.set_broadcast(true)?;
    let q = Datagram::PairQuery.encode();
    for t in targets {
        let _ = udp.send_to(&q, t);
    }
    let deadline = Instant::now() + JOIN_WAIT;
    let mut found = Vec::new();
    let mut buf = [0u8; 256];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        udp.set_read_timeout(Some(left))?;
        let Ok((n, from)) = udp.recv_from(&mut buf) else {
            break;
        };
        if let Ok(Datagram::PairReply { port, .. }) = Datagram::decode(&buf[..n])
            && is_lan(from.ip())
        {
            let a = SocketAddr::new(from.ip(), port);
            if !found.contains(&a) {
                found.push(a);
            }
        }
    }
    Ok(found)
}

/// Pair with the PC showing `code`. Returns what was learned; the caller
/// stores it.
pub fn join(
    code: &str,
    private_key: &[u8],
    name: &str,
    ports: &PairPorts,
) -> Result<Paired, SyncError> {
    let hosts = find_hosts(&ports.query_targets)?;
    if hosts.is_empty() {
        return Err(SyncError::NotFound);
    }
    let mut last = SyncError::NotFound;
    for addr in hosts {
        let attempt = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
            .map_err(SyncError::from)
            .and_then(|s| {
                s.set_read_timeout(Some(IO_TIMEOUT))?;
                s.set_write_timeout(Some(IO_TIMEOUT))?;
                pair_initiate(s, code, private_key, name)
            });
        match attempt {
            Ok(p) => return Ok(p),
            Err(e) => last = e,
        }
    }
    Err(last)
}

// ---------------------------------------------------------------------------
// Settings-app helpers (identity file)
// ---------------------------------------------------------------------------

/// Paired PCs as shown in the settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub paired_at: u64,
}

pub fn devices(dir: &Path) -> Result<Vec<DeviceInfo>, SyncError> {
    Ok(Identity::load(dir)?
        .map(|id| {
            id.peers
                .iter()
                .map(|p| DeviceInfo {
                    id: p.id(),
                    name: p.name.clone(),
                    paired_at: p.paired_at,
                })
                .collect()
        })
        .unwrap_or_default())
}

pub fn unpair(dir: &Path, device_id: &str) -> Result<bool, SyncError> {
    let Some(mut id) = Identity::load(dir)? else {
        return Ok(false);
    };
    let removed = id.remove_peer(device_id);
    if removed {
        id.save(dir)?;
    }
    Ok(removed)
}

/// Store a pairing in the identity file in `dir`.
pub fn store_in(dir: PathBuf) -> Store {
    Box::new(move |p: &Paired| {
        let mut id = Identity::load_or_create(&dir)?;
        id.add_peer(&p.name, &p.public_key, now_ms());
        id.save(&dir)
    })
}

/// Start showing a code, with this PC's identity from `dir`.
pub fn host_in(dir: &Path, name: String) -> Result<PairHost, SyncError> {
    let id = Identity::load_or_create(dir)?;
    PairHost::start(
        id.private_key(),
        name,
        PairPorts::default(),
        store_in(dir.to_owned()),
    )
}

/// Join with a typed code, storing the result in `dir`.
pub fn join_in(dir: &Path, code: &str, name: &str) -> Result<String, SyncError> {
    let code = samtix_clipboard_core::proto::normalize_code(code).ok_or(SyncError::WrongCode)?;
    let id = Identity::load_or_create(dir)?;
    let p = join(&code, &id.private_key(), name, &PairPorts::default())?;
    let mut fresh = Identity::load_or_create(dir)?;
    fresh.add_peer(&p.name, &p.public_key, now_ms());
    fresh.save(dir)?;
    Ok(p.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ports() -> PairPorts {
        PairPorts {
            discovery: 0,
            pair: 0,
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
            query_targets: Vec::new(),
        }
    }

    fn host(code: &str) -> (PairHost, Identity, Arc<Mutex<Vec<Paired>>>) {
        let me = Identity::generate().expect("id");
        let stored = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&stored);
        let h = PairHost::start_with_code(
            code.into(),
            me.private_key(),
            "Desk".into(),
            ports(),
            Box::new(move |p| {
                log.lock().expect("lock").push(p.clone());
                Ok(())
            }),
        )
        .expect("host");
        (h, me, stored)
    }

    fn targets(h: &PairHost) -> PairPorts {
        PairPorts {
            query_targets: vec![SocketAddr::from((Ipv4Addr::LOCALHOST, h.ports.discovery))],
            ..ports()
        }
    }

    fn wait_done(h: &PairHost) -> PairState {
        let t = Instant::now();
        while h.is_running() && t.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        h.state()
    }

    #[test]
    fn join_pairs_both_sides() {
        let (h, host_id, stored) = host("246810");
        let joiner = Identity::generate().expect("id");
        let p = join("246810", &joiner.private_key(), "Laptop", &targets(&h)).expect("join");
        assert_eq!(p.name, "Desk");
        assert_eq!(p.public_key, host_id.public_key());
        assert_eq!(
            wait_done(&h),
            PairState::Paired {
                name: "Laptop".into()
            }
        );
        let stored = stored.lock().expect("lock");
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].public_key, joiner.public_key());
    }

    #[test]
    fn three_wrong_codes_burn_the_code() {
        let (h, _, stored) = host("111111");
        let joiner = Identity::generate().expect("id");
        let t = targets(&h);
        for (i, guess) in ["000000", "222222", "333333"].iter().enumerate() {
            assert!(join(guess, &joiner.private_key(), "Mallory", &t).is_err());
            if i < 2 {
                // Give the host a moment to count the attempt.
                let deadline = Instant::now() + Duration::from_secs(2);
                while Instant::now() < deadline {
                    if let PairState::Waiting { attempts_left, .. } = h.state()
                        && attempts_left == MAX_ATTEMPTS - 1 - i as u32
                    {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        }
        assert!(matches!(wait_done(&h), PairState::Failed { .. }));
        // Even the right code is useless now.
        assert!(join("111111", &joiner.private_key(), "Mallory", &t).is_err());
        assert!(stored.lock().expect("lock").is_empty());
    }

    #[test]
    fn nobody_listening() {
        let joiner = Identity::generate().expect("id");
        let r = join("123456", &joiner.private_key(), "x", &ports());
        assert!(matches!(r, Err(SyncError::NotFound)));
    }

    #[test]
    fn cancel_stops_listening() {
        let (h, _, _) = host("999999");
        let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, h.ports.pair));
        h.cancel();
        assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err());
    }
}
