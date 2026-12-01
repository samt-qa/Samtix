//! On-disk format of a persisted history (used only when "keep history after
//! restart" is on). The module encrypts every byte of it with DPAPI before it
//! touches the disk; this module only defines the plain layout:
//!
//! - one index document (JSON) with every entry's metadata, text, rich text
//!   and file list, plus a small PNG thumbnail per image;
//! - one file per image (`<id>.png`), so adding an image never rewrites the
//!   others.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::formats::Bgra;
use crate::history::{Content, Entry, ImageContent, Origin, TextContent};
use crate::image;

pub const INDEX_FORMAT: u32 = 1;
/// Side of the thumbnails kept in the list.
pub const THUMB_SIDE: u32 = 48;

#[derive(Debug, Serialize, Deserialize)]
struct Index {
    format: u32,
    entries: Vec<Stored>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    id: u64,
    created: u64,
    used: u64,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    remote: Option<String>,
    #[serde(flatten)]
    body: Body,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Body {
    Text {
        text: String,
        #[serde(default)]
        html: Option<String>,
        #[serde(default)]
        rtf: Option<String>,
    },
    Image {
        width: u32,
        height: u32,
        /// Hex of a small PNG thumbnail.
        #[serde(default)]
        thumb: String,
    },
    Files {
        paths: Vec<String>,
    },
}

/// File name of an image entry's PNG next to the index.
pub fn image_file(id: u64) -> String {
    format!("{id}.png")
}

pub fn hex(bytes: &[u8]) -> String {
    const D: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push(char::from(D[usize::from(b >> 4)]));
        s.push(char::from(D[usize::from(b & 15)]));
    }
    s
}

pub fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Serialise the entries (images by reference to their own file).
pub fn encode_index(entries: &[Entry]) -> Vec<u8> {
    let entries = entries
        .iter()
        .map(|e| Stored {
            id: e.id,
            created: e.created,
            used: e.used,
            pinned: e.pinned,
            remote: match &e.origin {
                Origin::Local => None,
                Origin::Remote(n) => Some(n.clone()),
            },
            body: match &e.content {
                Content::Text(t) => Body::Text {
                    text: t.text.clone(),
                    html: t
                        .html
                        .as_ref()
                        .and_then(|h| String::from_utf8(h.clone()).ok()),
                    rtf: t
                        .rtf
                        .as_ref()
                        .and_then(|r| String::from_utf8(r.clone()).ok()),
                },
                Content::Image(i) => Body::Image {
                    width: i.width,
                    height: i.height,
                    thumb: i
                        .thumb
                        .as_ref()
                        .and_then(|t| image::encode_png(t).ok())
                        .map(|p| hex(&p))
                        .unwrap_or_default(),
                },
                Content::Files(f) => Body::Files { paths: f.clone() },
            },
        })
        .collect();
    serde_json::to_vec(&Index {
        format: INDEX_FORMAT,
        entries,
    })
    .unwrap_or_default()
}

/// Parse an index. `load_png(id)` returns the image file of an image entry;
/// entries whose image is missing are dropped. A damaged or newer index
/// yields an empty history rather than an error.
pub fn decode_index(bytes: &[u8], mut load_png: impl FnMut(u64) -> Option<Vec<u8>>) -> Vec<Entry> {
    let Ok(index) = serde_json::from_slice::<Index>(bytes) else {
        return Vec::new();
    };
    if index.format != INDEX_FORMAT {
        return Vec::new();
    }
    index
        .entries
        .into_iter()
        .filter_map(|s| {
            let content = match s.body {
                Body::Text { text, html, rtf } => Content::Text(TextContent {
                    text,
                    html: html.map(String::into_bytes),
                    rtf: rtf.map(String::into_bytes),
                }),
                Body::Image {
                    width,
                    height,
                    thumb,
                } => {
                    let png = load_png(s.id)?;
                    let thumb = unhex(&thumb)
                        .and_then(|p| image::decode_png(&p, u64::from(THUMB_SIDE).pow(2)).ok())
                        .map(Arc::new);
                    Content::Image(ImageContent {
                        width,
                        height,
                        png: Arc::new(png),
                        thumb,
                    })
                }
                Body::Files { paths } => Content::Files(paths),
            };
            let origin = s.remote.map_or(Origin::Local, Origin::Remote);
            let mut e = Entry::new(s.id, content, origin, s.created, s.used);
            e.pinned = s.pinned;
            Some(e)
        })
        .collect()
}

/// Build the list thumbnail of a decoded image.
pub fn make_thumb(img: &Bgra) -> Arc<Bgra> {
    Arc::new(image::thumbnail(img, THUMB_SIDE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{History, Limits};

    #[test]
    fn hex_round_trip() {
        assert_eq!(hex(&[0, 1, 0xab, 0xff]), "0001abff");
        assert_eq!(unhex("0001abff"), Some(vec![0, 1, 0xab, 0xff]));
        assert_eq!(unhex("abc"), None);
        assert_eq!(unhex("zz"), None);
    }

    #[test]
    fn index_round_trip() {
        let limits = Limits {
            max_items: 10,
            max_bytes: 1 << 20,
            keep_days: 0,
        };
        let mut h = History::new();
        let img = Bgra {
            width: 2,
            height: 2,
            pixels: [9u8, 8, 7, 255].repeat(4),
        };
        let png = image::encode_png(&img).expect("png");
        let image_id = h
            .add(
                Content::Image(ImageContent {
                    width: 2,
                    height: 2,
                    png: Arc::new(png.clone()),
                    thumb: Some(make_thumb(&img)),
                }),
                Origin::Local,
                1,
                limits,
            )
            .id;
        let text_id = h
            .add(
                Content::Text(TextContent {
                    text: "سلام".into(),
                    html: Some(b"<b>x</b>".to_vec()),
                    rtf: Some(b"{\\rtf1 x}".to_vec()),
                }),
                Origin::Remote("Laptop".into()),
                2,
                limits,
            )
            .id;
        h.set_pinned(text_id, true);
        h.add(
            Content::Files(vec![r"C:\a.txt".into()]),
            Origin::Local,
            3,
            limits,
        );

        let bytes = encode_index(h.entries());
        let loaded = decode_index(&bytes, |id| (id == image_id).then(|| png.clone()));
        let back = History::from_entries(loaded);
        assert_eq!(back.entries(), h.entries());

        // A missing image file drops only that entry.
        let loaded = decode_index(&bytes, |_| None);
        assert_eq!(loaded.len(), 2);
    }

    #[test]
    fn damaged_or_future_index_is_empty() {
        assert!(decode_index(b"garbage", |_| None).is_empty());
        assert!(decode_index(br#"{"format":99,"entries":[]}"#, |_| None).is_empty());
        assert_eq!(image_file(7), "7.png");
    }
}
