//! Byte layouts of the Windows clipboard formats the tool reads and writes.
//! The platform layer only moves raw bytes; parsing and building happen here
//! so they are tested everywhere and need no `unsafe`.
//!
//! - `CF_DIB`  — `BITMAPINFOHEADER` (or V4/V5) followed by the pixels
//! - `CF_HDROP` — `DROPFILES` followed by a double-NUL terminated path list
//! - `HTML Format` (CF_HTML) is passed through unchanged.

/// Decoded image: top-down rows of `B, G, R, A` bytes (straight alpha).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bgra {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;

fn u16_at(b: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?))
}
fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn i32_at(b: &[u8], i: usize) -> Option<i32> {
    Some(i32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// Read a channel out of a 32-bit pixel with `mask` (0 = channel missing).
fn channel(px: u32, mask: u32) -> Option<u8> {
    if mask == 0 {
        return None;
    }
    let shift = mask.trailing_zeros();
    let bits = (mask >> shift).count_ones();
    let v = (px & mask) >> shift;
    Some(if bits >= 8 {
        (v >> (bits - 8)) as u8
    } else {
        ((v * 255) / ((1 << bits) - 1)) as u8
    })
}

/// Size of the `width`×`height` image in pixels, if it is at most `max`.
pub fn dib_dimensions(dib: &[u8]) -> Option<(u32, u32)> {
    let w = i32_at(dib, 4)?;
    let h = i32_at(dib, 8)?;
    (w > 0 && h != 0).then(|| (w as u32, h.unsigned_abs()))
}

/// Parse a `CF_DIB` / `CF_DIBV5` block (24- or 32-bit, uncompressed or with
/// bit fields). Returns `None` for formats the tool does not keep
/// (palettes, RLE, JPEG/PNG inside a DIB) or a truncated block.
pub fn dib_to_bgra(dib: &[u8], max_pixels: u64) -> Option<Bgra> {
    let header = u32_at(dib, 0)? as usize;
    if !(40..=124).contains(&header) {
        return None;
    }
    let width = i32_at(dib, 4)?;
    let height = i32_at(dib, 8)?;
    let bpp = u16_at(dib, 14)?;
    let compression = u32_at(dib, 16)?;
    let clr_used = u32_at(dib, 32)?;
    if width <= 0 || height == 0 || !(bpp == 24 || bpp == 32) {
        return None;
    }
    let (w, h) = (width as usize, height.unsigned_abs() as usize);
    if (w as u64) * (h as u64) > max_pixels {
        return None;
    }
    let mut data_at = header + clr_used as usize * 4;
    let (mut rm, mut gm, mut bm, mut am) = (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0);
    match compression {
        BI_RGB => {}
        BI_BITFIELDS if bpp == 32 => {
            // The masks follow a plain BITMAPINFOHEADER, or are part of a
            // V4/V5 header; either way they start at byte 40.
            if header == 40 {
                data_at += 12;
            }
            rm = u32_at(dib, 40)?;
            gm = u32_at(dib, 44)?;
            bm = u32_at(dib, 48)?;
            if header >= 56 {
                am = u32_at(dib, 52)?;
            }
        }
        _ => return None,
    }
    let stride = (w * bpp as usize / 8 + 3) & !3;
    let data = dib.get(data_at..data_at.checked_add(stride.checked_mul(h)?)?)?;
    let mut pixels = vec![0u8; w * h * 4];
    let mut any_alpha = false;
    for y in 0..h {
        // Positive height = bottom-up rows.
        let src_row = if height > 0 { h - 1 - y } else { y };
        let row = &data[src_row * stride..src_row * stride + stride];
        for x in 0..w {
            let o = (y * w + x) * 4;
            if bpp == 24 {
                pixels[o..o + 3].copy_from_slice(&row[x * 3..x * 3 + 3]);
                pixels[o + 3] = 255;
            } else {
                let px = u32::from_le_bytes([
                    row[x * 4],
                    row[x * 4 + 1],
                    row[x * 4 + 2],
                    row[x * 4 + 3],
                ]);
                pixels[o] = channel(px, bm).unwrap_or(0);
                pixels[o + 1] = channel(px, gm).unwrap_or(0);
                pixels[o + 2] = channel(px, rm).unwrap_or(0);
                let a = if compression == BI_RGB {
                    row[x * 4 + 3]
                } else {
                    channel(px, am).unwrap_or(255)
                };
                any_alpha |= a != 0;
                pixels[o + 3] = a;
            }
        }
    }
    // 32-bit BI_RGB usually leaves the fourth byte at zero: that means
    // "no alpha", not "fully transparent".
    if bpp == 32 && !any_alpha {
        for a in pixels.iter_mut().skip(3).step_by(4) {
            *a = 255;
        }
    }
    Some(Bgra {
        width: w as u32,
        height: h as u32,
        pixels,
    })
}

/// Build a bottom-up 32-bit `CF_DIB` block (`BITMAPINFOHEADER`, `BI_RGB`).
pub fn bgra_to_dib(img: &Bgra) -> Vec<u8> {
    let (w, h) = (img.width as usize, img.height as usize);
    let mut out = Vec::with_capacity(40 + w * h * 4);
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(img.width as i32).to_le_bytes());
    out.extend_from_slice(&(img.height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&BI_RGB.to_le_bytes());
    out.extend_from_slice(&((w * h * 4) as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 16]); // resolution, colors used/important
    for y in (0..h).rev() {
        out.extend_from_slice(&img.pixels[y * w * 4..(y + 1) * w * 4]);
    }
    out
}

/// Paths in a `CF_HDROP` (`DROPFILES`) block.
pub fn parse_hdrop(b: &[u8]) -> Vec<String> {
    let (Some(offset), Some(wide)) = (u32_at(b, 0), i32_at(b, 16)) else {
        return Vec::new();
    };
    let Some(list) = b.get(offset as usize..) else {
        return Vec::new();
    };
    let names: Vec<String> = if wide != 0 {
        let units: Vec<u16> = list
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        units
            .split(|u| *u == 0)
            .take_while(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    } else {
        list.split(|c| *c == 0)
            .take_while(|s| !s.is_empty())
            .map(|s| String::from_utf8_lossy(s).into_owned())
            .collect()
    };
    names
}

/// Build a wide-character `CF_HDROP` block for `paths`.
pub fn build_hdrop(paths: &[String]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&20u32.to_le_bytes()); // pFiles
    out.extend_from_slice(&[0u8; 8]); // pt
    out.extend_from_slice(&0i32.to_le_bytes()); // fNC
    out.extend_from_slice(&1i32.to_le_bytes()); // fWide
    for p in paths {
        for u in p.encode_utf16() {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out.extend_from_slice(&[0, 0]);
    }
    out.extend_from_slice(&[0, 0]);
    out
}

/// Text of a `CF_UNICODETEXT` block: UTF-16LE up to the first NUL.
pub fn utf16_text(b: &[u8]) -> String {
    let units: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|u| *u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// UTF-8 / ANSI clipboard block up to the first NUL (CF_HTML, RTF).
pub fn c_string(b: &[u8]) -> &[u8] {
    let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    &b[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Bgra {
        Bgra {
            width: 3,
            height: 2,
            pixels: vec![
                1, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 0, //
                10, 11, 12, 255, 13, 14, 15, 255, 16, 17, 18, 255,
            ],
        }
    }

    #[test]
    fn dib_round_trip() {
        let img = sample();
        let dib = bgra_to_dib(&img);
        assert_eq!(dib.len(), 40 + 3 * 2 * 4);
        assert_eq!(dib_dimensions(&dib), Some((3, 2)));
        assert_eq!(dib_to_bgra(&dib, 100), Some(img));
        assert_eq!(dib_to_bgra(&dib, 5), None, "too many pixels");
        assert_eq!(dib_to_bgra(&dib[..50], 100), None, "truncated");
    }

    #[test]
    fn dib_24_bit_and_zero_alpha() {
        // 2×1, 24-bit, top-down (negative height), row padded to 8 bytes.
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&2i32.to_le_bytes());
        dib.extend_from_slice(&(-1i32).to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&24u16.to_le_bytes());
        dib.extend_from_slice(&[0u8; 24]);
        dib.extend_from_slice(&[1, 2, 3, 4, 5, 6, 0, 0]);
        let img = dib_to_bgra(&dib, 100).expect("24-bit");
        assert_eq!(img.pixels, [1, 2, 3, 255, 4, 5, 6, 255]);

        // 32-bit BI_RGB with all alpha bytes zero is treated as opaque.
        let mut z = sample();
        for a in z.pixels.iter_mut().skip(3).step_by(4) {
            *a = 0;
        }
        let back = dib_to_bgra(&bgra_to_dib(&z), 100).expect("32-bit");
        assert!(back.pixels.iter().skip(3).step_by(4).all(|a| *a == 255));
    }

    #[test]
    fn dib_bitfields_rgba_order() {
        // 1×1, BI_BITFIELDS with R in the low byte (RGBA order).
        let mut dib = Vec::new();
        dib.extend_from_slice(&40u32.to_le_bytes());
        dib.extend_from_slice(&1i32.to_le_bytes());
        dib.extend_from_slice(&1i32.to_le_bytes());
        dib.extend_from_slice(&1u16.to_le_bytes());
        dib.extend_from_slice(&32u16.to_le_bytes());
        dib.extend_from_slice(&3u32.to_le_bytes());
        dib.extend_from_slice(&[0u8; 20]);
        dib.extend_from_slice(&0x0000_00FFu32.to_le_bytes());
        dib.extend_from_slice(&0x0000_FF00u32.to_le_bytes());
        dib.extend_from_slice(&0x00FF_0000u32.to_le_bytes());
        dib.extend_from_slice(&[0xAA, 0xBB, 0xCC, 0x00]);
        let img = dib_to_bgra(&dib, 10).expect("bitfields");
        assert_eq!(img.pixels, [0xCC, 0xBB, 0xAA, 255]);
    }

    #[test]
    fn unsupported_dibs() {
        let mut dib = bgra_to_dib(&sample());
        dib[14] = 8; // 8 bpp palette
        assert_eq!(dib_to_bgra(&dib, 100), None);
        assert_eq!(dib_to_bgra(&[1, 2, 3], 100), None);
    }

    #[test]
    fn hdrop_round_trip() {
        let paths = vec![r"C:\a\ملف.txt".to_owned(), r"D:\b".to_owned()];
        let b = build_hdrop(&paths);
        assert_eq!(parse_hdrop(&b), paths);
        assert!(parse_hdrop(&[1, 2]).is_empty());
        // ANSI variant.
        let mut ansi = vec![20, 0, 0, 0];
        ansi.extend_from_slice(&[0u8; 12]);
        ansi.extend_from_slice(&0i32.to_le_bytes());
        ansi.extend_from_slice(b"C:\\x\0C:\\y\0\0");
        assert_eq!(parse_hdrop(&ansi), ["C:\\x", "C:\\y"]);
    }

    #[test]
    fn text_blocks() {
        let mut b: Vec<u8> = "سلام hi".encode_utf16().flat_map(u16::to_le_bytes).collect();
        b.extend_from_slice(&[0, 0, 65, 0]);
        assert_eq!(utf16_text(&b), "سلام hi");
        assert_eq!(c_string(b"abc\0def"), b"abc");
        assert_eq!(c_string(b"abc"), b"abc");
    }
}
