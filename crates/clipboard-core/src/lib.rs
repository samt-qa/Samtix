//! Pure logic of the Samtix Clipboard tool ("الحافظة"): no OS calls, so all of
//! it is unit-tested on every platform.
//!
//! - [`config`]  — settings parsing with clamping and fallbacks
//! - [`history`] — the history store: dedupe, pin, expiry, eviction, search
//! - [`text`]    — search normalisation (Arabic-aware), previews, direction
//! - [`formats`] — Windows clipboard byte formats (`CF_DIB`, `CF_HDROP`, `CF_HTML`)
//! - [`image`]   — PNG encode/decode and thumbnails
//! - [`stack`]   — the paste stack (FIFO / LIFO)
//! - [`persist`] — the on-disk index format (encryption is done by the caller)
//! - [`proto`]   — LAN sync wire format: frames, chunks, discovery, limits,
//!   rate limiting, pairing codes
//!
//! Behaviour notes come from Windows' own clipboard history (Win+V): items
//! marked `ExcludeClipboardContentFromMonitorProcessing`,
//! `CanIncludeInClipboardHistory = 0` or `CanUploadToCloudClipboard = 0` are
//! never stored, and pinned items survive clearing and expiry.

pub mod config;
pub mod formats;
pub mod history;
pub mod image;
pub mod persist;
pub mod proto;
pub mod stack;
pub mod text;

/// Milliseconds since the Unix epoch. The caller passes "now" in, so every
/// function here stays deterministic and testable.
pub type Millis = u64;

pub const DAY_MS: Millis = 24 * 60 * 60 * 1000;

/// 64-bit FNV-1a, used to detect duplicate clipboard contents quickly (the
/// store still compares the contents before treating two items as equal).
pub fn fnv1a(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for b in *part {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        // Separator so ("ab","c") and ("a","bc") differ.
        h ^= 0xff;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_separates_parts() {
        assert_ne!(fnv1a(&[b"ab", b"c"]), fnv1a(&[b"a", b"bc"]));
        assert_eq!(fnv1a(&[b"x"]), fnv1a(&[b"x"]));
    }
}
