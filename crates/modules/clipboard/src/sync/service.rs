//! The runner's sync threads (only while sync is on):
//!
//! - discovery: answers broadcast queries from paired PCs (UDP);
//! - listener: accepts items from paired PCs (TCP + Noise);
//! - sender: sends local copies to every paired PC it can find.
//!
//! The first two block in the OS until a packet or connection arrives and
//! are woken by a packet to themselves when the service stops, so idle sync
//! uses no CPU. Every peer address must be on the local network, queries and
//! connections are rate limited per address, and messages are size limited.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use samtix_clipboard_core::proto::{
    DISCOVERY_PORT, Datagram, Payload, PayloadLimits, RateLimiter, SYNC_PORT, is_lan,
};

use super::identity::{Identity, Keys};
use super::session::{sync_initiate, sync_respond};
use super::{SyncError, now_ms};

const IO_TIMEOUT: Duration = Duration::from_secs(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
const DISCOVERY_WAIT: Duration = Duration::from_millis(400);
/// Known peer addresses are reused this long before asking again.
const ADDRESS_TTL: Duration = Duration::from_secs(120);
/// Rate limits: (burst, per minute).
const QUERY_LIMIT: (u32, u32) = (10, 60);
const CONNECT_LIMIT: (u32, u32) = (20, 120);
const SEND_LIMIT: (u32, u32) = (20, 60);
/// Addresses tracked by the limiters at most.
const MAX_TRACKED: usize = 256;

/// Where the service listens and whom it asks (overridable for tests).
#[derive(Debug, Clone)]
pub struct Ports {
    pub discovery: u16,
    pub sync: u16,
    /// Broadcast targets for queries.
    pub query_targets: Vec<SocketAddr>,
    /// Bind address for the listeners.
    pub bind: IpAddr,
}

impl Default for Ports {
    fn default() -> Self {
        Self {
            discovery: DISCOVERY_PORT,
            sync: SYNC_PORT,
            query_targets: vec![SocketAddr::from((Ipv4Addr::BROADCAST, DISCOVERY_PORT))],
            bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        }
    }
}

/// Called (on a sync thread) with each item received from a paired PC.
pub type OnReceive = Arc<dyn Fn(String, Payload) + Send + Sync>;

pub struct SyncService {
    stop: Arc<AtomicBool>,
    tx: Option<Sender<Payload>>,
    limits: Arc<Mutex<PayloadLimits>>,
    ports: Ports,
    threads: Vec<JoinHandle<()>>,
}

impl std::fmt::Debug for SyncService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncService")
            .field("ports", &self.ports)
            .finish_non_exhaustive()
    }
}

/// Per-address token buckets with a bounded table.
#[derive(Debug)]
struct Limiter {
    per: HashMap<IpAddr, RateLimiter>,
    shape: (u32, u32),
}

impl Limiter {
    fn new(shape: (u32, u32)) -> Self {
        Self {
            per: HashMap::new(),
            shape,
        }
    }

    fn allow(&mut self, ip: IpAddr) -> bool {
        if self.per.len() >= MAX_TRACKED && !self.per.contains_key(&ip) {
            self.per.clear();
        }
        let (burst, per_min) = self.shape;
        self.per
            .entry(ip)
            .or_insert_with(|| RateLimiter::new(burst, per_min))
            .allow(now_ms())
    }
}

