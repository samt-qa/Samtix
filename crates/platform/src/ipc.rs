//! IPC transport: a named pipe on Windows, a Unix domain socket elsewhere
//! (both via the `interprocess` crate). Messages are newline-delimited JSON as
//! defined in `samtix_core::ipc`.

use std::io::{BufRead, BufReader, Read, Write};

use interprocess::local_socket::{
    GenericNamespaced, ListenerNonblockingMode, ListenerOptions, Name, Stream, ToNsName, prelude::*,
};
use samtix_core::ipc::{self, IpcMessage, MAX_MESSAGE_LEN};

use crate::{PlatformError, Result};

/// Per-user endpoint name, so two users on one machine never talk to each
/// other's runner.
pub fn endpoint_name() -> String {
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

/// Bind the server endpoint and serve it on a background thread, calling
/// `on_message` for every valid message. Binding happens before returning, so
/// errors (e.g. endpoint already taken) are reported to the caller.
pub fn serve<F>(endpoint: &str, on_message: F) -> Result<std::thread::JoinHandle<()>>
where
    F: Fn(IpcMessage) + Send + 'static,
{
    let listener = ListenerOptions::new()
        .name(name(endpoint)?)
        .nonblocking(ListenerNonblockingMode::Neither)
        .create_sync()?;
    let handle = std::thread::Builder::new()
        .name("samtix-ipc".into())
        .spawn(move || {
            for conn in listener.incoming() {
                match conn {
                    Ok(stream) => handle_connection(stream, &on_message),
                    Err(e) => tracing::warn!("ipc accept failed: {e}"),
                }
            }
        })?;
    Ok(handle)
}

fn handle_connection<F: Fn(IpcMessage)>(stream: Stream, on_message: &F) {
    // Bound the total input per connection so a misbehaving client cannot
    // make us allocate without limit.
    let reader = BufReader::new(stream.take((MAX_MESSAGE_LEN * 16) as u64));
    for line in reader.lines() {
        match line {
            Ok(line) if line.trim().is_empty() => {}
            Ok(line) => match ipc::decode(&line) {
                Ok(msg) => on_message(msg),
                Err(e) => tracing::warn!("ignoring malformed ipc message: {e}"),
            },
            Err(e) => {
                tracing::debug!("ipc connection closed: {e}");
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn send_and_receive() {
        let endpoint = format!("samt-test-{}.sock", std::process::id());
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
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).expect("recv"), msg);
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).expect("recv"),
            IpcMessage::Ping
        );
    }
}
