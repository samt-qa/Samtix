//! Encrypted sessions over TCP (Noise, via the `snow` crate).
//!
//! - Sync: `Noise_XX_25519_ChaChaPoly_BLAKE2s`. Both sides prove their static
//!   key; each side then checks the other's key against its paired list, so
//!   an unpaired PC never gets past the handshake.
//! - Pairing: SPAKE2 (symmetric, over the 6-digit code) gives both sides a
//!   strong shared key without letting a listener test codes offline. That
//!   key is the PSK of `Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s`, which
//!   exchanges the static keys and device names. A wrong code fails the
//!   third handshake message; the code holder then counts the attempt.
//!   The responder ends with an encrypted "OK" so the initiator knows both
//!   sides stored the pairing.

use std::io::{Read, Write};
use std::net::TcpStream;

use samtix_clipboard_core::proto::{
    CHUNK, NOISE_MAX, NOISE_PAIR, NOISE_SYNC, PROLOGUE_PAIR, PROLOGUE_SYNC, Reassembler,
    read_frame, split_message, write_frame,
};
use spake2::{Ed25519Group, Identity as SpakeId, Password, Spake2};

use super::SyncError;

/// SPAKE2 identity string (both sides use the same: symmetric mode).
const SPAKE_ID: &[u8] = b"samtix-clipboard-pair-v1";
const PAIR_OK: &[u8] = b"OK";

/// An established encrypted channel.
pub struct Secure<S> {
    stream: S,
    transport: snow::TransportState,
    buf: Vec<u8>,
}

impl<S: Read + Write> Secure<S> {
    fn send_frame(&mut self, data: &[u8]) -> Result<(), SyncError> {
        let n = self
            .transport
            .write_message(data, &mut self.buf)
            .map_err(SyncError::noise)?;
        write_frame(&mut self.stream, &self.buf[..n])?;
        Ok(())
    }

    fn recv_frame(&mut self) -> Result<Vec<u8>, SyncError> {
        let frame = read_frame(&mut self.stream)?;
        let mut out = vec![0u8; frame.len()];
        let n = self
            .transport
            .read_message(&frame, &mut out)
            .map_err(|_| SyncError::Rejected)?;
        out.truncate(n);
        Ok(out)
    }

    /// Send one message of any size (split into Noise frames).
    pub fn send_message(&mut self, payload: &[u8]) -> Result<(), SyncError> {
        for part in split_message(payload) {
            debug_assert!(part.len() <= CHUNK);
            self.send_frame(&part)?;
        }
        Ok(())
    }

    /// Receive one message of at most `max` bytes.
    pub fn recv_message(&mut self, max: usize) -> Result<Vec<u8>, SyncError> {
        let mut r = Reassembler::new(max);
        loop {
            let part = self.recv_frame()?;
            if let Some(m) = r.push(&part)? {
                return Ok(m);
            }
        }
    }

    pub fn remote_static(&self) -> Vec<u8> {
        self.transport
            .get_remote_static()
            .map(<[u8]>::to_vec)
            .unwrap_or_default()
    }
}

fn send_hs(
    hs: &mut snow::HandshakeState,
    stream: &mut impl Write,
    payload: &[u8],
) -> Result<(), SyncError> {
    let mut buf = vec![0u8; NOISE_MAX];
    let n = hs
        .write_message(payload, &mut buf)
        .map_err(SyncError::noise)?;
    write_frame(stream, &buf[..n])?;
    Ok(())
}

fn recv_hs(hs: &mut snow::HandshakeState, stream: &mut impl Read) -> Result<Vec<u8>, SyncError> {
    let frame = read_frame(stream)?;
    let mut out = vec![0u8; NOISE_MAX];
    let n = hs
        .read_message(&frame, &mut out)
        .map_err(|_| SyncError::Rejected)?;
    out.truncate(n);
    Ok(out)
}

fn finish<S>(hs: snow::HandshakeState, stream: S) -> Result<Secure<S>, SyncError> {
    Ok(Secure {
        stream,
        transport: hs.into_transport_mode().map_err(SyncError::noise)?,
        buf: vec![0u8; NOISE_MAX],
    })
}

fn builder<'a>(
    pattern: &str,
    private_key: &'a [u8],
    prologue: &'a [u8],
) -> Result<snow::Builder<'a>, SyncError> {
    let params = pattern.parse().map_err(SyncError::noise)?;
    snow::Builder::new(params)
        .local_private_key(private_key)
        .map_err(SyncError::noise)?
        .prologue(prologue)
        .map_err(SyncError::noise)
}

