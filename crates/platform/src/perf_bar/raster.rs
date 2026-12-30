//! Anti-aliased shapes and the bar's line icons, drawn into a 32-bpp
//! buffer (`0xAARRGGBB`, as a top-down DIB section) with signed distance
//! fields, plus a coverage mask that becomes the alpha channel at the end.
//! Pure Rust, so it is the same at every DPI and testable anywhere.

use crate::Rect;

/// Rectangle in (fractional) pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl From<Rect> for RectF {
    fn from(r: Rect) -> Self {
        Self {
            x: r.x as f32,
            y: r.y as f32,
            w: r.width as f32,
            h: r.height as f32,
        }
    }
}

/// Signed distance from (x, y) to a rounded rectangle (negative inside).
pub fn sd_rrect(x: f32, y: f32, r: RectF, radius: f32) -> f32 {
    let hw = r.w / 2.0;
    let hh = r.h / 2.0;
    let rad = radius.min(hw).min(hh).max(0.0);
    let qx = (x - (r.x + hw)).abs() - (hw - rad);
    let qy = (y - (r.y + hh)).abs() - (hh - rad);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
}

/// Distance from (x, y) to the segment a–b.
fn d_segment(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let (wx, wy) = (x - a.0, y - a.1);
    let len2 = vx * vx + vy * vy;
    let t = if len2 > 0.0 {
        ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (wx - vx * t).hypot(wy - vy * t)
}

/// Pixel coverage for a signed distance (one-pixel ramp).
fn cov(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// `rgb` over the colour of `dst` at `a`; the result is opaque (the real
/// alpha comes from the mask in [`Canvas::finish`]).
fn blend(dst: u32, rgb: u32, a: f32) -> u32 {
    if a <= 0.0 {
        return dst;
    }
    let a = a.min(1.0);
    let ch = |s: u32| {
        let d = ((dst >> s) & 0xFF) as f32;
        let c = ((rgb >> s) & 0xFF) as f32;
        ((c * a + d * (1.0 - a)).round() as u32).min(255) << s
    };
    0xFF00_0000 | ch(16) | ch(8) | ch(0)
}

/// One stroke of an icon, in a 24-unit box (the old SVG view box).
#[derive(Debug, Clone, Copy)]
enum Prim {
    Line(f32, f32, f32, f32),
    /// x, y, width, height, corner radius.
    RRect(f32, f32, f32, f32, f32),
    /// Centre and radius.
    Circle(f32, f32, f32),
    /// Centre, radius, start and end angle in degrees (clockwise on
    /// screen, start < end).
    Arc(f32, f32, f32, f32, f32),
}

impl Prim {
    /// Distance from (x, y) to the stroke's centre line, in units.
    fn distance(self, x: f32, y: f32) -> f32 {
        match self {
            Prim::Line(x0, y0, x1, y1) => d_segment(x, y, (x0, y0), (x1, y1)),
            Prim::RRect(rx, ry, w, h, r) => sd_rrect(x, y, RectF { x: rx, y: ry, w, h }, r).abs(),
            Prim::Circle(cx, cy, r) => ((x - cx).hypot(y - cy) - r).abs(),
            Prim::Arc(cx, cy, r, from, to) => {
                let (dx, dy) = (x - cx, y - cy);
                let tau = std::f32::consts::TAU;
                let (a0, a1) = (from.to_radians(), to.to_radians());
                let along = (dy.atan2(dx) - a0).rem_euclid(tau);
                if along <= a1 - a0 {
                    (dx.hypot(dy) - r).abs()
                } else {
                    let end = |a: f32| (cx + r * a.cos(), cy + r * a.sin());
                    let (p, q) = (end(a0), end(a1));
                    (x - p.0).hypot(y - p.1).min((x - q.0).hypot(y - q.1))
                }
            }
        }
    }
}

/// The bar's icons (same drawings as the old web bar) and the close cross.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Cpu,
    Memory,
    Network,
    Gpu,
    GpuTemp,
    Disk,
    DiskTemp,
    Close,
}

use Prim::{Arc, Circle, Line, RRect};

const CPU: &[Prim] = &[
    RRect(4.0, 4.0, 16.0, 16.0, 2.0),
    Line(7.5, 13.0, 9.5, 13.0),
    Line(9.5, 13.0, 11.0, 9.5),
    Line(11.0, 9.5, 13.0, 15.5),
    Line(13.0, 15.5, 14.5, 13.0),
    Line(14.5, 13.0, 16.5, 13.0),
];

const MEMORY: &[Prim] = &[
    RRect(2.5, 7.0, 19.0, 9.0, 1.0),
    Line(6.0, 10.0, 6.0, 13.0),
    Line(10.0, 10.0, 10.0, 13.0),
    Line(14.0, 10.0, 14.0, 13.0),
    Line(18.0, 10.0, 18.0, 13.0),
    Line(5.0, 16.0, 5.0, 18.5),
    Line(9.0, 16.0, 9.0, 18.5),
    Line(15.0, 16.0, 15.0, 18.5),
    Line(19.0, 16.0, 19.0, 18.5),
];

// Arcs through (8.5, 7.5)–(8.5, 14.5) with radius 5 and through
// (5.5, 4.5)–(5.5, 17.5) with radius 9, and their mirror images.
const NETWORK: &[Prim] = &[
    Line(12.0, 13.0, 12.0, 21.0),
    Line(9.5, 21.0, 14.5, 21.0),
    Circle(12.0, 11.0, 1.6),
    Arc(12.0707, 11.0, 5.0, 135.57, 224.43),
    Arc(11.9293, 11.0, 5.0, -44.43, 44.43),
    Arc(11.7249, 11.0, 9.0, 133.76, 226.24),
    Arc(12.2751, 11.0, 9.0, -46.24, 46.24),
];

const GPU: &[Prim] = &[
    RRect(5.0, 5.0, 14.0, 14.0, 1.5),
    Line(9.0, 2.5, 9.0, 5.0),
    Line(15.0, 2.5, 15.0, 5.0),
    Line(9.0, 19.0, 9.0, 21.5),
    Line(15.0, 19.0, 15.0, 21.5),
    Line(2.5, 9.0, 5.0, 9.0),
    Line(2.5, 15.0, 5.0, 15.0),
    Line(19.0, 9.0, 21.5, 9.0),
    Line(19.0, 15.0, 21.5, 15.0),
    RRect(9.0, 9.0, 6.0, 6.0, 0.0),
];

const DISK: &[Prim] = &[
    RRect(3.5, 5.0, 17.0, 14.0, 2.0),
    Circle(12.0, 12.0, 3.5),
    Line(12.0, 12.0, 12.01, 12.0),
    Line(17.0, 8.0, 17.01, 8.0),
];

// A thermometer beside a small chip (graphics card) or drive (disk), so the
// two can be told apart with captions off.
const GPU_TEMP: &[Prim] = &[
    Arc(7.0, 5.5, 2.3, 180.0, 360.0),
    Line(4.7, 5.5, 4.7, 13.9),
    Line(9.3, 5.5, 9.3, 13.9),
    Arc(7.0, 17.0, 3.9, -53.0, 233.0),
    Line(7.0, 9.5, 7.0, 17.0),
    RRect(14.5, 8.5, 6.0, 7.0, 0.8),
    Line(16.2, 6.0, 16.2, 8.5),
    Line(18.8, 6.0, 18.8, 8.5),
    Line(16.2, 15.5, 16.2, 18.0),
    Line(18.8, 15.5, 18.8, 18.0),
];

const DISK_TEMP: &[Prim] = &[
    Arc(7.0, 5.5, 2.3, 180.0, 360.0),
    Line(4.7, 5.5, 4.7, 13.9),
    Line(9.3, 5.5, 9.3, 13.9),
    Arc(7.0, 17.0, 3.9, -53.0, 233.0),
    Line(7.0, 9.5, 7.0, 17.0),
    RRect(14.0, 5.0, 7.0, 14.0, 1.2),
    Circle(17.5, 9.8, 1.6),
    Line(17.5, 15.5, 17.51, 15.5),
];

const CLOSE: &[Prim] = &[Line(6.0, 6.0, 18.0, 18.0), Line(18.0, 6.0, 6.0, 18.0)];

impl Icon {
    fn prims(self) -> &'static [Prim] {
        match self {
            Icon::Cpu => CPU,
            Icon::Memory => MEMORY,
            Icon::Network => NETWORK,
            Icon::Gpu => GPU,
            Icon::GpuTemp => GPU_TEMP,
            Icon::Disk => DISK,
            Icon::DiskTemp => DISK_TEMP,
            Icon::Close => CLOSE,
        }
    }

    /// Stroke width in units.
    fn stroke(self) -> f32 {
        if self == Icon::Close { 2.0 } else { 1.6 }
    }
}

