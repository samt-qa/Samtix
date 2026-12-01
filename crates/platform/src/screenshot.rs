//! Screen capture, region selection, image clipboard and the small native
//! windows of the Screenshot module.
//!
//! Nothing here runs while idle: the region overlay, the clipboard owner
//! window, the "PNG or JPEG?" dialog and the toast are created on demand on
//! the caller's thread (the runner's UI thread) and destroyed when done.
//! Image encoding is not done here: the module hands an encoder callback in
//! [`ClipboardImage::encode`], so this crate stays free of codecs.
//!
//! The pure parts (rectangles, crop, `CF_DIB` and `CF_HDROP` payloads, the
//! shutter sound and the "is this a folder paste?" rule) live in this file and
//! are unit-tested on every OS.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::{Point, Rect, Result};

/// A captured image: top-down rows of `BGRA` pixels (alpha always 255).
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Image")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

impl Image {
    /// `0xRRGGBB` of the pixel at (`x`, `y`), if inside.
    pub fn pixel(&self, x: u32, y: u32) -> Option<u32> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = ((y * self.width + x) * 4) as usize;
        let p = self.bgra.get(i..i + 3)?;
        Some(u32::from(p[2]) << 16 | u32::from(p[1]) << 8 | u32::from(p[0]))
    }

    /// The part of the image inside `r` (image coordinates), or `None` when
    /// nothing of `r` is inside.
    pub fn crop(&self, r: Rect) -> Option<Image> {
        let bounds = Rect {
            x: 0,
            y: 0,
            width: i32::try_from(self.width).ok()?,
            height: i32::try_from(self.height).ok()?,
        };
        let r = intersect(r, bounds)?;
        let (w, h) = (r.width as usize, r.height as usize);
        let stride = self.width as usize * 4;
        let mut bgra = Vec::with_capacity(w * h * 4);
        for y in r.y as usize..r.y as usize + h {
            let start = y * stride + r.x as usize * 4;
            bgra.extend_from_slice(self.bgra.get(start..start + w * 4)?);
        }
        Some(Image {
            width: w as u32,
            height: h as u32,
            bgra,
        })
    }
}

/// File format of a saved or pasted screenshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

impl ImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }

    /// Whether `path` already has this format's extension.
    pub fn matches(self, path: &Path) -> bool {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        match self {
            Self::Png => ext == "png",
            Self::Jpeg => ext == "jpg" || ext == "jpeg",
        }
    }
}

/// What "full screen" means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// The monitor under the mouse cursor.
    CursorMonitor,
    /// Every monitor (the whole virtual desktop).
    AllMonitors,
}

/// Folders the module can save to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnownFolder {
    Desktop,
    Pictures,
    /// `Pictures\Screenshots` (the folder Windows itself uses).
    Screenshots,
}

/// Local wall-clock time, for file names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocalTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Region selection session.
pub struct RegionOptions {
    /// Show a magnifier next to the cursor.
    pub magnifier: bool,
    /// Lay text out right-to-left (Arabic UI).
    pub rtl: bool,
    /// Short instruction shown at the top of the screen.
    pub hint: String,
    /// Called once on the caller's thread after the overlay is gone, with
    /// the selected part of the frozen screen, or `None` when cancelled.
    pub on_finish: Box<dyn FnOnce(Option<Image>)>,
}

impl std::fmt::Debug for RegionOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RegionOptions")
            .field("magnifier", &self.magnifier)
            .field("rtl", &self.rtl)
            .finish_non_exhaustive()
    }
}

/// What to do when the screenshot is pasted into an Explorer folder or on the
/// desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderPaste {
    /// Ask with a small dialog (PNG / JPEG, "remember my choice").
    Ask,
    Always(ImageFormat),
}

/// Texts of the "PNG or JPEG?" dialog, already localized.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AskText {
    pub title: String,
    pub body: String,
    pub png: String,
    pub jpeg: String,
    pub remember: String,
}

/// Encodes an image; `None` on failure.
pub type Encoder = Box<dyn Fn(&Image, ImageFormat) -> Option<Vec<u8>>>;

/// An image put on the clipboard with delayed rendering: nothing is encoded
/// until a program actually pastes.
pub struct ClipboardImage {
    /// Shared with the toast thumbnail, so a large capture is never copied.
    pub image: Rc<Image>,
    pub encode: Encoder,
    /// File name without extension for pasted files.
    pub file_stem: String,
    /// Format for files pasted outside Explorer (chat apps, browsers...).
    pub default_format: ImageFormat,
    /// Also offer the image as a file (`CF_HDROP`), so pasting into a folder
    /// or on the desktop creates an image file.
    pub offer_file: bool,
    pub folder_paste: FolderPaste,
    /// The file already saved for this capture, reused when its format fits.
    pub saved: Option<PathBuf>,
    pub ask: AskText,
    pub rtl: bool,
    /// "Remember my choice" was ticked in the dialog.
    pub on_remember: Box<dyn Fn(ImageFormat)>,
}