/// Open a sync session to the peer whose static key must be `expect`.
pub fn sync_initiate<S: Read + Write>(
    mut stream: S,
    private_key: &[u8],
    expect: &[u8],
) -> Result<Secure<S>, SyncError> {
    let mut hs = builder(NOISE_SYNC, private_key, PROLOGUE_SYNC)?
        .build_initiator()
        .map_err(SyncError::noise)?;
    send_hs(&mut hs, &mut stream, &[])?;
    recv_hs(&mut hs, &mut stream)?;
    // The responder's key is known after message 2: stop before proving
    // our own identity to anyone else.
    if hs.get_remote_static() != Some(expect) {
        return Err(SyncError::Rejected);
    }
    send_hs(&mut hs, &mut stream, &[])?;
    finish(hs, stream)
}

/// Accept a sync session; `is_paired` decides on the initiator's key.
pub fn sync_respond<S: Read + Write>(
    mut stream: S,
    private_key: &[u8],
    is_paired: impl Fn(&[u8]) -> bool,
) -> Result<Secure<S>, SyncError> {
    let mut hs = builder(NOISE_SYNC, private_key, PROLOGUE_SYNC)?
        .build_responder()
        .map_err(SyncError::noise)?;
    recv_hs(&mut hs, &mut stream)?;
    send_hs(&mut hs, &mut stream, &[])?;
    recv_hs(&mut hs, &mut stream)?;
    match hs.get_remote_static() {
        Some(k) if is_paired(k) => finish(hs, stream),
        _ => Err(SyncError::Rejected),
    }
}

/// Run SPAKE2 on `code`; the initiator speaks first.
fn spake(
    stream: &mut (impl Read + Write),
    code: &str,
    initiator: bool,
) -> Result<[u8; 32], SyncError> {
    let (state, msg) = Spake2::<Ed25519Group>::start_symmetric(
        &Password::new(code.as_bytes()),
        &SpakeId::new(SPAKE_ID),
    );
    let theirs = if initiator {
        write_frame(stream, &msg)?;
        read_frame(stream)?
    } else {
        let theirs = read_frame(stream)?;
        write_frame(stream, &msg)?;
        theirs
    };
    let key = state.finish(&theirs).map_err(|_| SyncError::Rejected)?;
    let mut psk = [0u8; 32];
    if key.len() < 32 {
        return Err(SyncError::Rejected);
    }
    psk.copy_from_slice(&key[..32]);
    Ok(psk)
}

/// What a successful pairing learned about the other PC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paired {
    pub name: String,
    pub public_key: Vec<u8>,
}

fn name_from(payload: &[u8]) -> String {
    String::from_utf8_lossy(payload)
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect()
}

/// Pair as the PC where the code was typed.
pub fn pair_initiate(
    mut stream: TcpStream,
    code: &str,
    private_key: &[u8],
    my_name: &str,
) -> Result<Paired, SyncError> {
    let psk = spake(&mut stream, code, true)?;
    let mut hs = builder(NOISE_PAIR, private_key, PROLOGUE_PAIR)?
        .psk(3, &psk)
        .map_err(SyncError::noise)?
        .build_initiator()
        .map_err(SyncError::noise)?;
    send_hs(&mut hs, &mut stream, &[])?;
    let their_name = recv_hs(&mut hs, &mut stream)?;
    send_hs(&mut hs, &mut stream, my_name.as_bytes())?;
    let public_key = hs
        .get_remote_static()
        .map(<[u8]>::to_vec)
        .ok_or(SyncError::Rejected)?;
    let mut s = finish(hs, stream)?;
    // A wrong code makes the responder drop the connection instead.
    match s.recv_frame() {
        Ok(ok) if ok == PAIR_OK => Ok(Paired {
            name: name_from(&their_name),
            public_key,
        }),
        _ => Err(SyncError::WrongCode),
    }
}

