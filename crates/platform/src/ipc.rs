//! IPC transport: a named pipe on Windows, a Unix domain socket elsewhere
//! (both via the `interprocess` crate). Messages are newline-delimited JSON as
//! defined in `samtix_core::ipc`.

use std::io::{ErrorKind, Read, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use interprocess::local_socket::{
    GenericNamespaced, Listener, ListenerNonblockingMode, ListenerOptions, Name, Stream, ToNsName,
    prelude::*,
};
use samtix_core::ipc::{self, IpcMessage, MAX_MESSAGE_LEN};

use crate::{PlatformError, Result};

/// Most connections served at the same time; further ones are dropped until
/// a slot frees up.
const MAX_CONNECTIONS: usize = 8;
/// A connection is closed after this long, whether or not the client is done.
/// Real clients write one line and disconnect immediately.
const CONNECTION_DEADLINE: Duration = Duration::from_secs(5);
/// Poll interval while waiting for a (nonblocking) client to send data.
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Total input accepted per connection.
const MAX_CONNECTION_BYTES: usize = MAX_MESSAGE_LEN * 16;
/// Pause after this many accept errors in a row, so a persistent failure
/// does not spin a CPU core.
const ACCEPT_ERRORS_BEFORE_BACKOFF: u32 = 3;
const ACCEPT_BACKOFF: Duration = Duration::from_millis(100);

/// Per-user endpoint name, so two users on one machine never talk to each
/// other's runner.
///
/// On Windows it is derived from the user's SID and the logon session id
/// (not the spoofable `USERNAME` variable); the name-based form is only a
/// fallback for when the token cannot be queried.
pub fn endpoint_name() -> String {
    #[cfg(windows)]
    if let Some(id) = crate::windows::user_session::endpoint_id() {
        return format!("{}-{}.sock", samtix_core::brand::APP_ID, id);
    }
    legacy_endpoint_name()
}

fn legacy_endpoint_name() -> String {
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    let user: String = user
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    format!("{}-{}.sock", samtix_core::brand::APP_ID, user)
}

fn name(endpoint: &str) -> Result<Name<'_>> {
    endpoint
        .to_ns_name::<GenericNamespaced>()
        .map_err(PlatformError::Io)
}

/// Send one message to the running runner.
pub fn send(msg: &IpcMessage) -> Result<()> {
    send_to(&endpoint_name(), msg)
}

pub fn send_to(endpoint: &str, msg: &IpcMessage) -> Result<()> {
    let line = ipc::encode(msg).map_err(|e| PlatformError::Os(e.to_string()))?;
    let mut stream = Stream::connect(name(endpoint)?)?;
    stream.write_all(line.as_bytes())?;
    stream.flush()?;
    Ok(())
}

/// Bind the server endpoint and serve it on background threads, calling
/// `on_message` for every valid message. Binding happens before returning, so
/// errors (e.g. endpoint already taken) are reported to the caller.
///
/// Every connection is read on its own thread (at most [`MAX_CONNECTIONS`]
/// at once, each for at most [`CONNECTION_DEADLINE`]), so a client that
/// connects and stays silent cannot hold up anyone else. `on_message` itself
/// is always called from one dispatcher thread, one message at a time.
/// Messages from one connection keep their order; messages from different
/// connections are delivered in the order they were read.
pub fn serve<F>(endpoint: &str, on_message: F) -> Result<std::thread::JoinHandle<()>>
where
    F: Fn(IpcMessage) + Send + 'static,
{
    let options = ListenerOptions::new()
        .name(name(endpoint)?)
        .nonblocking(ListenerNonblockingMode::Neither);
    // Only this user (and SYSTEM) may open the pipe.
    #[cfg(windows)]
    let options = match crate::windows::user_session::owner_only_pipe_security() {
        Some(sd) => {
            use interprocess::os::windows::local_socket::ListenerOptionsExt;
            options.security_descriptor(sd)
        }
        None => {
            tracing::warn!("ipc: cannot build the owner-only pipe rule; using the default");
            options
        }
    };
    let listener = options.create_sync()?;
    let (tx, rx) = mpsc::channel::<IpcMessage>();
    std::thread::Builder::new()
        .name("samtix-ipc-dispatch".into())
        .spawn(move || {
            for msg in rx {
                on_message(msg);
            }
        })?;
    let handle = std::thread::Builder::new()
        .name("samtix-ipc".into())
        .spawn(move || accept_loop(&listener, &tx))?;
    Ok(handle)
}