impl SyncService {
    pub fn start(
        keys: Arc<dyn Keys>,
        limits: PayloadLimits,
        ports: Ports,
        on_receive: OnReceive,
    ) -> Result<Self, SyncError> {
        let udp = UdpSocket::bind((ports.bind, ports.discovery))?;
        let tcp = TcpListener::bind((ports.bind, ports.sync))?;
        let ports = Ports {
            discovery: udp.local_addr()?.port(),
            sync: tcp.local_addr()?.port(),
            ..ports
        };
        let stop = Arc::new(AtomicBool::new(false));
        let limits = Arc::new(Mutex::new(limits));
        let (tx, rx) = mpsc::channel();
        let mut threads = Vec::new();
        let spawn = |name: &str, f: Box<dyn FnOnce() + Send>| {
            std::thread::Builder::new()
                .name(format!("samtix-sync-{name}"))
                .spawn(f)
        };
        {
            let (stop, keys) = (Arc::clone(&stop), Arc::clone(&keys));
            let port = ports.sync;
            threads.push(spawn(
                "discovery",
                Box::new(move || discovery_loop(&udp, &stop, keys.as_ref(), port)),
            )?);
        }
        {
            let (stop, keys, limits) = (Arc::clone(&stop), Arc::clone(&keys), Arc::clone(&limits));
            threads.push(spawn(
                "listen",
                Box::new(move || listen_loop(&tcp, &stop, keys.as_ref(), &limits, &on_receive)),
            )?);
        }
        {
            let (stop, keys) = (Arc::clone(&stop), Arc::clone(&keys));
            let targets = ports.query_targets.clone();
            threads.push(spawn(
                "send",
                Box::new(move || send_loop(&rx, &stop, keys.as_ref(), &targets)),
            )?);
        }
        tracing::info!(
            "clipboard sync on (udp {}, tcp {})",
            ports.discovery,
            ports.sync
        );
        Ok(Self {
            stop,
            tx: Some(tx),
            limits,
            ports,
            threads,
        })
    }

    pub fn ports(&self) -> &Ports {
        &self.ports
    }

    /// Queue a local copy for every reachable paired PC.
    pub fn send(&self, payload: Payload) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(payload);
        }
    }

    /// A handle for queueing items from another thread.
    pub fn sender(&self) -> Sender<Payload> {
        match &self.tx {
            Some(tx) => tx.clone(),
            None => mpsc::channel().0,
        }
    }

    pub fn set_limits(&self, limits: PayloadLimits) {
        if let Ok(mut l) = self.limits.lock() {
            *l = limits;
        }
    }

    /// Stop every thread and close the ports.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.tx = None;
        // Wake the blocking listeners.
        let local = |port| SocketAddr::from((Ipv4Addr::LOCALHOST, port));
        if let Ok(s) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) {
            let _ = s.send_to(b"wake", local(self.ports.discovery));
        }
        let _ = TcpStream::connect_timeout(&local(self.ports.sync), CONNECT_TIMEOUT);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        tracing::info!("clipboard sync off");
    }
}

impl Drop for SyncService {
    fn drop(&mut self) {
        if !self.threads.is_empty() {
            self.shutdown();
        }
    }
}

fn discovery_loop(udp: &UdpSocket, stop: &AtomicBool, keys: &dyn Keys, sync_port: u16) {
    let mut limiter = Limiter::new(QUERY_LIMIT);
    let mut buf = [0u8; 512];
    while !stop.load(Ordering::SeqCst) {
        let Ok((n, from)) = udp.recv_from(&mut buf) else {
            continue;
        };
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if !is_lan(from.ip()) || !limiter.allow(from.ip()) {
            continue;
        }
        let Ok(Datagram::Query { from: who }) = Datagram::decode(&buf[..n]) else {
            continue;
        };
        let Some(id) = keys.identity() else { continue };
        // Only paired PCs learn that this PC is here.
        if id.peer_by_fingerprint(&who).is_none() || who == id.fingerprint() {
            continue;
        }
        let reply = Datagram::Reply {
            from: id.fingerprint(),
            port: sync_port,
        };
        let _ = udp.send_to(&reply.encode(), from);
    }
}

fn listen_loop(
    tcp: &TcpListener,
    stop: &AtomicBool,
    keys: &dyn Keys,
    limits: &Mutex<PayloadLimits>,
    on_receive: &OnReceive,
) {
    let mut limiter = Limiter::new(CONNECT_LIMIT);
    for conn in tcp.incoming() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = conn else { continue };
        let Ok(peer) = stream.peer_addr() else {
            continue;
        };
        if !is_lan(peer.ip()) || !limiter.allow(peer.ip()) {
            continue;
        }
        let limits = limits.lock().map(|l| *l).unwrap_or_default();
        match receive(stream, keys, &limits) {
            Ok((name, payload)) => on_receive(name, payload),
            Err(SyncError::Rejected) => {
                tracing::warn!("clipboard sync: refused an unpaired PC at {}", peer.ip());
            }
            Err(e) => tracing::debug!("clipboard sync: receive from {}: {e}", peer.ip()),
        }
    }
}

