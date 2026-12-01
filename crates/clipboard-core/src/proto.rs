//! Wire format of the LAN sync between the user's own PCs.
//!
//! Transport: TCP on the local network only. Every message is a frame
//! `[u16 big-endian length][bytes]`; after the Noise handshake every frame
//! is one Noise transport message (at most 65535 bytes), so an item is sent
//! as a header frame plus chunks (see [`split_message`]). The cryptography
//! itself (Noise via `snow`, SPAKE2 for pairing) lives in the module crate;
//! this file holds the parts that need no crypto: framing, payload encoding
//! with size limits, discovery datagrams, rate limiting, address checks and
//! pairing codes.

use std::io::{self, Read, Write};
use std::net::IpAddr;

use crate::Millis;

pub const PROTOCOL_VERSION: u8 = 1;
/// UDP: "where is paired device X?" (only while sync is on).
pub const DISCOVERY_PORT: u16 = 47850;
/// TCP: encrypted item transfer (only while sync is on).
pub const SYNC_PORT: u16 = 47851;
/// UDP: "who is showing a pairing code?" (only while a code is shown).
pub const PAIR_DISCOVERY_PORT: u16 = 47852;
/// TCP: pairing handshake (only while a code is shown).
pub const PAIR_PORT: u16 = 47853;

/// Noise pattern for item transfer: both sides prove their long-term key,
/// then each checks the other's key against its paired list.
pub const NOISE_SYNC: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
/// Noise pattern for pairing: the PSK is the SPAKE2 key derived from the code.
pub const NOISE_PAIR: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
pub const PROLOGUE_SYNC: &[u8] = b"samtix-clipboard-sync-v1";
pub const PROLOGUE_PAIR: &[u8] = b"samtix-clipboard-pair-v1";

/// Largest Noise message and the payload that fits in it.
pub const NOISE_MAX: usize = 65535;
pub const CHUNK: usize = NOISE_MAX - 16;

const MAGIC: &[u8; 6] = b"SMTXCB";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProtoError {
    #[error("malformed message")]
    Malformed,
    #[error("unsupported protocol version {0}")]
    Version(u8),
    #[error("message too large")]
    TooLarge,
    #[error("content type not allowed by the settings")]
    NotAllowed,
}

// ---------------------------------------------------------------------------
// Frames
// ---------------------------------------------------------------------------

