//! Turning clipboard formats into history content and back, and into sync
//! payloads. No OS calls: the platform hands over raw bytes.

use std::sync::Arc;

use samtix_clipboard_core::config::{MAX_FILES, MAX_IMAGE_PIXELS, MAX_TEXT_BYTES};
use samtix_clipboard_core::formats::{self, Bgra};
use samtix_clipboard_core::history::{Content, ImageContent, TextContent};
use samtix_clipboard_core::proto::{FileBlob, Payload, PayloadLimits, safe_file_name};
use samtix_clipboard_core::{image, persist, text};
use samtix_platform::clipboard_tool::{ClipData, ClipMeta, ReadRequest};

/// What the current settings want kept from a copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    pub rich: bool,
    pub images: bool,
    pub files: bool,
    /// Largest PNG kept.
    pub max_image_bytes: usize,
}

/// Formats to read for this copy (one kind: files, else text, else image),
/// or `None` when nothing wanted is there.
pub fn request(meta: &ClipMeta, w: &Wanted) -> Option<ReadRequest> {
    if meta.has_files {
        return w.files.then_some(ReadRequest {
            files: true,
            max_bytes: 1 << 20,
            ..Default::default()
        });
    }
    if meta.has_text || meta.has_html {
        return Some(ReadRequest {
            text: true,
            html: w.rich || !meta.has_text,
            // HTML carries the formatting for nearly every app. Asking for
            // RTF as well makes Word and Excel render it on every copy, so
            // it is read only when it is the sole rich format.
            rtf: w.rich && !meta.has_html,
            max_bytes: MAX_TEXT_BYTES,
            ..Default::default()
        });
    }
    if meta.has_image && w.images {
        let (width, height) = meta.image_size?;
        let pixels = u64::from(width) * u64::from(height);
        if pixels == 0 || pixels > MAX_IMAGE_PIXELS {
            return None;
        }
        // Room for an uncompressed DIB of that size.
        let max = usize::try_from(pixels * 4 + 4096).ok()?;
        return Some(ReadRequest {
            image: true,
            max_bytes: max,
            ..Default::default()
        });
    }
    None
}

fn text_content(data: &mut ClipData, rich: bool) -> Option<Content> {
    let html = data.html.take().map(|h| formats::c_string(&h).to_vec());
    let mut t = data.text.take().unwrap_or_default();
    if t.trim().is_empty()
        && let Some(h) = &html
    {
        t = text::html_to_text(&String::from_utf8_lossy(h));
    }
    if t.trim().is_empty() || t.len() > MAX_TEXT_BYTES {
        return None;
    }
    let html = if rich { html } else { None };
    // RTF is kept only when there is no HTML (see `request`).
    let rtf = if rich && html.is_none() {
        data.rtf.take().map(|r| formats::c_string(&r).to_vec())
    } else {
        None
    };
    Some(Content::Text(TextContent { text: t, html, rtf }))
}

/// Image content from PNG bytes (validated and thumbnailed).
pub fn image_from_png(png: Vec<u8>, max_bytes: usize) -> Option<Content> {
    if png.len() > max_bytes {
        return None;
    }
    let img = image::decode_png(&png, MAX_IMAGE_PIXELS).ok()?;
    Some(image_content(&img, png))
}

fn image_content(img: &Bgra, png: Vec<u8>) -> Content {
    Content::Image(ImageContent {
        width: img.width,
        height: img.height,
        png: Arc::new(png),
        thumb: Some(persist::make_thumb(img)),
    })
}

/// Build history content from what was read. Image conversion can take a
/// moment for big pictures; callers may run this off the UI thread.
pub fn to_content(mut data: ClipData, w: &Wanted) -> Option<Content> {
    if let Some(h) = &data.hdrop {
        let mut files = formats::parse_hdrop(h);
        files.truncate(MAX_FILES);
        return (!files.is_empty()).then_some(Content::Files(files));
    }
    if data.text.is_some() || data.html.is_some() {
        return text_content(&mut data, w.rich);
    }
    if let Some(png) = data.png.take() {
        return image_from_png(png, w.max_image_bytes);
    }
    if let Some(dib) = data.dib.take() {
        let img = formats::dib_to_bgra(&dib, MAX_IMAGE_PIXELS)?;
        let png = image::encode_png(&img).ok()?;
        return (png.len() <= w.max_image_bytes).then(|| image_content(&img, png));
    }
    None
}

/// What to put on the clipboard to paste `content`. `plain` keeps text only.
pub fn to_clip(content: &Content, plain: bool) -> ClipData {
    match content {
        Content::Text(t) => ClipData {
            text: Some(t.text.clone()),
            html: if plain { None } else { t.html.clone() },
            rtf: if plain { None } else { t.rtf.clone() },
            ..Default::default()
        },
        Content::Image(i) => ClipData {
            png: Some(i.png.as_ref().clone()),
            // Most apps only read CF_DIB.
            dib: image::decode_png(&i.png, MAX_IMAGE_PIXELS)
                .ok()
                .map(|img| formats::bgra_to_dib(&img)),
            ..Default::default()
        },
        Content::Files(f) if plain => ClipData {
            text: Some(f.join("\r\n")),
            ..Default::default()
        },
        Content::Files(f) => ClipData {
            hdrop: Some(formats::build_hdrop(f)),
            text: Some(f.join("\r\n")),
            ..Default::default()
        },
    }
}