/// One incoming item: handshake, check the peer, read and decode.
fn receive(
    stream: TcpStream,
    keys: &dyn Keys,
    limits: &PayloadLimits,
) -> Result<(String, Payload), SyncError> {
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let id = keys.identity().ok_or(SyncError::Rejected)?;
    let mut s = sync_respond(stream, &id.private_key(), |k| id.peer_by_key(k).is_some())?;
    let name = id
        .peer_by_key(&s.remote_static())
        .map(|p| p.name.clone())
        .ok_or(SyncError::Rejected)?;
    let msg = s.recv_message(limits.max_message())?;
    let payload = Payload::decode(&msg, limits)?;
    Ok((name, payload))
}

/// Ask the network which paired PCs are there.
fn discover(id: &Identity, targets: &[SocketAddr]) -> Vec<(SocketAddr, Vec<u8>)> {
    let Ok(udp) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
        return Vec::new();
    };
    let _ = udp.set_broadcast(true);
    let query = Datagram::Query {
        from: id.fingerprint(),
    }
    .encode();
    for t in targets {
        let _ = udp.send_to(&query, t);
    }
    let mut found = Vec::new();
    let deadline = Instant::now() + DISCOVERY_WAIT;
    let mut buf = [0u8; 512];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || udp.set_read_timeout(Some(left)).is_err() {
            break;
        }
        let Ok((n, from)) = udp.recv_from(&mut buf) else {
            break;
        };
        if !is_lan(from.ip()) {
            continue;
        }
        if let Ok(Datagram::Reply { from: fp, port }) = Datagram::decode(&buf[..n])
            && let Some(p) = id.peer_by_fingerprint(&fp)
        {
            let addr = SocketAddr::new(from.ip(), port);
            if !found.iter().any(|(a, _)| *a == addr) {
                found.push((addr, p.key()));
            }
        }
    }
    found
}

fn send_to(addr: SocketAddr, key: &[u8], id: &Identity, msg: &[u8]) -> Result<(), SyncError> {
    let stream = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT)?;
    stream.set_read_timeout(Some(IO_TIMEOUT))?;
    stream.set_write_timeout(Some(IO_TIMEOUT))?;
    let _ = stream.set_nodelay(true);
    let mut s = sync_initiate(stream, &id.private_key(), key)?;
    s.send_message(msg)
}