pub fn write_frame(w: &mut impl Write, data: &[u8]) -> io::Result<()> {
    let len = u16::try_from(data.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame too large"))?;
    w.write_all(&len.to_be_bytes())?;
    w.write_all(data)?;
    w.flush()
}

pub fn read_frame(r: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut len = [0u8; 2];
    r.read_exact(&mut len)?;
    let mut buf = vec![0u8; usize::from(u16::from_be_bytes(len))];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

// ---------------------------------------------------------------------------
// Discovery datagrams
// ---------------------------------------------------------------------------

/// Short public identifier of a device: the first 8 bytes of its static
/// X25519 public key (enough to route; the handshake checks the whole key).
pub type Fingerprint = [u8; 8];

pub fn fingerprint(public_key: &[u8]) -> Fingerprint {
    let mut f = [0u8; 8];
    for (d, s) in f.iter_mut().zip(public_key) {
        *d = *s;
    }
    f
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Datagram {
    /// Broadcast by a device that wants to send: answer if you are paired
    /// with `from`.
    Query { from: Fingerprint },
    /// Unicast answer: "I am `from`, my sync port is `port`".
    Reply { from: Fingerprint, port: u16 },
    /// Broadcast by the PC where a code is typed.
    PairQuery,
    /// Answer from the PC showing a code.
    PairReply { port: u16, name: String },
}

impl Datagram {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.push(PROTOCOL_VERSION);
        match self {
            Datagram::Query { from } => {
                out.push(1);
                out.extend_from_slice(from);
            }
            Datagram::Reply { from, port } => {
                out.push(2);
                out.extend_from_slice(from);
                out.extend_from_slice(&port.to_be_bytes());
            }
            Datagram::PairQuery => out.push(3),
            Datagram::PairReply { port, name } => {
                out.push(4);
                out.extend_from_slice(&port.to_be_bytes());
                let name: String = name.chars().take(64).collect();
                out.extend_from_slice(name.as_bytes());
            }
        }
        out
    }

    pub fn decode(b: &[u8]) -> Result<Self, ProtoError> {
        if b.len() < 8 || &b[..6] != MAGIC {
            return Err(ProtoError::Malformed);
        }
        if b[6] != PROTOCOL_VERSION {
            return Err(ProtoError::Version(b[6]));
        }
        let body = &b[8..];
        let fp = |s: &[u8]| -> Result<Fingerprint, ProtoError> {
            s.get(..8)
                .and_then(|f| f.try_into().ok())
                .ok_or(ProtoError::Malformed)
        };
        let port = |s: &[u8]| -> Result<u16, ProtoError> {
            s.get(..2)
                .map(|p| u16::from_be_bytes([p[0], p[1]]))
                .ok_or(ProtoError::Malformed)
        };
        match b[7] {
            1 if body.len() == 8 => Ok(Datagram::Query { from: fp(body)? }),
            2 if body.len() == 10 => Ok(Datagram::Reply {
                from: fp(body)?,
                port: port(&body[8..])?,
            }),
            3 if body.is_empty() => Ok(Datagram::PairQuery),
            4 if body.len() >= 2 && body.len() <= 2 + 64 * 4 => Ok(Datagram::PairReply {
                port: port(body)?,
                name: String::from_utf8_lossy(&body[2..]).into_owned(),
            }),
            _ => Err(ProtoError::Malformed),
        }
    }
}

// ---------------------------------------------------------------------------
// Payloads
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileBlob {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    Text {
        text: String,
        html: Option<Vec<u8>>,
        rtf: Option<Vec<u8>>,
    },
    Image {
        png: Vec<u8>,
    },
    Files(Vec<FileBlob>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PayloadLimits {
    pub max_text: usize,
    pub max_image: usize,
    pub max_files_total: usize,
    pub max_file_count: usize,
    pub allow_images: bool,
    pub allow_files: bool,
}

impl PayloadLimits {
    /// The largest message any allowed payload can produce (plus framing).
    pub fn max_message(&self) -> usize {
        let mut m = self.max_text * 3 + 1024;
        if self.allow_images {
            m = m.max(self.max_image + 1024);
        }
        if self.allow_files {
            m = m.max(self.max_files_total + self.max_file_count * 300 + 1024);
        }
        m
    }
}

impl Default for PayloadLimits {
    fn default() -> Self {
        Self {
            max_text: 1024 * 1024,
            max_image: 16 * 1024 * 1024,
            max_files_total: 32 * 1024 * 1024,
            max_file_count: 64,
            allow_images: false,
            allow_files: false,
        }
    }
}

fn put_blob(out: &mut Vec<u8>, b: &[u8]) {
    out.extend_from_slice(&(b.len() as u32).to_be_bytes());
    out.extend_from_slice(b);
}

fn put_opt(out: &mut Vec<u8>, b: Option<&[u8]>) {
    match b {
        Some(b) => {
            out.push(1);
            put_blob(out, b);
        }
        None => out.push(0),
    }
}

struct Cursor<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn u8(&mut self) -> Result<u8, ProtoError> {
        let v = *self.b.get(self.at).ok_or(ProtoError::Malformed)?;
        self.at += 1;
        Ok(v)
    }
    fn u32(&mut self) -> Result<usize, ProtoError> {
        let s = self
            .b
            .get(self.at..self.at + 4)
            .ok_or(ProtoError::Malformed)?;
        self.at += 4;
        Ok(u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize)
    }
    fn blob(&mut self, max: usize) -> Result<&'a [u8], ProtoError> {
        let n = self.u32()?;
        if n > max {
            return Err(ProtoError::TooLarge);
        }
        let s = self
            .b
            .get(self.at..self.at + n)
            .ok_or(ProtoError::Malformed)?;
        self.at += n;
        Ok(s)
    }
    fn opt(&mut self, max: usize) -> Result<Option<Vec<u8>>, ProtoError> {
        match self.u8()? {
            0 => Ok(None),
            1 => Ok(Some(self.blob(max)?.to_vec())),
            _ => Err(ProtoError::Malformed),
        }
    }
    fn done(&self) -> Result<(), ProtoError> {
        if self.at == self.b.len() {
            Ok(())
        } else {
            Err(ProtoError::Malformed)
        }
    }
}

impl Payload {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![PROTOCOL_VERSION];
        match self {
            Payload::Text { text, html, rtf } => {
                out.push(1);
                put_blob(&mut out, text.as_bytes());
                put_opt(&mut out, html.as_deref());
                put_opt(&mut out, rtf.as_deref());
            }
            Payload::Image { png } => {
                out.push(2);
                put_blob(&mut out, png);
            }
            Payload::Files(files) => {
                out.push(3);
                out.extend_from_slice(&(files.len() as u32).to_be_bytes());
                for f in files {
                    put_blob(&mut out, f.name.as_bytes());
                    put_blob(&mut out, &f.data);
                }
            }
        }
        out
    }

    /// Decode and enforce the receiver's limits and switches.
    pub fn decode(b: &[u8], limits: &PayloadLimits) -> Result<Self, ProtoError> {
        let mut c = Cursor { b, at: 0 };
        let v = c.u8()?;
        if v != PROTOCOL_VERSION {
            return Err(ProtoError::Version(v));
        }
        let p = match c.u8()? {
            1 => {
                let text = String::from_utf8(c.blob(limits.max_text)?.to_vec())
                    .map_err(|_| ProtoError::Malformed)?;
                let html = c.opt(limits.max_text * 2)?;
                let rtf = c.opt(limits.max_text * 2)?;
                Payload::Text { text, html, rtf }
            }
            2 => {
                if !limits.allow_images {
                    return Err(ProtoError::NotAllowed);
                }
                Payload::Image {
                    png: c.blob(limits.max_image)?.to_vec(),
                }
            }
            3 => {
                if !limits.allow_files {
                    return Err(ProtoError::NotAllowed);
                }
                let n = c.u32()?;
                if n == 0 || n > limits.max_file_count {
                    return Err(ProtoError::TooLarge);
                }
                let mut total = 0usize;
                let mut files = Vec::with_capacity(n);
                for _ in 0..n {
                    let name = String::from_utf8(c.blob(1024)?.to_vec())
                        .map_err(|_| ProtoError::Malformed)?;
                    let data = c.blob(limits.max_files_total)?.to_vec();
                    total += data.len();
                    if total > limits.max_files_total {
                        return Err(ProtoError::TooLarge);
                    }
                    let name = safe_file_name(&name).ok_or(ProtoError::Malformed)?;
                    files.push(FileBlob { name, data });
                }
                Payload::Files(files)
            }
            _ => return Err(ProtoError::Malformed),
        };
        c.done()?;
        Ok(p)
    }
}

/// A received file name made safe to create inside a folder: no path parts,
/// no reserved device names, no trailing dots or spaces.
pub fn safe_file_name(name: &str) -> Option<String> {
    let base = name.rsplit(['\\', '/']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim_end_matches(['.', ' ']).trim().to_owned();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return None;
    }
    let stem = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: &[&str] = &["CON", "PRN", "AUX", "NUL"];
    let reserved = RESERVED.contains(&stem.as_str())
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        return Some(format!("_{cleaned}"));
    }
    Some(cleaned.chars().take(200).collect())
}