/// Pair as the PC showing the code. `store` saves the new peer before the
/// confirmation is sent.
pub fn pair_respond(
    mut stream: TcpStream,
    code: &str,
    private_key: &[u8],
    my_name: &str,
    store: impl FnOnce(&Paired) -> Result<(), SyncError>,
) -> Result<Paired, SyncError> {
    let psk = spake(&mut stream, code, false)?;
    let mut hs = builder(NOISE_PAIR, private_key, PROLOGUE_PAIR)?
        .psk(3, &psk)
        .map_err(SyncError::noise)?
        .build_responder()
        .map_err(SyncError::noise)?;
    recv_hs(&mut hs, &mut stream)?;
    send_hs(&mut hs, &mut stream, my_name.as_bytes())?;
    let their_name = recv_hs(&mut hs, &mut stream).map_err(|_| SyncError::WrongCode)?;
    let paired = Paired {
        name: name_from(&their_name),
        public_key: hs
            .get_remote_static()
            .map(<[u8]>::to_vec)
            .ok_or(SyncError::Rejected)?,
    };
    let mut s = finish(hs, stream)?;
    store(&paired)?;
    s.send_frame(PAIR_OK)?;
    Ok(paired)
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    use super::*;
    use crate::sync::identity::Identity;

    fn pipe() -> (TcpStream, TcpStream) {
        let l = TcpListener::bind("127.0.0.1:0").expect("bind");
        let a = TcpStream::connect(l.local_addr().expect("addr")).expect("connect");
        let (b, _) = l.accept().expect("accept");
        (a, b)
    }

    #[test]
    fn sync_round_trip_between_paired_peers() {
        let a = Identity::generate().expect("a");
        let b = Identity::generate().expect("b");
        let (sa, sb) = pipe();
        let (ka, kb) = (a.public_key(), b.public_key());
        let bp = b.private_key();
        let server = thread::spawn(move || {
            let mut s = sync_respond(sb, &bp, |k| k == ka).expect("respond");
            let m = s.recv_message(1 << 20).expect("recv");
            s.send_message(b"thanks").expect("reply");
            m
        });
        let mut c = sync_initiate(sa, &a.private_key(), &kb).expect("initiate");
        let big: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
        c.send_message(&big).expect("send");
        assert_eq!(c.recv_message(100).expect("reply"), b"thanks");
        assert_eq!(c.remote_static(), kb);
        assert_eq!(server.join().expect("join"), big);
    }

    #[test]
    fn unpaired_initiator_is_rejected() {
        let a = Identity::generate().expect("a");
        let b = Identity::generate().expect("b");
        let (sa, sb) = pipe();
        let kb = b.public_key();
        let bp = b.private_key();
        let server = thread::spawn(move || sync_respond(sb, &bp, |_| false).map(|_| ()));
        let c = sync_initiate(sa, &a.private_key(), &kb);
        assert!(matches!(
            server.join().expect("join"),
            Err(SyncError::Rejected)
        ));
        // The initiator may finish its side, but nothing it sends is read.
        drop(c);
    }

    #[test]
    fn initiator_refuses_an_unexpected_responder() {
        let a = Identity::generate().expect("a");
        let b = Identity::generate().expect("b");
        let stranger = Identity::generate().expect("c");
        let (sa, sb) = pipe();
        let bp = b.private_key();
        let server = thread::spawn(move || sync_respond(sb, &bp, |_| true).map(|_| ()));
        let r = sync_initiate(sa, &a.private_key(), &stranger.public_key());
        assert!(matches!(r, Err(SyncError::Rejected)));
        assert!(
            server.join().expect("join").is_err(),
            "message 3 never came"
        );
    }

    #[test]
    fn transport_rejects_tampering() {
        let a = Identity::generate().expect("a");
        let b = Identity::generate().expect("b");
        let (sa, sb) = pipe();
        let (ka, kb) = (a.public_key(), b.public_key());
        let bp = b.private_key();
        let server = thread::spawn(move || {
            let mut s = sync_respond(sb, &bp, |k| k == ka).expect("respond");
            s.recv_message(1 << 20)
        });
        let mut c = sync_initiate(sa, &a.private_key(), &kb).expect("initiate");
        // Write a forged frame directly, bypassing the cipher.
        write_frame(&mut c.stream, &[0u8; 40]).expect("raw");
        assert!(matches!(
            server.join().expect("join"),
            Err(SyncError::Rejected)
        ));
    }

    fn pair(code_a: &str, code_b: &str) -> (Result<Paired, SyncError>, Result<Paired, SyncError>) {
        let a = Identity::generate().expect("a");
        let b = Identity::generate().expect("b");
        let (sa, sb) = pipe();
        let bp = b.private_key();
        let code_b = code_b.to_owned();
        let host = thread::spawn(move || pair_respond(sb, &code_b, &bp, "Desk سطح", |_| Ok(())));
        let join = pair_initiate(sa, code_a, &a.private_key(), "Laptop");
        let host = host.join().expect("join");
        if let (Ok(j), Ok(h)) = (&join, &host) {
            assert_eq!(j.public_key, b.public_key());
            assert_eq!(h.public_key, a.public_key());
        }
        (join, host)
    }

    #[test]
    fn pairing_with_the_right_code() {
        let (join, host) = pair("123456", "123456");
        assert_eq!(join.expect("joined").name, "Desk سطح");
        assert_eq!(host.expect("hosted").name, "Laptop");
    }

    #[test]
    fn pairing_with_a_wrong_code_fails_on_both_sides() {
        let (join, host) = pair("123456", "654321");
        assert!(join.is_err());
        assert!(matches!(host, Err(SyncError::WrongCode)));
    }

    #[test]
    fn names_are_sanitised() {
        assert_eq!(name_from(b"a\nb\x07c"), "abc");
        assert_eq!(name_from(&[b'x'; 200]).len(), 64);
    }
}