fn accept_loop(listener: &Listener, tx: &mpsc::Sender<IpcMessage>) {
    let active = Arc::new(AtomicUsize::new(0));
    let mut errors = 0u32;
    for conn in listener.incoming() {
        let stream = match conn {
            Ok(s) => {
                errors = 0;
                s
            }
            Err(e) => {
                tracing::warn!("ipc accept failed: {e}");
                errors = errors.saturating_add(1);
                if errors >= ACCEPT_ERRORS_BEFORE_BACKOFF {
                    std::thread::sleep(ACCEPT_BACKOFF);
                }
                continue;
            }
        };
        let Some(slot) = Slot::take(&active) else {
            tracing::warn!("ipc: too many open connections, dropping one");
            continue;
        };
        let tx = tx.clone();
        let spawned = std::thread::Builder::new()
            .name("samtix-ipc-conn".into())
            .spawn(move || {
                let _slot = slot;
                handle_connection(stream, CONNECTION_DEADLINE, &|m| {
                    let _ = tx.send(m);
                });
            });
        if let Err(e) = spawned {
            // The closure, and with it the slot, has been dropped.
            tracing::warn!("ipc: cannot start connection thread: {e}");
        }
    }
}

/// One of the [`MAX_CONNECTIONS`] connection slots; released on drop.
struct Slot(Arc<AtomicUsize>);

impl Slot {
    fn take(active: &Arc<AtomicUsize>) -> Option<Self> {
        // Optimistically take a slot; give it back when over the cap.
        if active.fetch_add(1, Ordering::AcqRel) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::AcqRel);
            return None;
        }
        Some(Self(Arc::clone(active)))
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Read newline-delimited messages until the client disconnects, the input
/// cap is reached or `deadline` has passed.
fn handle_connection(mut stream: Stream, deadline: Duration, on_message: &dyn Fn(IpcMessage)) {
    let end = Instant::now() + deadline;
    // Unix sockets have read timeouts; with them a read returns WouldBlock /
    // TimedOut regularly and the deadline below is checked.
    #[cfg(not(windows))]
    if let Err(e) = stream.set_recv_timeout(Some(POLL_INTERVAL * 10)) {
        tracing::debug!("ipc: cannot set a read timeout: {e}");
    }
    let mut pending: Vec<u8> = Vec::new();
    let mut total = 0usize;
    let mut buf = [0u8; 4096];
    loop {
        if !wait_readable(&stream, end) {
            tracing::debug!("ipc: connection timed out");
            return;
        }
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let n = n.min(MAX_CONNECTION_BYTES - total);
                total += n;
                pending.extend_from_slice(&buf[..n]);
                drain_lines(&mut pending, on_message);
                if total >= MAX_CONNECTION_BYTES {
                    tracing::warn!("ipc: connection exceeded its input limit");
                    return;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::Interrupted | ErrorKind::WouldBlock | ErrorKind::TimedOut
                ) => {}
            Err(e) => {
                // A client that wrote and disconnected shows up here as a
                // broken pipe.
                tracing::debug!("ipc connection closed: {e}");
                break;
            }
        }
    }
    // A last line without the trailing newline.
    dispatch_line(&pending, on_message);
}