/// A pixel buffer plus its coverage mask.
pub struct Canvas<'a> {
    px: &'a mut [u32],
    mask: &'a mut [f32],
    width: i32,
    height: i32,
}

impl<'a> Canvas<'a> {
    /// `px` and `mask` hold `width * height` entries (row-major, top-down).
    pub fn new(px: &'a mut [u32], mask: &'a mut [f32], width: i32, height: i32) -> Option<Self> {
        let n = (width.max(0) * height.max(0)) as usize;
        (px.len() >= n && mask.len() >= n).then_some(Self {
            px,
            mask,
            width,
            height,
        })
    }

    /// Paint everything `rgb` and clear the mask (fully transparent).
    pub fn clear(&mut self, rgb: u32) {
        let n = (self.width * self.height) as usize;
        self.px[..n].fill(0xFF00_0000 | (rgb & 0xFF_FFFF));
        self.mask[..n].fill(0.0);
    }

    /// Run `f(x, y, centre_x, centre_y)` over the pixels touching `area`
    /// (grown by `pad`), clipped to the canvas.
    fn each(&mut self, area: RectF, pad: f32, mut f: impl FnMut(&mut u32, &mut f32, f32, f32)) {
        let x0 = ((area.x - pad).floor() as i32).max(0);
        let y0 = ((area.y - pad).floor() as i32).max(0);
        let x1 = ((area.x + area.w + pad).ceil() as i32).min(self.width);
        let y1 = ((area.y + area.h + pad).ceil() as i32).min(self.height);
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * self.width + x) as usize;
                f(
                    &mut self.px[i],
                    &mut self.mask[i],
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                );
            }
        }
    }

    /// Fill a rounded rectangle with `rgb`; with `opacity`, the shape also
    /// becomes visible at that opacity (it is added to the mask).
    pub fn fill_rrect(&mut self, r: RectF, radius: f32, rgb: u32, opacity: Option<f32>) {
        self.each(r, 1.0, |p, m, x, y| {
            let c = cov(sd_rrect(x, y, r, radius));
            *p = blend(*p, rgb, c);
            if let Some(o) = opacity {
                *m = m.max(c * o);
            }
        });
    }

    /// A border of `width` just inside the rounded rectangle `r`.
    pub fn border_rrect(&mut self, r: RectF, radius: f32, width: f32, rgb: u32) {
        self.each(r, 1.0, |p, _, x, y| {
            let d = sd_rrect(x, y, r, radius);
            let c = (cov(d) - cov(d + width)).max(0.0);
            *p = blend(*p, rgb, c);
        });
    }

    /// Fill a whole-pixel rectangle.
    pub fn fill_rect(&mut self, r: Rect, rgb: u32) {
        self.each(r.into(), 0.0, |p, _, x, y| {
            let inside = x >= r.x as f32
                && x < (r.x + r.width) as f32
                && y >= r.y as f32
                && y < (r.y + r.height) as f32;
            if inside {
                *p = blend(*p, rgb, 1.0);
            }
        });
    }

    /// Draw `icon` scaled into the square `r`.
    pub fn icon(&mut self, icon: Icon, r: Rect, rgb: u32) {
        if r.width <= 0 {
            return;
        }
        let unit = r.width as f32 / 24.0;
        let half = icon.stroke() / 2.0;
        let prims = icon.prims();
        let (ox, oy) = (r.x as f32, r.y as f32);
        self.each(r.into(), 1.0, |p, _, x, y| {
            let (u, v) = ((x - ox) / unit, (y - oy) / unit);
            let d = prims
                .iter()
                .map(|s| s.distance(u, v))
                .fold(f32::INFINITY, f32::min);
            let c = cov((d - half) * unit);
            *p = blend(*p, rgb, c);
        });
    }

    /// Turn the colours and the mask into premultiplied BGRA, ready for
    /// `UpdateLayeredWindow`.
    pub fn finish(&mut self) {
        let n = (self.width * self.height) as usize;
        for (p, &m) in self.px[..n].iter_mut().zip(self.mask[..n].iter()) {
            let a = m.clamp(0.0, 1.0);
            let ch = |s: u32| ((((*p >> s) & 0xFF) as f32 * a).round() as u32).min(255) << s;
            *p = ((a * 255.0).round() as u32) << 24 | ch(16) | ch(8) | ch(0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas_parts(w: i32, h: i32) -> (Vec<u32>, Vec<f32>) {
        (vec![0; (w * h) as usize], vec![0.0; (w * h) as usize])
    }

    #[test]
    fn rounded_rect_distance() {
        let r = RectF {
            x: 0.0,
            y: 0.0,
            w: 20.0,
            h: 10.0,
        };
        assert!(sd_rrect(10.0, 5.0, r, 4.0) < 0.0);
        assert!((sd_rrect(25.0, 5.0, r, 4.0) - 5.0).abs() < 1e-4);
        // The corner is cut by the radius.
        assert!(sd_rrect(0.2, 0.2, r, 4.0) > 0.0);
    }

    #[test]
    fn arc_distance() {
        let a = Arc(0.0, 0.0, 5.0, 135.0, 225.0);
        assert!(a.distance(-5.0, 0.0).abs() < 1e-4, "on the arc");
        // Opposite side: distance to the nearest end point, not the circle.
        assert!(a.distance(5.0, 0.0) > 5.0);
        let b = Arc(0.0, 0.0, 5.0, -45.0, 45.0);
        assert!(b.distance(5.0, 0.0).abs() < 1e-4, "across angle zero");
    }

    #[test]
    fn pill_mask_and_premultiplied_output() {
        let (w, h) = (40, 20);
        let (mut px, mut mask) = canvas_parts(w, h);
        let mut c = Canvas::new(&mut px, &mut mask, w, h).expect("canvas");
        c.clear(0x204060);
        c.fill_rrect(
            RectF {
                x: 2.0,
                y: 2.0,
                w: 36.0,
                h: 16.0,
            },
            8.0,
            0xFFFFFF,
            Some(0.5),
        );
        c.finish();
        // Outside: transparent; centre: white at half opacity.
        assert_eq!(px[0], 0);
        let centre = px[(10 * w + 20) as usize];
        assert_eq!(centre >> 24, 128);
        assert_eq!(centre & 0xFF, 128);
    }

    #[test]
    fn border_is_a_ring() {
        let (w, h) = (30, 30);
        let (mut px, mut mask) = canvas_parts(w, h);
        let mut c = Canvas::new(&mut px, &mut mask, w, h).expect("canvas");
        c.clear(0x000000);
        let r = RectF {
            x: 0.0,
            y: 0.0,
            w: 30.0,
            h: 30.0,
        };
        c.border_rrect(r, 0.0, 1.0, 0xFFFFFF);
        assert_eq!(px[(15 * w) as usize] & 0xFF, 255, "left edge");
        assert_eq!(px[(15 * w + 15) as usize] & 0xFF, 0, "centre untouched");
    }

    #[test]
    fn icons_stay_in_their_box() {
        for icon in [
            Icon::Cpu,
            Icon::Memory,
            Icon::Network,
            Icon::Gpu,
            Icon::GpuTemp,
            Icon::Disk,
            Icon::DiskTemp,
            Icon::Close,
        ] {
            let (w, h) = (40, 40);
            let (mut px, mut mask) = canvas_parts(w, h);
            let mut c = Canvas::new(&mut px, &mut mask, w, h).expect("canvas");
            c.clear(0x000000);
            let r = Rect {
                x: 9,
                y: 9,
                width: 22,
                height: 22,
            };
            c.icon(icon, r, 0xFFFFFF);
            let lit: Vec<(i32, i32)> = (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .filter(|&(x, y)| px[(y * w + x) as usize] & 0xFF > 0)
                .collect();
            assert!(lit.len() > 20, "{icon:?} draws something");
            assert!(
                lit.iter()
                    .all(|&(x, y)| (8..32).contains(&x) && (8..32).contains(&y)),
                "{icon:?} stays inside"
            );
        }
    }

    #[test]
    fn small_buffers_are_refused() {
        let (mut px, mut mask) = canvas_parts(2, 2);
        assert!(Canvas::new(&mut px, &mut mask, 3, 3).is_none());
    }
}