/// Sync payload for a local copy, if the settings allow sending it.
pub fn to_payload(content: &Content, limits: &PayloadLimits) -> Option<Payload> {
    match content {
        Content::Text(t) if t.text.len() <= limits.max_text => Some(Payload::Text {
            text: t.text.clone(),
            html: t.html.clone().filter(|h| h.len() <= limits.max_text),
            rtf: t.rtf.clone().filter(|r| r.len() <= limits.max_text),
        }),
        Content::Image(i) if limits.allow_images && i.png.len() <= limits.max_image => {
            Some(Payload::Image {
                png: i.png.as_ref().clone(),
            })
        }
        Content::Files(paths) if limits.allow_files => {
            let mut blobs = Vec::new();
            let mut total = 0usize;
            for p in paths.iter().take(limits.max_file_count) {
                let meta = std::fs::metadata(p).ok()?;
                if !meta.is_file() {
                    // Folders are not sent.
                    return None;
                }
                total += meta.len() as usize;
                if total > limits.max_files_total {
                    return None;
                }
                blobs.push(FileBlob {
                    name: safe_file_name(text::file_name(p))?,
                    data: std::fs::read(p).ok()?,
                });
            }
            (!blobs.is_empty()).then_some(Payload::Files(blobs))
        }
        _ => None,
    }
}

/// History content and clipboard data for a received item. Received files
/// are saved into `inbox` first (never overwriting anything).
pub fn from_payload(
    payload: Payload,
    inbox: &std::path::Path,
    max_image_bytes: usize,
) -> Option<Content> {
    match payload {
        Payload::Text { text, html, rtf } => {
            (!text.trim().is_empty()).then_some(Content::Text(TextContent { text, html, rtf }))
        }
        Payload::Image { png } => image_from_png(png, max_image_bytes.max(png_len_cap())),
        Payload::Files(blobs) => {
            std::fs::create_dir_all(inbox).ok()?;
            let mut paths = Vec::new();
            for b in blobs {
                let name = safe_file_name(&b.name)?;
                let path = unique_path(inbox, &name);
                // create_new: never replace an existing file.
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&path)
                    .ok()?;
                std::io::Write::write_all(&mut f, &b.data).ok()?;
                paths.push(path.to_string_lossy().into_owned());
            }
            (!paths.is_empty()).then_some(Content::Files(paths))
        }
    }
}

/// Received images were already size-checked by the payload limits.
fn png_len_cap() -> usize {
    PayloadLimits::default().max_image
}