// ---------------------------------------------------------------------------
// Chunking
// ---------------------------------------------------------------------------

/// Split an encoded payload into Noise-sized plaintexts: a header with the
/// total length, then the chunks.
pub fn split_message(payload: &[u8]) -> Vec<Vec<u8>> {
    let mut out = vec![{
        let mut h = vec![b'M'];
        h.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        h
    }];
    out.extend(payload.chunks(CHUNK).map(<[u8]>::to_vec));
    out
}

/// Collects chunks until the announced length is reached.
#[derive(Debug)]
pub struct Reassembler {
    max: usize,
    expected: Option<usize>,
    buf: Vec<u8>,
}

impl Reassembler {
    pub fn new(max: usize) -> Self {
        Self {
            max,
            expected: None,
            buf: Vec::new(),
        }
    }

    /// Feed one decrypted frame. Returns the payload once complete.
    pub fn push(&mut self, part: &[u8]) -> Result<Option<Vec<u8>>, ProtoError> {
        match self.expected {
            None => {
                if part.len() != 5 || part[0] != b'M' {
                    return Err(ProtoError::Malformed);
                }
                let n = u32::from_be_bytes([part[1], part[2], part[3], part[4]]) as usize;
                if n > self.max {
                    return Err(ProtoError::TooLarge);
                }
                self.expected = Some(n);
                self.buf = Vec::with_capacity(n.min(1 << 20));
                if n == 0 {
                    return Ok(Some(Vec::new()));
                }
                Ok(None)
            }
            Some(n) => {
                if self.buf.len() + part.len() > n {
                    return Err(ProtoError::Malformed);
                }
                self.buf.extend_from_slice(part);
                if self.buf.len() == n {
                    self.expected = None;
                    Ok(Some(std::mem::take(&mut self.buf)))
                } else {
                    Ok(None)
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Rate limiting and address checks
// ---------------------------------------------------------------------------

/// Token bucket: `capacity` actions at once, refilled at `per_minute`.
#[derive(Debug, Clone)]
pub struct RateLimiter {
    capacity: f64,
    per_ms: f64,
    tokens: f64,
    last: Option<Millis>,
}

impl RateLimiter {
    pub fn new(capacity: u32, per_minute: u32) -> Self {
        Self {
            capacity: f64::from(capacity),
            per_ms: f64::from(per_minute) / 60_000.0,
            tokens: f64::from(capacity),
            last: None,
        }
    }

    pub fn allow(&mut self, now: Millis) -> bool {
        if let Some(last) = self.last {
            let elapsed = now.saturating_sub(last) as f64;
            self.tokens = (self.tokens + elapsed * self.per_ms).min(self.capacity);
        }
        self.last = Some(now);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Addresses sync talks to: private IPv4 ranges, link-local and loopback
/// (loopback is used by the tests). Never a public address.
pub fn is_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        IpAddr::V6(v6) => {
            let seg = v6.segments()[0];
            v6.is_loopback() || (seg & 0xffc0) == 0xfe80 || (seg & 0xfe00) == 0xfc00
        }
    }
}

// ---------------------------------------------------------------------------
// Pairing codes
// ---------------------------------------------------------------------------

/// Six digits from 32 random bits (bias below 0.03 %).
pub fn code_from_random(r: u32) -> String {
    format!("{:06}", r % 1_000_000)
}

/// Accept what people type: spaces, dashes, Arabic-Indic or Persian digits.
pub fn normalize_code(input: &str) -> Option<String> {
    let mut out = String::new();
    for c in input.chars() {
        let d = match c {
            '0'..='9' => c,
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            ' ' | '-' | '\u{00A0}' | '\u{2009}' => continue,
            _ => return None,
        };
        out.push(d);
    }
    (out.len() == 6).then_some(out)
}

/// `123456` → `123 456` for display.
pub fn display_code(code: &str) -> String {
    if code.len() == 6 && code.is_ascii() {
        format!("{} {}", &code[..3], &code[3..])
    } else {
        code.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_round_trip() {
        let mut buf = Vec::new();
        write_frame(&mut buf, b"hello").expect("write");
        write_frame(&mut buf, b"").expect("write");
        let mut r = &buf[..];
        assert_eq!(read_frame(&mut r).expect("read"), b"hello");
        assert_eq!(read_frame(&mut r).expect("read"), b"");
        assert!(read_frame(&mut r).is_err(), "eof");
        assert!(write_frame(&mut Vec::new(), &vec![0; 70_000]).is_err());
        // Truncated frame.
        let mut r: &[u8] = &[0, 5, b'a'];
        assert!(read_frame(&mut r).is_err());
    }

    #[test]
    fn datagrams_round_trip_and_reject_garbage() {
        let all = [
            Datagram::Query { from: [1; 8] },
            Datagram::Reply {
                from: [2; 8],
                port: 47851,
            },
            Datagram::PairQuery,
            Datagram::PairReply {
                port: 47853,
                name: "مكتب".into(),
            },
        ];
        for d in all {
            assert_eq!(Datagram::decode(&d.encode()), Ok(d));
        }
        assert_eq!(Datagram::decode(b"hello"), Err(ProtoError::Malformed));
        let mut q = Datagram::PairQuery.encode();
        q[6] = 9;
        assert_eq!(Datagram::decode(&q), Err(ProtoError::Version(9)));
        let mut q = Datagram::Query { from: [1; 8] }.encode();
        q.push(0);
        assert_eq!(Datagram::decode(&q), Err(ProtoError::Malformed));
        assert_eq!(fingerprint(&[9u8; 32]), [9; 8]);
    }

    fn all_allowed() -> PayloadLimits {
        PayloadLimits {
            allow_images: true,
            allow_files: true,
            ..PayloadLimits::default()
        }
    }

    #[test]
    fn payloads_round_trip() {
        let all = [
            Payload::Text {
                text: "نص text".into(),
                html: Some(b"<b>x</b>".to_vec()),
                rtf: None,
            },
            Payload::Image { png: vec![1, 2, 3] },
            Payload::Files(vec![FileBlob {
                name: "a.txt".into(),
                data: b"abc".to_vec(),
            }]),
        ];
        for p in all {
            assert_eq!(Payload::decode(&p.encode(), &all_allowed()), Ok(p));
        }
    }

    #[test]
    fn payload_limits_are_enforced() {
        let text_only = PayloadLimits::default();
        let img = Payload::Image { png: vec![0; 10] }.encode();
        assert_eq!(
            Payload::decode(&img, &text_only),
            Err(ProtoError::NotAllowed)
        );
        let files = Payload::Files(vec![FileBlob {
            name: "a".into(),
            data: vec![1],
        }])
        .encode();
        assert_eq!(
            Payload::decode(&files, &text_only),
            Err(ProtoError::NotAllowed)
        );

        let small = PayloadLimits {
            max_text: 4,
            ..PayloadLimits::default()
        };
        let long = Payload::Text {
            text: "hello".into(),
            html: None,
            rtf: None,
        }
        .encode();
        assert_eq!(Payload::decode(&long, &small), Err(ProtoError::TooLarge));

        let mut trailing = Payload::Image { png: vec![1] }.encode();
        trailing.push(0);
        assert_eq!(
            Payload::decode(&trailing, &all_allowed()),
            Err(ProtoError::Malformed)
        );
        assert_eq!(
            Payload::decode(&[PROTOCOL_VERSION, 9], &all_allowed()),
            Err(ProtoError::Malformed)
        );
        assert_eq!(
            Payload::decode(&[], &all_allowed()),
            Err(ProtoError::Malformed)
        );
        // A length field pointing past the end.
        assert_eq!(
            Payload::decode(&[PROTOCOL_VERSION, 2, 0, 0, 0, 9, 1], &all_allowed()),
            Err(ProtoError::Malformed)
        );
        assert!(all_allowed().max_message() > PayloadLimits::default().max_message());
    }

    #[test]
    fn received_file_names_are_made_safe() {
        assert_eq!(
            safe_file_name("..\\..\\evil.exe").as_deref(),
            Some("evil.exe")
        );
        assert_eq!(safe_file_name("/etc/passwd").as_deref(), Some("passwd"));
        assert_eq!(safe_file_name("a:b?.txt").as_deref(), Some("a_b_.txt"));
        assert_eq!(safe_file_name("CON.txt").as_deref(), Some("_CON.txt"));
        assert_eq!(safe_file_name("com1").as_deref(), Some("_com1"));
        assert_eq!(safe_file_name("name. . ").as_deref(), Some("name"));
        assert_eq!(safe_file_name(".."), None);
        assert_eq!(safe_file_name("dir/"), None);
        assert_eq!(safe_file_name("تقرير.pdf").as_deref(), Some("تقرير.pdf"));
    }

    #[test]
    fn chunking_round_trip() {
        let payload: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
        let parts = split_message(&payload);
        assert_eq!(parts.len(), 1 + payload.len().div_ceil(CHUNK));
        assert!(parts.iter().all(|p| p.len() <= CHUNK));
        let mut r = Reassembler::new(1 << 20);
        let mut done = None;
        for p in &parts {
            if let Some(full) = r.push(p).expect("push") {
                done = Some(full);
            }
        }
        assert_eq!(done, Some(payload));

        let mut r = Reassembler::new(10);
        assert_eq!(
            r.push(&split_message(&[0; 11])[0]),
            Err(ProtoError::TooLarge)
        );
        let mut r = Reassembler::new(10);
        assert_eq!(r.push(b"junk"), Err(ProtoError::Malformed));
        let mut r = Reassembler::new(10);
        assert_eq!(r.push(&split_message(&[])[0]), Ok(Some(Vec::new())));
        let mut r = Reassembler::new(10);
        r.push(&split_message(&[1, 2])[0]).expect("header");
        assert_eq!(r.push(&[1, 2, 3]), Err(ProtoError::Malformed), "overrun");
    }

    #[test]
    fn rate_limiter() {
        let mut r = RateLimiter::new(2, 60); // 1 per second
        assert!(r.allow(0));
        assert!(r.allow(0));
        assert!(!r.allow(10));
        assert!(!r.allow(900));
        assert!(r.allow(1_100));
        assert!(!r.allow(1_200));
        assert!(r.allow(60_000));
        assert!(r.allow(60_000), "refill is capped at capacity");
        assert!(!r.allow(60_000));
    }

    #[test]
    fn only_local_addresses() {
        let ok = [
            "192.168.1.5",
            "10.0.0.1",
            "172.16.4.4",
            "169.254.1.1",
            "127.0.0.1",
            "fe80::1",
            "fd00::5",
            "::1",
        ];
        for a in ok {
            assert!(is_lan(a.parse().expect("ip")), "{a}");
        }
        for a in ["8.8.8.8", "172.32.0.1", "100.64.0.1", "2001:db8::1"] {
            assert!(!is_lan(a.parse().expect("ip")), "{a}");
        }
    }

    #[test]
    fn pairing_codes() {
        assert_eq!(code_from_random(42), "000042");
        assert_eq!(code_from_random(u32::MAX), "967295");
        assert_eq!(normalize_code("123 456").as_deref(), Some("123456"));
        assert_eq!(normalize_code("١٢٣-٤٥٦").as_deref(), Some("123456"));
        assert_eq!(normalize_code("۱۲۳۴۵۶").as_deref(), Some("123456"));
        assert_eq!(normalize_code("12345"), None);
        assert_eq!(normalize_code("12345a"), None);
        assert_eq!(display_code("123456"), "123 456");
        assert_eq!(display_code("12"), "12");
    }
}