fn send_loop(rx: &Receiver<Payload>, stop: &AtomicBool, keys: &dyn Keys, targets: &[SocketAddr]) {
    let mut limiter = RateLimiter::new(SEND_LIMIT.0, SEND_LIMIT.1);
    // Peer key -> (address, when found).
    let mut known: HashMap<Vec<u8>, (SocketAddr, Instant)> = HashMap::new();
    while let Ok(payload) = rx.recv() {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let Some(id) = keys.identity() else { continue };
        if id.peers.is_empty() {
            continue;
        }
        if !limiter.allow(now_ms()) {
            tracing::debug!("clipboard sync: send rate limit reached, item skipped");
            continue;
        }
        let msg = payload.encode();
        known.retain(|k, (_, at)| at.elapsed() < ADDRESS_TTL && id.peer_by_key(k).is_some());
        let all_known = id.peers.iter().all(|p| known.contains_key(&p.key()));
        if !all_known {
            for (addr, key) in discover(&id, targets) {
                known.insert(key, (addr, Instant::now()));
            }
        }
        let mut failed = Vec::new();
        for (key, (addr, _)) in &known {
            match send_to(*addr, key, &id, &msg) {
                Ok(()) => tracing::debug!("clipboard sync: sent {} bytes", msg.len()),
                Err(e) => {
                    tracing::debug!("clipboard sync: send to {addr}: {e}");
                    failed.push(key.clone());
                }
            }
        }
        for k in failed {
            known.remove(&k);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::sync::mpsc;

    use super::*;
    use crate::sync::identity::FixedKeys;

    fn loopback_ports() -> Ports {
        Ports {
            discovery: 0,
            sync: 0,
            query_targets: Vec::new(),
            bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        }
    }

    type Inbox = mpsc::Receiver<(String, Payload)>;

    fn service(id: Identity) -> (SyncService, Inbox) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let s = SyncService::start(
            Arc::new(FixedKeys(Mutex::new(id))),
            PayloadLimits::default(),
            loopback_ports(),
            Arc::new(move |name, p| {
                if let Ok(tx) = tx.lock() {
                    let _ = tx.send((name, p));
                }
            }),
        )
        .expect("start");
        (s, rx)
    }

    fn text(t: &str) -> Payload {
        Payload::Text {
            text: t.into(),
            html: None,
            rtf: None,
        }
    }

    #[test]
    fn paired_pcs_exchange_items_and_strangers_are_refused() {
        let mut a = Identity::generate().expect("a");
        let mut b = Identity::generate().expect("b");
        let stranger = Identity::generate().expect("c");
        a.add_peer("B", &b.public_key(), 1);
        b.add_peer("A", &a.public_key(), 1);

        let (svc_b, inbox_b) = service(b.clone());
        let b_disc = SocketAddr::from((Ipv4Addr::LOCALHOST, svc_b.ports().discovery));
        let b_sync = SocketAddr::from((Ipv4Addr::LOCALHOST, svc_b.ports().sync));

        // Discovery answers only paired PCs.
        assert_eq!(discover(&a, &[b_disc]).len(), 1);
        assert!(discover(&stranger, &[b_disc]).is_empty());

        // A paired PC delivers.
        send_to(b_sync, &b.public_key(), &a, &text("Samtix سمت").encode()).expect("send");
        let (from, got) = inbox_b
            .recv_timeout(Duration::from_secs(5))
            .expect("delivered");
        assert_eq!(from, "A");
        assert_eq!(got, text("Samtix سمت"));

        // A stranger who knows B's key still cannot deliver.
        let _ = send_to(b_sync, &b.public_key(), &stranger, &text("evil").encode());
        assert!(inbox_b.recv_timeout(Duration::from_millis(300)).is_err());

        // Images are refused while "sync images" is off on the receiver.
        let img = Payload::Image { png: vec![1, 2, 3] };
        let _ = send_to(b_sync, &b.public_key(), &a, &img.encode());
        assert!(inbox_b.recv_timeout(Duration::from_millis(300)).is_err());

        svc_b.stop();
        assert!(TcpStream::connect_timeout(&b_sync, Duration::from_millis(300)).is_err());
    }

    #[test]
    fn send_queue_discovers_and_delivers() {
        let mut a = Identity::generate().expect("a");
        let mut b = Identity::generate().expect("b");
        a.add_peer("B", &b.public_key(), 1);
        b.add_peer("A", &a.public_key(), 1);
        let (svc_b, inbox_b) = service(b);
        let mut ports = loopback_ports();
        ports.query_targets = vec![SocketAddr::from((
            Ipv4Addr::LOCALHOST,
            svc_b.ports().discovery,
        ))];
        let svc_a = SyncService::start(
            Arc::new(FixedKeys(Mutex::new(a))),
            PayloadLimits::default(),
            ports,
            Arc::new(|_, _| {}),
        )
        .expect("a");
        svc_a.send(text("one"));
        svc_a.send(text("two"));
        let got: Vec<Payload> = (0..2)
            .map(|_| {
                inbox_b
                    .recv_timeout(Duration::from_secs(5))
                    .expect("item")
                    .1
            })
            .collect();
        assert_eq!(got, vec![text("one"), text("two")]);
        svc_a.stop();
        svc_b.stop();
    }

    #[test]
    fn limiter_table_is_bounded() {
        let mut l = Limiter::new((1, 1));
        for i in 0..1000u32 {
            l.allow(IpAddr::V4(Ipv4Addr::from(i)));
        }
        assert!(l.per.len() <= MAX_TRACKED);
        let ip = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 9));
        assert!(l.allow(ip));
        assert!(!l.allow(ip), "burst of one");
    }
}