fn unique_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    (2..1000)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Wanted = Wanted {
        rich: true,
        images: true,
        files: true,
        max_image_bytes: 8 << 20,
    };

    fn red(w: u32, h: u32) -> Bgra {
        Bgra {
            width: w,
            height: h,
            pixels: [0, 0, 255, 255].repeat((w * h) as usize),
        }
    }

    #[test]
    fn request_prefers_files_then_text_then_image() {
        let mut m = ClipMeta {
            has_files: true,
            has_text: true,
            has_image: true,
            image_size: Some((10, 10)),
            ..Default::default()
        };
        assert!(request(&m, &ALL).is_some_and(|r| r.files && !r.text));
        assert!(
            request(
                &m,
                &Wanted {
                    files: false,
                    ..ALL
                }
            )
            .is_none()
        );
        m.has_files = false;
        let r = request(&m, &ALL).expect("text");
        assert!(r.text && r.html && r.rtf && !r.image);
        m.has_html = true;
        m.has_rtf = true;
        let r = request(&m, &ALL).expect("text");
        assert!(r.html && !r.rtf, "RTF skipped when HTML is there");
        m.has_html = false;
        let r = request(&m, &Wanted { rich: false, ..ALL }).expect("plain");
        assert!(r.text && !r.html && !r.rtf);
        m.has_text = false;
        assert!(request(&m, &ALL).is_some_and(|r| r.image));
        assert!(
            request(
                &m,
                &Wanted {
                    images: false,
                    ..ALL
                }
            )
            .is_none()
        );
        m.image_size = Some((100_000, 100_000));
        assert!(request(&m, &ALL).is_none(), "too many pixels");
    }

    #[test]
    fn text_with_rich_formats() {
        let d = ClipData {
            text: Some("Samtix سمت".into()),
            html: Some(b"<b>Samtix</b>\0\0".to_vec()),
            rtf: Some(b"{\\rtf1}\0".to_vec()),
            ..Default::default()
        };
        let Some(Content::Text(t)) = to_content(d.clone(), &ALL) else {
            panic!("text");
        };
        assert_eq!(t.text, "Samtix سمت");
        assert_eq!(t.html.as_deref(), Some(&b"<b>Samtix</b>"[..]));
        assert!(t.rtf.is_none(), "HTML is enough; RTF is not kept");
        let rtf_only = ClipData {
            text: Some("Samtix".into()),
            rtf: Some(b"{\\rtf1}\0".to_vec()),
            ..Default::default()
        };
        let Some(Content::Text(r)) = to_content(rtf_only, &ALL) else {
            panic!("text");
        };
        assert_eq!(r.rtf.as_deref(), Some(&b"{\\rtf1}"[..]));
        assert!(to_clip(&Content::Text(r), false).rtf.is_some());
        let Some(Content::Text(p)) = to_content(d, &Wanted { rich: false, ..ALL }) else {
            panic!("text");
        };
        assert!(p.html.is_none() && p.rtf.is_none());
        let back = to_clip(&Content::Text(t.clone()), true);
        assert_eq!(back.text.as_deref(), Some("Samtix سمت"));
        assert!(back.html.is_none());
        assert!(to_clip(&Content::Text(t), false).html.is_some());
    }

    #[test]
    fn html_only_falls_back_to_text_and_blank_is_ignored() {
        let d = ClipData {
            html: Some(b"Version:0.9\r\n<html><body>Hi <i>there</i></body></html>".to_vec()),
            ..Default::default()
        };
        let Some(Content::Text(t)) = to_content(d, &ALL) else {
            panic!("text");
        };
        assert!(t.text.contains("Hi") && t.text.contains("there"));
        let blank = ClipData {
            text: Some("  \n".into()),
            ..Default::default()
        };
        assert!(to_content(blank, &ALL).is_none());
    }

    #[test]
    fn images_from_dib_and_png() {
        let img = red(30, 20);
        let dib = formats::bgra_to_dib(&img);
        let Some(Content::Image(i)) = to_content(
            ClipData {
                dib: Some(dib),
                ..Default::default()
            },
            &ALL,
        ) else {
            panic!("image");
        };
        assert_eq!((i.width, i.height), (30, 20));
        assert!(i.thumb.is_some());
        let clip = to_clip(&Content::Image(i.clone()), false);
        assert!(clip.png.is_some() && clip.dib.is_some());
        // Over the size limit.
        let small = Wanted {
            max_image_bytes: 10,
            ..ALL
        };
        assert!(image_from_png(i.png.as_ref().clone(), small.max_image_bytes).is_none());
        assert!(image_from_png(b"not a png".to_vec(), 1 << 20).is_none());
    }

    #[test]
    fn files_and_plain_file_paste() {
        let paths = vec![r"C:\a\one.txt".to_owned(), r"C:\b\two سمت.png".to_owned()];
        let d = ClipData {
            hdrop: Some(formats::build_hdrop(&paths)),
            ..Default::default()
        };
        let c = to_content(d, &ALL).expect("files");
        assert_eq!(c, Content::Files(paths.clone()));
        let plain = to_clip(&c, true);
        assert!(plain.hdrop.is_none());
        assert_eq!(
            plain.text.as_deref(),
            Some("C:\\a\\one.txt\r\nC:\\b\\two سمت.png")
        );
        assert!(to_clip(&c, false).hdrop.is_some());
    }

    #[test]
    fn payloads_follow_the_switches() {
        let limits = PayloadLimits::default();
        let t = Content::text("hello");
        assert!(matches!(
            to_payload(&t, &limits),
            Some(Payload::Text { .. })
        ));
        let Some(Content::Image(i)) =
            image_from_png(image::encode_png(&red(4, 4)).expect("png"), 1 << 20)
        else {
            panic!("image");
        };
        let img = Content::Image(i);
        assert!(to_payload(&img, &limits).is_none(), "images off by default");
        let on = PayloadLimits {
            allow_images: true,
            ..limits
        };
        assert!(matches!(to_payload(&img, &on), Some(Payload::Image { .. })));
        assert!(to_payload(&Content::Files(vec!["x".into()]), &limits).is_none());
    }

    #[test]
    fn received_files_never_overwrite() {
        let dir = tempfile::tempdir().expect("tmp");
        std::fs::write(dir.path().join("a.txt"), b"mine").expect("seed");
        let p = Payload::Files(vec![
            FileBlob {
                name: "a.txt".into(),
                data: b"theirs".to_vec(),
            },
            FileBlob {
                name: "b".into(),
                data: b"2".to_vec(),
            },
        ]);
        let Some(Content::Files(paths)) = from_payload(p, dir.path(), 1 << 20) else {
            panic!("files");
        };
        assert_eq!(
            std::fs::read(dir.path().join("a.txt")).expect("mine"),
            b"mine"
        );
        assert!(paths[0].ends_with("a (2).txt"));
        assert_eq!(std::fs::read(&paths[0]).expect("theirs"), b"theirs");
        assert!(paths[1].ends_with('b'));
        let t = Payload::Text {
            text: "x".into(),
            html: None,
            rtf: None,
        };
        assert_eq!(from_payload(t, dir.path(), 1), Some(Content::text("x")));
    }
}