impl std::fmt::Debug for ClipboardImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClipboardImage")
            .field("image", &self.image)
            .field("file_stem", &self.file_stem)
            .field("offer_file", &self.offer_file)
            .field("folder_paste", &self.folder_paste)
            .finish_non_exhaustive()
    }
}

/// A small notification shown in the corner of the screen for a few seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    pub title: String,
    pub body: String,
    /// The body is a file name: always laid out left to right.
    pub body_ltr: bool,
    /// Button label and the file to show in its folder.
    pub open_folder: Option<(String, PathBuf)>,
    pub rtl: bool,
    /// Small preview drawn at the start side.
    pub thumbnail: Option<Rc<Image>>,
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

/// Capture the monitor under the cursor or the whole virtual desktop.
pub fn capture_screen(scope: Scope) -> Result<Image> {
    imp::capture_screen(scope)
}

/// Capture the foreground window (its visible frame, without the invisible
/// resize borders), as it appears on screen.
pub fn capture_active_window() -> Result<Image> {
    imp::capture_active_window()
}

/// Freeze the screen and let the user drag a rectangle. Returns at once; the
/// session runs in the caller's message loop. Does nothing if one is open.
pub fn start_region(options: RegionOptions) -> Result<()> {
    imp::start_region(options)
}

pub fn region_active() -> bool {
    imp::region_active()
}

/// Close an open region session as if Esc was pressed.
pub fn cancel_region() {
    imp::cancel_region();
}

/// Put `image` on the clipboard (`PNG`, `CF_DIB`, and optionally a file).
pub fn set_clipboard(image: ClipboardImage) -> Result<()> {
    imp::set_clipboard(image)
}

/// Stop owning the clipboard: the image stays pasteable as a picture, the
/// owner window is destroyed.
pub fn release_clipboard() {
    imp::release_clipboard();
}

pub fn show_toast(toast: Toast) -> Result<()> {
    imp::show_toast(toast)
}

pub fn close_toast() {
    imp::close_toast();
}

/// A short camera-shutter click.
pub fn play_shutter() {
    imp::play_shutter();
}

pub fn known_folder(folder: KnownFolder) -> Option<PathBuf> {
    imp::known_folder(folder)
}

pub fn local_time() -> Option<LocalTime> {
    imp::local_time()
}

/// Open the folder containing `path` with the file selected.
pub fn reveal(path: &Path) -> Result<()> {
    imp::reveal(path)
}

/// Folder for files created when the screenshot is pasted somewhere.
pub fn paste_dir() -> PathBuf {
    std::env::temp_dir().join("Samtix").join("Screenshots")
}

#[cfg(windows)]
use crate::windows::screenshot as imp;

#[cfg(not(windows))]
mod imp {
    //! Not implemented on this OS yet.
    use std::path::{Path, PathBuf};

    use super::{ClipboardImage, Image, KnownFolder, LocalTime, RegionOptions, Scope, Toast};
    use crate::{PlatformError, Result};

    pub fn capture_screen(_scope: Scope) -> Result<Image> {
        Err(PlatformError::Unsupported)
    }
    pub fn capture_active_window() -> Result<Image> {
        Err(PlatformError::Unsupported)
    }
    pub fn start_region(_options: RegionOptions) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn region_active() -> bool {
        false
    }
    pub fn cancel_region() {}
    pub fn set_clipboard(_image: ClipboardImage) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn release_clipboard() {}
    pub fn show_toast(_toast: Toast) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn close_toast() {}
    pub fn play_shutter() {}
    pub fn known_folder(_folder: KnownFolder) -> Option<PathBuf> {
        None
    }
    pub fn local_time() -> Option<LocalTime> {
        None
    }
    pub fn reveal(_path: &Path) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
}

// ---------------------------------------------------------------------------
// Pure helpers (shared by every OS implementation and unit-tested).
// ---------------------------------------------------------------------------

/// The rectangle spanned by two corner points (both inclusive pixels).
pub fn span(a: Point, b: Point) -> Rect {
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    Rect {
        x: x0,
        y: y0,
        width: x1 - x0 + 1,
        height: y1 - y0 + 1,
    }
}