/// Wait until a read on `stream` will not block, or `end` has passed
/// (returns `false` then).
///
/// Named pipes have no read timeouts, so on Windows the pipe is polled with
/// `PeekNamedPipe`. When peeking fails (the client went away) the read is
/// attempted anyway: on a broken pipe it returns at once.
#[cfg(windows)]
fn wait_readable(stream: &Stream, end: Instant) -> bool {
    use std::os::windows::io::AsHandle;
    let Stream::NamedPipe(pipe) = stream;
    loop {
        match crate::windows::user_session::pipe_bytes_available(pipe.as_handle()) {
            Ok(0) => {}
            Ok(_) | Err(_) => return true,
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

/// Reads time out on their own here (see `handle_connection`); only the
/// overall deadline is checked.
#[cfg(not(windows))]
fn wait_readable(_stream: &Stream, end: Instant) -> bool {
    Instant::now() < end
}

/// Hand every complete line in `pending` to `on_message` and keep the rest.
fn drain_lines(pending: &mut Vec<u8>, on_message: &dyn Fn(IpcMessage)) {
    while let Some(i) = pending.iter().position(|&b| b == b'\n') {
        let line: Vec<u8> = pending.drain(..=i).collect();
        dispatch_line(&line[..i], on_message);
    }
    if pending.len() > MAX_MESSAGE_LEN {
        // Too long to ever be valid: drop it rather than keep growing.
        tracing::warn!("ignoring oversized ipc message");
        pending.clear();
    }
}

fn dispatch_line(line: &[u8], on_message: &dyn Fn(IpcMessage)) {
    let Ok(line) = std::str::from_utf8(line) else {
        tracing::warn!("ignoring non-UTF-8 ipc message");
        return;
    };
    if line.trim().is_empty() {
        return;
    }
    match ipc::decode(line) {
        Ok(msg) => on_message(msg),
        Err(e) => tracing::warn!("ignoring malformed ipc message: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn test_endpoint(tag: &str) -> String {
        format!("samt-test-{tag}-{}.sock", std::process::id())
    }

    #[test]
    fn send_and_receive() {
        let endpoint = test_endpoint("basic");
        let (tx, rx) = mpsc::channel();
        let _server = serve(&endpoint, move |m| {
            let _ = tx.send(m);
        })
        .expect("serve");
        let msg = IpcMessage::ModuleSettingsChanged {
            module: "color_picker".into(),
        };
        send_to(&endpoint, &msg).expect("send");
        send_to(&endpoint, &IpcMessage::Ping).expect("send");
        // Separate connections are read concurrently: compare as a set.
        let got: Vec<IpcMessage> = (0..2)
            .map(|_| rx.recv_timeout(Duration::from_secs(5)).expect("recv"))
            .collect();
        assert!(got.contains(&msg), "{got:?}");
        assert!(got.contains(&IpcMessage::Ping), "{got:?}");
    }

    #[test]
    fn messages_on_one_connection_keep_their_order() {
        let endpoint = test_endpoint("order");
        let (tx, rx) = mpsc::channel();
        let _server = serve(&endpoint, move |m| {
            let _ = tx.send(m);
        })
        .expect("serve");
        let msgs: Vec<IpcMessage> = (0..20)
            .map(|i| IpcMessage::ModuleSettingsChanged {
                module: format!("m{i}"),
            })
            .collect();
        let mut stream = Stream::connect(name(&endpoint).expect("name")).expect("connect");
        for m in &msgs {
            stream
                .write_all(ipc::encode(m).expect("encode").as_bytes())
                .expect("write");
        }
        stream.flush().expect("flush");
        drop(stream);
        for m in &msgs {
            assert_eq!(&rx.recv_timeout(Duration::from_secs(5)).expect("recv"), m);
        }
    }

    #[test]
    fn a_silent_client_does_not_block_others() {
        let endpoint = test_endpoint("stall");
        let (tx, rx) = mpsc::channel();
        let _server = serve(&endpoint, move |m| {
            let _ = tx.send(m);
        })
        .expect("serve");
        // Connects and never writes nor disconnects.
        let idle = Stream::connect(name(&endpoint).expect("name")).expect("connect");
        send_to(&endpoint, &IpcMessage::Ping).expect("send");
        // Well before the idle connection's deadline.
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).expect("recv"),
            IpcMessage::Ping
        );
        drop(idle);
    }

    #[test]
    fn idle_connections_are_dropped_after_the_deadline() {
        let endpoint = test_endpoint("deadline");
        let (tx, rx) = mpsc::channel();
        let _server = serve(&endpoint, move |m| {
            let _ = tx.send(m);
        })
        .expect("serve");
        // More idle connections than there are slots.
        let idle: Vec<Stream> = (0..MAX_CONNECTIONS + 2)
            .map(|_| Stream::connect(name(&endpoint).expect("name")).expect("connect"))
            .collect();
        // Once the idle ones time out, every slot is free again.
        let start = Instant::now();
        let mut delivered = false;
        while start.elapsed() < CONNECTION_DEADLINE * 3 {
            let _ = send_to(&endpoint, &IpcMessage::Ping);
            if rx.recv_timeout(Duration::from_millis(250)).is_ok() {
                delivered = true;
                break;
            }
        }
        drop(idle);
        assert!(delivered, "message never got through");
    }

    #[test]
    fn line_splitting() {
        let got = RefCell::new(Vec::new());
        let sink = |m: IpcMessage| got.borrow_mut().push(m);
        let mut pending = b"{\"type\":\"ping\"}\n\n garbage\n{\"type\":\"qu".to_vec();
        drain_lines(&mut pending, &sink);
        assert_eq!(*got.borrow(), vec![IpcMessage::Ping]);
        pending.extend_from_slice(b"it\"}");
        drain_lines(&mut pending, &sink);
        dispatch_line(&pending, &sink);
        assert_eq!(*got.borrow(), vec![IpcMessage::Ping, IpcMessage::Quit]);

        let mut huge = vec![b'x'; MAX_MESSAGE_LEN + 1];
        drain_lines(&mut huge, &sink);
        assert!(huge.is_empty());
    }

    #[test]
    fn slots_are_capped_and_released() {
        let active = Arc::new(AtomicUsize::new(0));
        let slots: Vec<Slot> = (0..MAX_CONNECTIONS)
            .map(|_| Slot::take(&active).expect("slot"))
            .collect();
        assert!(Slot::take(&active).is_none());
        drop(slots);
        assert_eq!(active.load(Ordering::Acquire), 0);
        assert!(Slot::take(&active).is_some());
    }

    #[test]
    fn endpoint_name_is_stable_and_well_formed() {
        let a = endpoint_name();
        assert_eq!(a, endpoint_name());
        assert!(a.starts_with(samtix_core::brand::APP_ID), "{a}");
        assert!(
            a.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)),
            "{a}"
        );
        #[cfg(windows)]
        assert!(a.contains("-S-1-"), "{a}");
    }
}
