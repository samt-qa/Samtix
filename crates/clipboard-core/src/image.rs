//! Images in the history are kept as PNG (a 1080p screenshot is about 8 MB
//! as a raw bitmap and usually well under 1 MB as PNG) plus a small
//! thumbnail for the list.

use crate::formats::Bgra;

#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    #[error("PNG encoding failed: {0}")]
    Encode(String),
    #[error("PNG decoding failed: {0}")]
    Decode(String),
    #[error("image too large")]
    TooLarge,
}

/// Encode straight-alpha BGRA as RGBA PNG (fast compression: screenshots
/// compress well and the encode runs once per copy).
pub fn encode_png(img: &Bgra) -> Result<Vec<u8>, ImageError> {
    let expected = img.width as usize * img.height as usize * 4;
    if img.pixels.len() != expected || img.width == 0 || img.height == 0 {
        return Err(ImageError::Encode(
            "pixel buffer does not match size".into(),
        ));
    }
    let mut rgba = img.pixels.clone();
    for px in rgba.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, img.width, img.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        let mut w = enc
            .write_header()
            .map_err(|e| ImageError::Encode(e.to_string()))?;
        w.write_image_data(&rgba)
            .map_err(|e| ImageError::Encode(e.to_string()))?;
        w.finish().map_err(|e| ImageError::Encode(e.to_string()))?;
    }
    Ok(out)
}

/// Decode a PNG (any colour type, 8 or 16 bit) to straight-alpha BGRA,
/// refusing images with more than `max_pixels` pixels.
pub fn decode_png(bytes: &[u8], max_pixels: u64) -> Result<Bgra, ImageError> {
    let limits = png::Limits {
        bytes: (max_pixels.saturating_mul(8)).min(usize::MAX as u64) as usize,
    };
    let mut dec = png::Decoder::new_with_limits(std::io::Cursor::new(bytes), limits);
    dec.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = dec
        .read_info()
        .map_err(|e| ImageError::Decode(e.to_string()))?;
    let (w, h) = {
        let info = reader.info();
        (info.width, info.height)
    };
    if u64::from(w) * u64::from(h) > max_pixels {
        return Err(ImageError::TooLarge);
    }
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| ImageError::Decode("size overflow".into()))?;
    let mut buf = vec![0u8; size];
    let frame = reader
        .next_frame(&mut buf)
        .map_err(|e| ImageError::Decode(e.to_string()))?;
    let n = w as usize * h as usize;
    let mut pixels = Vec::with_capacity(n * 4);
    let data = &buf[..frame.buffer_size()];
    let line = frame.line_size;
    let ch = match frame.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        png::ColorType::Indexed => return Err(ImageError::Decode("palette not expanded".into())),
    };
    for y in 0..h as usize {
        let row = data
            .get(y * line..y * line + w as usize * ch)
            .ok_or_else(|| ImageError::Decode("short row".into()))?;
        for p in row.chunks_exact(ch) {
            let (r, g, b, a) = match ch {
                1 => (p[0], p[0], p[0], 255),
                2 => (p[0], p[0], p[0], p[1]),
                3 => (p[0], p[1], p[2], 255),
                _ => (p[0], p[1], p[2], p[3]),
            };
            pixels.extend_from_slice(&[b, g, r, a]);
        }
    }
    Ok(Bgra {
        width: w,
        height: h,
        pixels,
    })
}

/// Width and height stored in a PNG header, without decoding the pixels.
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(..8)? != b"\x89PNG\r\n\x1a\n" || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?);
    Some((w, h))
}

/// Downscale to fit in `max_side`×`max_side` (box filter, aspect kept).
/// Images that already fit are copied unchanged.
pub fn thumbnail(img: &Bgra, max_side: u32) -> Bgra {
    let (w, h) = (img.width.max(1), img.height.max(1));
    let scale = (f64::from(max_side) / f64::from(w.max(h))).min(1.0);
    let tw = ((f64::from(w) * scale).round() as u32).max(1);
    let th = ((f64::from(h) * scale).round() as u32).max(1);
    if (tw, th) == (img.width, img.height) {
        return img.clone();
    }
    let mut out = vec![0u8; tw as usize * th as usize * 4];
    for ty in 0..th {
        let y0 = (u64::from(ty) * u64::from(h) / u64::from(th)) as u32;
        let y1 = ((u64::from(ty + 1) * u64::from(h)).div_ceil(u64::from(th)) as u32).max(y0 + 1);
        for tx in 0..tw {
            let x0 = (u64::from(tx) * u64::from(w) / u64::from(tw)) as u32;
            let x1 =
                ((u64::from(tx + 1) * u64::from(w)).div_ceil(u64::from(tw)) as u32).max(x0 + 1);
            let mut acc = [0u64; 4];
            let mut n = 0u64;
            for y in y0..y1.min(h) {
                for x in x0..x1.min(w) {
                    let i = (y as usize * w as usize + x as usize) * 4;
                    if let Some(px) = img.pixels.get(i..i + 4) {
                        for (a, v) in acc.iter_mut().zip(px) {
                            *a += u64::from(*v);
                        }
                    }
                    n += 1;
                }
            }
            let o = (ty as usize * tw as usize + tx as usize) * 4;
            for (d, a) in out[o..o + 4].iter_mut().zip(acc) {
                *d = (a / n.max(1)) as u8;
            }
        }
    }
    Bgra {
        width: tw,
        height: th,
        pixels: out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32) -> Bgra {
        let mut pixels = Vec::new();
        for y in 0..h {
            for x in 0..w {
                pixels.extend_from_slice(&[(x * 7) as u8, (y * 5) as u8, 200, 255 - x as u8]);
            }
        }
        Bgra {
            width: w,
            height: h,
            pixels,
        }
    }

    #[test]
    fn png_round_trip() {
        let img = gradient(37, 21);
        let png = encode_png(&img).expect("encode");
        assert_eq!(png_dimensions(&png), Some((37, 21)));
        let back = decode_png(&png, 10_000).expect("decode");
        assert_eq!(back, img);
        assert!(matches!(decode_png(&png, 100), Err(ImageError::TooLarge)));
        assert!(decode_png(b"not a png", 100).is_err());
        assert_eq!(png_dimensions(b"nope"), None);
    }

    #[test]
    fn encode_rejects_bad_buffers() {
        let mut img = gradient(4, 4);
        img.pixels.pop();
        assert!(encode_png(&img).is_err());
    }

    #[test]
    fn thumbnails_keep_aspect() {
        let t = thumbnail(&gradient(200, 100), 64);
        assert_eq!((t.width, t.height), (64, 32));
        assert_eq!(t.pixels.len(), 64 * 32 * 4);
        let t = thumbnail(&gradient(10, 300), 64);
        assert_eq!((t.width, t.height), (2, 64));
        let small = gradient(8, 8);
        assert_eq!(thumbnail(&small, 64), small);
        // A flat colour stays the same colour.
        let flat = Bgra {
            width: 9,
            height: 9,
            pixels: [10u8, 20, 30, 255].repeat(81),
        };
        let t = thumbnail(&flat, 4);
        assert!(t.pixels.chunks(4).all(|p| p == [10, 20, 30, 255]));
    }
}
