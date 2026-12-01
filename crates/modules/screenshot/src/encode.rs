//! PNG and JPEG encoding of captured images (pure Rust: `png`, `jpeg-encoder`).
//!
//! PNG is written as 8-bit RGB (screenshots are opaque, so no alpha channel)
//! with the `png` crate's fast filter/deflate preset, which keeps encoding a
//! 4K capture well under the time of a blink. JPEG keeps full color
//! resolution (4:4:4) at high quality, where chroma subsampling would blur
//! colored text, and uses the usual 4:2:0 below that.

use jpeg_encoder::{ColorType, Encoder as JpegEncoder, SamplingFactor};
use samtix_platform::screenshot::{Image, ImageFormat};

/// From this quality up, JPEG keeps every chroma sample.
pub const FULL_CHROMA_FROM: u8 = 85;

#[derive(Debug)]
pub struct EncodeError(pub String);

impl std::fmt::Display for EncodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

pub fn encode(
    image: &Image,
    format: ImageFormat,
    jpeg_quality: u8,
) -> Result<Vec<u8>, EncodeError> {
    let expected = image.width as usize * image.height as usize * 4;
    if image.width == 0 || image.height == 0 || image.bgra.len() != expected {
        return Err(EncodeError("empty or inconsistent image".into()));
    }
    match format {
        ImageFormat::Png => png(image),
        ImageFormat::Jpeg => jpeg(image, jpeg_quality),
    }
}

fn rgb(image: &Image) -> Vec<u8> {
    let mut out = Vec::with_capacity(image.bgra.len() / 4 * 3);
    for px in image.bgra.as_chunks::<4>().0 {
        out.extend_from_slice(&[px[2], px[1], px[0]]);
    }
    out
}

fn png(image: &Image) -> Result<Vec<u8>, EncodeError> {
    let err = |e: png::EncodingError| EncodeError(format!("PNG: {e}"));
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, image.width, image.height);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        // 96 DPI, so editors show the capture at its real size.
        enc.set_pixel_dims(Some(png::PixelDimensions {
            xppu: 3780,
            yppu: 3780,
            unit: png::Unit::Meter,
        }));
        let mut w = enc.write_header().map_err(err)?;
        w.write_image_data(&rgb(image)).map_err(err)?;
        w.finish().map_err(err)?;
    }
    Ok(out)
}

/// Chroma sampling for `quality`.
pub fn jpeg_sampling(quality: u8) -> SamplingFactor {
    if quality >= FULL_CHROMA_FROM {
        SamplingFactor::F_1_1
    } else {
        SamplingFactor::F_2_2
    }
}

fn jpeg(image: &Image, quality: u8) -> Result<Vec<u8>, EncodeError> {
    let (w, h) = (
        u16::try_from(image.width).map_err(|_| EncodeError("too wide for JPEG".into()))?,
        u16::try_from(image.height).map_err(|_| EncodeError("too tall for JPEG".into()))?,
    );
    let mut out = Vec::new();
    let mut enc = JpegEncoder::new(&mut out, quality.clamp(1, 100));
    enc.set_sampling_factor(jpeg_sampling(quality));
    enc.encode(&image.bgra, w, h, ColorType::Bgra)
        .map_err(|e| EncodeError(format!("JPEG: {e}")))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32) -> Image {
        let mut bgra = Vec::new();
        for y in 0..h {
            for x in 0..w {
                bgra.extend_from_slice(&[(x * 7) as u8, (y * 5) as u8, 0x8A, 255]);
            }
        }
        Image {
            width: w,
            height: h,
            bgra,
        }
    }

    #[test]
    fn png_round_trips_exactly() {
        let img = gradient(37, 21);
        let bytes = encode(&img, ImageFormat::Png, 90).expect("png");
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        let dec = png::Decoder::new(std::io::Cursor::new(bytes));
        let mut r = dec.read_info().expect("info");
        let mut buf = vec![0; r.output_buffer_size().expect("size")];
        let info = r.next_frame(&mut buf).expect("frame");
        assert_eq!((info.width, info.height), (37, 21));
        assert_eq!(info.color_type, png::ColorType::Rgb);
        assert_eq!(buf[..info.buffer_size()], rgb(&img)[..]);
    }

    #[test]
    fn jpeg_has_markers_and_size() {
        let img = gradient(64, 40);
        let bytes = encode(&img, ImageFormat::Jpeg, 90).expect("jpeg");
        assert_eq!(&bytes[..2], &[0xFF, 0xD8], "SOI");
        assert_eq!(&bytes[bytes.len() - 2..], &[0xFF, 0xD9], "EOI");
        // SOF0 carries height then width.
        let sof = bytes
            .windows(2)
            .position(|w| w == [0xFF, 0xC0])
            .expect("SOF0");
        let h = u16::from_be_bytes([bytes[sof + 5], bytes[sof + 6]]);
        let w = u16::from_be_bytes([bytes[sof + 7], bytes[sof + 8]]);
        assert_eq!((w, h), (64, 40));
        let low = encode(&img, ImageFormat::Jpeg, 20).expect("jpeg");
        assert!(low.len() < bytes.len(), "lower quality, smaller file");
    }

    #[test]
    fn sampling_choice() {
        assert_eq!(jpeg_sampling(90) as u8, SamplingFactor::F_1_1 as u8);
        assert_eq!(jpeg_sampling(60) as u8, SamplingFactor::F_2_2 as u8);
    }

    #[test]
    fn rejects_bad_images() {
        let bad = Image {
            width: 2,
            height: 2,
            bgra: vec![0; 3],
        };
        assert!(encode(&bad, ImageFormat::Png, 90).is_err());
        let empty = Image {
            width: 0,
            height: 0,
            bgra: vec![],
        };
        assert!(encode(&empty, ImageFormat::Jpeg, 90).is_err());
    }
}