/// Overlap of two rectangles, `None` when empty.
pub fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    (x1 > x0 && y1 > y0).then_some(Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// Smallest rectangle containing both.
pub fn union(a: Rect, b: Rect) -> Rect {
    if a.width <= 0 || a.height <= 0 {
        return b;
    }
    if b.width <= 0 || b.height <= 0 {
        return a;
    }
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = (a.x + a.width).max(b.x + b.width);
    let y1 = (a.y + a.height).max(b.y + b.height);
    Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

pub fn inflate(r: Rect, by: i32) -> Rect {
    Rect {
        x: r.x - by,
        y: r.y - by,
        width: r.width + 2 * by,
        height: r.height + 2 * by,
    }
}

/// Keep `r` inside `bounds` (moving it, not resizing it).
pub fn clamp_into(r: Rect, bounds: Rect) -> Rect {
    let x = r.x.min(bounds.x + bounds.width - r.width).max(bounds.x);
    let y = r.y.min(bounds.y + bounds.height - r.height).max(bounds.y);
    Rect { x, y, ..r }
}

/// Where the "W × H" badge goes: under the selection at its start corner
/// (left in LTR, right in RTL), above it when there is no room below, and
/// inside it when it fills the screen.
pub fn size_badge(sel: Rect, badge: (i32, i32), bounds: Rect, gap: i32, rtl: bool) -> Rect {
    let (w, h) = badge;
    let x = if rtl { sel.x + sel.width - w } else { sel.x };
    let below = sel.y + sel.height + gap;
    let above = sel.y - gap - h;
    let y = if below + h <= bounds.y + bounds.height {
        below
    } else if above >= bounds.y {
        above
    } else {
        sel.y + sel.height - gap - h
    };
    clamp_into(
        Rect {
            x,
            y,
            width: w,
            height: h,
        },
        bounds,
    )
}

/// Where the magnifier goes: below-right of the cursor (below-left in RTL),
/// flipped to the other side near an edge.
pub fn magnifier_place(cursor: Point, size: i32, bounds: Rect, gap: i32, rtl: bool) -> Rect {
    let right = cursor.x + gap;
    let left = cursor.x - gap - size;
    let fits_right = right + size <= bounds.x + bounds.width;
    let fits_left = left >= bounds.x;
    let x = match (rtl, fits_right, fits_left) {
        (false, true, _) | (true, true, false) => right,
        _ => left,
    };
    let below = cursor.y + gap;
    let y = if below + size <= bounds.y + bounds.height {
        below
    } else {
        cursor.y - gap - size
    };
    clamp_into(
        Rect {
            x,
            y,
            width: size,
            height: size,
        },
        bounds,
    )
}

/// Darken a BGRA buffer in place for the frozen backdrop (alpha untouched).
pub fn dim(bgra: &mut [u8], keep: u8) {
    let k = u16::from(keep);
    for px in bgra.as_chunks_mut::<4>().0 {
        for c in &mut px[..3] {
            *c = ((u16::from(*c) * k + 127) / 255) as u8;
        }
    }
}

/// `CF_DIB` payload: a `BITMAPINFOHEADER` followed by bottom-up 24-bit rows
/// padded to 4 bytes, the format every Windows program understands.
pub fn dib(image: &Image) -> Vec<u8> {
    const HEADER: usize = 40;
    let (w, h) = (image.width as usize, image.height as usize);
    let row = (w * 3).div_ceil(4) * 4;
    let mut out = Vec::with_capacity(HEADER + row * h);
    let le32 = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    le32(&mut out, HEADER as u32); // biSize
    le32(&mut out, image.width); // biWidth
    le32(&mut out, image.height); // biHeight (> 0: bottom-up)
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&24u16.to_le_bytes()); // biBitCount
    le32(&mut out, 0); // biCompression = BI_RGB
    le32(&mut out, (row * h) as u32); // biSizeImage
    le32(&mut out, 3780); // biXPelsPerMeter (96 DPI)
    le32(&mut out, 3780); // biYPelsPerMeter
    le32(&mut out, 0); // biClrUsed
    le32(&mut out, 0); // biClrImportant
    for y in (0..h).rev() {
        let src = &image.bgra[y * w * 4..(y + 1) * w * 4];
        for px in src.as_chunks::<4>().0 {
            out.extend_from_slice(&px[..3]);
        }
        out.resize(out.len() + (row - w * 3), 0);
    }
    out
}

/// `CF_HDROP` payload: a `DROPFILES` header followed by the wide,
/// NUL-separated, double-NUL-terminated paths.
pub fn drop_files(paths: &[PathBuf]) -> Vec<u8> {
    const HEADER: u32 = 20;
    let mut out = Vec::new();
    out.extend_from_slice(&HEADER.to_le_bytes()); // pFiles
    out.extend_from_slice(&0i32.to_le_bytes()); // pt.x
    out.extend_from_slice(&0i32.to_le_bytes()); // pt.y
    out.extend_from_slice(&0u32.to_le_bytes()); // fNC
    out.extend_from_slice(&1u32.to_le_bytes()); // fWide
    for p in paths {
        for u in p.to_string_lossy().encode_utf16() {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out.extend_from_slice(&[0, 0]);
    }
    out.extend_from_slice(&[0, 0]);
    out
}

/// Window classes of Explorer folder windows and the desktop.
pub const FOLDER_WINDOW_CLASSES: &[&str] =
    &["CabinetWClass", "ExploreWClass", "Progman", "WorkerW"];

/// A paste comes from an Explorer folder or the desktop when the program
/// reading the clipboard is Explorer and an Explorer window has the focus.
pub fn is_folder_paste(requester_exe: Option<&str>, foreground_class: Option<&str>) -> bool {
    let explorer = requester_exe
        .and_then(|p| p.rsplit(['\\', '/']).next())
        .is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"));
    let folder = foreground_class.is_some_and(|c| FOLDER_WINDOW_CLASSES.contains(&c));
    explorer && folder
}

/// A synthesized shutter click as a WAV file (8-bit mono, 22.05 kHz): two
/// short decaying noise bursts. Generated in code, so no sound file ships.
pub fn shutter_wav() -> Vec<u8> {
    const RATE: u32 = 22_050;
    let burst = |len: usize, seed: u32, out: &mut Vec<u8>| {
        let mut s = seed;
        for i in 0..len {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            let noise = (s % 255) as f32 / 127.0 - 1.0;
            let env = (1.0 - i as f32 / len as f32).powi(3);
            out.push((128.0 + noise * env * 90.0).round() as u8);
        }
    };
    let mut pcm = Vec::new();
    burst(RATE as usize * 18 / 1000, 0x1234_5678, &mut pcm);
    pcm.resize(pcm.len() + RATE as usize * 45 / 1000, 128);
    burst(RATE as usize * 30 / 1000, 0x9E37_79B9, &mut pcm);
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes()); // byte rate
    out.extend_from_slice(&1u16.to_le_bytes()); // block align
    out.extend_from_slice(&8u16.to_le_bytes()); // bits
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(&pcm);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn img(w: u32, h: u32) -> Image {
        let mut bgra = Vec::new();
        for y in 0..h {
            for x in 0..w {
                bgra.extend_from_slice(&[x as u8, y as u8, 7, 255]);
            }
        }
        Image {
            width: w,
            height: h,
            bgra,
        }
    }

    #[test]
    fn span_is_inclusive_and_order_free() {
        let r = span(Point { x: 10, y: 5 }, Point { x: 2, y: 8 });
        assert_eq!(
            r,
            Rect {
                x: 2,
                y: 5,
                width: 9,
                height: 4
            }
        );
        assert_eq!(span(Point::default(), Point::default()).width, 1);
    }

    #[test]
    fn crop_clips_to_the_image() {
        let i = img(4, 3);
        let c = i
            .crop(Rect {
                x: 2,
                y: 1,
                width: 10,
                height: 10,
            })
            .expect("crop");
        assert_eq!((c.width, c.height), (2, 2));
        // BGRA: blue = x, green = y, red = 7.
        assert_eq!(c.pixel(0, 0), Some(0x07_01_02));
        assert_eq!(c.pixel(1, 1), Some(0x07_02_03));
        assert!(
            i.crop(Rect {
                x: 5,
                y: 0,
                width: 2,
                height: 2
            })
            .is_none()
        );
        assert!(
            i.crop(Rect {
                x: -3,
                y: 0,
                width: 2,
                height: 2
            })
            .is_none()
        );
    }

    #[test]
    fn rect_helpers() {
        let a = Rect {
            x: 0,
            y: 0,
            width: 10,
            height: 10,
        };
        let b = Rect {
            x: 5,
            y: -5,
            width: 10,
            height: 10,
        };
        assert_eq!(
            intersect(a, b),
            Some(Rect {
                x: 5,
                y: 0,
                width: 5,
                height: 5
            })
        );
        assert_eq!(
            union(a, b),
            Rect {
                x: 0,
                y: -5,
                width: 15,
                height: 15
            }
        );
        assert_eq!(union(Rect::default(), b), b);
        assert_eq!(inflate(a, 2).width, 14);
    }

    #[test]
    fn badge_below_then_above_then_inside() {
        let screen = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let sel = Rect {
            x: 100,
            y: 100,
            width: 300,
            height: 200,
        };
        let b = size_badge(sel, (80, 24), screen, 6, false);
        assert_eq!((b.x, b.y), (100, 306));
        let b = size_badge(sel, (80, 24), screen, 6, true);
        assert_eq!(b.x + b.width, 400, "RTL: aligned to the selection's end");
        let low = Rect { y: 1000, ..sel };
        assert_eq!(size_badge(low, (80, 24), screen, 6, false).y, 1000 - 30);
        let all = screen;
        let b = size_badge(all, (80, 24), screen, 6, false);
        assert!(b.y + b.height <= 1080 && b.y >= 0);
    }

    #[test]
    fn magnifier_flips_near_edges() {
        let screen = Rect {
            x: -1280,
            y: 0,
            width: 3200,
            height: 1080,
        };
        let m = magnifier_place(Point { x: 0, y: 0 }, 120, screen, 20, false);
        assert_eq!((m.x, m.y), (20, 20));
        let m = magnifier_place(Point { x: 1910, y: 1070 }, 120, screen, 20, false);
        assert_eq!((m.x, m.y), (1910 - 140, 1070 - 140));
        let m = magnifier_place(Point { x: 0, y: 0 }, 120, screen, 20, true);
        assert_eq!(m.x, -140);
    }

    #[test]
    fn dimming_keeps_alpha() {
        let mut px = [255, 128, 0, 255];
        dim(&mut px, 128);
        assert_eq!(px, [128, 64, 0, 255]);
    }

    #[test]
    fn dib_layout() {
        let i = img(3, 2);
        let d = dib(&i);
        let row = 12; // 3 px * 3 bytes = 9, padded to 12
        assert_eq!(d.len(), 40 + row * 2);
        assert_eq!(&d[0..4], &40u32.to_le_bytes());
        assert_eq!(&d[4..8], &3u32.to_le_bytes());
        assert_eq!(&d[8..12], &2u32.to_le_bytes());
        assert_eq!(&d[14..16], &24u16.to_le_bytes());
        // Bottom-up: the first stored row is image row 1 (green = 1).
        assert_eq!(&d[40..43], &[0, 1, 7]);
        assert_eq!(&d[40 + row..40 + row + 3], &[0, 0, 7]);
        assert_eq!(&d[49..52], &[0, 0, 0], "row padding");
    }

    #[test]
    fn drop_files_layout() {
        let d = drop_files(&[PathBuf::from(r"C:\a.png")]);
        assert_eq!(&d[0..4], &20u32.to_le_bytes());
        assert_eq!(&d[16..20], &1u32.to_le_bytes(), "wide paths");
        let wide: Vec<u16> = d[20..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let expected: Vec<u16> = r"C:\a.png".encode_utf16().chain([0, 0]).collect();
        assert_eq!(wide, expected);
    }

    #[test]
    fn folder_paste_rule() {
        let exe = Some(r"C:\Windows\explorer.exe");
        assert!(is_folder_paste(exe, Some("CabinetWClass")));
        assert!(is_folder_paste(Some("EXPLORER.EXE"), Some("WorkerW")));
        assert!(is_folder_paste(exe, Some("Progman")));
        assert!(!is_folder_paste(exe, Some("Shell_TrayWnd")));
        assert!(!is_folder_paste(
            Some(r"C:\x\notepad.exe"),
            Some("CabinetWClass")
        ));
        assert!(!is_folder_paste(None, Some("CabinetWClass")));
        assert!(!is_folder_paste(exe, None));
    }

    #[test]
    fn formats() {
        assert_eq!(ImageFormat::Jpeg.extension(), "jpg");
        assert!(ImageFormat::Jpeg.matches(Path::new("a.JPEG")));
        assert!(ImageFormat::Png.matches(Path::new("a.png")));
        assert!(!ImageFormat::Png.matches(Path::new("a.jpg")));
    }

    #[test]
    fn shutter_is_a_valid_wav() {
        let w = shutter_wav();
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        let data_len = u32::from_le_bytes([w[40], w[41], w[42], w[43]]) as usize;
        assert_eq!(w.len(), 44 + data_len);
        assert!(data_len > 1000 && data_len < 5000, "short: {data_len}");
    }
}
