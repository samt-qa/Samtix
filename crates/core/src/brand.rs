//! Brand identity in one place. Rename the product by editing this file only.

/// Display name (English).
pub const NAME_EN: &str = "Samtix";
/// Display name (Arabic).
pub const NAME_AR: &str = "سَمْتِكس";
/// Stable identifier used for IPC names, mutexes, registry values, etc.
/// Changing it breaks upgrades of existing installs, so keep it stable.
pub const APP_ID: &str = "Samtix";
/// Vendor folder and product folder for the settings directory
/// (`%APPDATA%\<VENDOR_DIR>\<PRODUCT_DIR>` on Windows).
pub const VENDOR_DIR: &str = "Samt";
pub const PRODUCT_DIR: &str = "Samtix";

pub const REPOSITORY_URL: &str = "https://github.com/samt-qa/Samtix";
pub const RELEASES_API_URL: &str = "https://api.github.com/repos/samt-qa/Samtix/releases/latest";

/// sRGB color as `0xRRGGBB`.
pub type Rgb = u32;

/// Theme palette (the same tokens as the settings UI CSS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub primary: Rgb,
    pub primary_hover: Rgb,
    pub surface: Rgb,
    pub surface_2: Rgb,
    pub border: Rgb,
    pub accent: Rgb,
    pub text: Rgb,
    pub text_muted: Rgb,
}

pub const LIGHT: Palette = Palette {
    primary: 0x8A1538,
    primary_hover: 0x6F102D,
    surface: 0xF4F4F5,
    surface_2: 0xFFFFFF,
    border: 0xD9D9DE,
    accent: 0xB8963E,
    text: 0x1A1A1A,
    text_muted: 0x5F5F66,
};

pub const DARK: Palette = Palette {
    primary: 0xB23A5B,
    primary_hover: 0xC9506F,
    surface: 0x1C1B1F,
    surface_2: 0x26242A,
    border: 0x3A373F,
    accent: 0xD4B465,
    text: 0xECECEE,
    text_muted: 0xA3A1A8,
};

/// Split `0xRRGGBB` into `(r, g, b)`.
pub const fn rgb_parts(c: Rgb) -> (u8, u8, u8) {
    ((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Render the app mark at `size`×`size` as straight-alpha RGBA bytes:
/// a burgundy rounded square with a light heading chevron (the "samt", a path
/// or bearing) under a gold guiding star. This is the small-size variant of
/// the app icon (`apps/settings/src-tauri/icons/icon-small.svg`), in the same
/// 1024-unit geometry, drawn in code so the tray icon is sharp at every DPI
/// without asset files.
pub fn render_icon_rgba(size: u32) -> Vec<u8> {
    const SS: u32 = 4; // supersampling per axis
    let unit = 1024.0 / size as f32; // icon units per pixel
    let (pr, pg, pb) = rgb_parts(LIGHT.primary);
    let (wr, wg, wb) = rgb_parts(LIGHT.surface);
    let (ar, ag, ab) = rgb_parts(DARK.accent);

    // Rounded square: 32..992 with corner radius 216.
    let in_tile = |x: f32, y: f32| {
        let (lo, hi, r) = (32.0 + 216.0, 992.0 - 216.0, 216.0);
        let dx = (lo - x).max(x - hi).max(0.0);
        let dy = (lo - y).max(y - hi).max(0.0);
        dx * dx + dy * dy <= r * r
    };
    // Distance from (x, y) to segment a-b.
    let seg = |x: f32, y: f32, (ax, ay): (f32, f32), (bx, by): (f32, f32)| {
        let (vx, vy) = (bx - ax, by - ay);
        let t = (((x - ax) * vx + (y - ay) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
        ((x - ax - t * vx).powi(2) + (y - ay - t * vy).powi(2)).sqrt()
    };
    // Heading chevron: (224,736) -> (512,448) -> (800,736), stroke 160 wide,
    // round caps and join.
    let in_chevron = |x: f32, y: f32| {
        let apex = (512.0, 448.0);
        seg(x, y, (224.0, 736.0), apex).min(seg(x, y, apex, (800.0, 736.0))) <= 80.0
    };
    // Guiding star: diamond centred at (512,240), half-diagonal 112.
    let in_star = |x: f32, y: f32| (x - 512.0).abs() + (y - 240.0).abs() <= 112.0;

    let mut out = vec![0u8; (size * size * 4) as usize];
    for py in 0..size {
        for px in 0..size {
            let (mut cover, mut white, mut gold) = (0u32, 0u32, 0u32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) * unit;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) * unit;
                    if in_tile(x, y) {
                        cover += 1;
                        if in_star(x, y) {
                            gold += 1;
                        } else if in_chevron(x, y) {
                            white += 1;
                        }
                    }
                }
            }
            if cover == 0 {
                continue;
            }
            let base = cover - white - gold;
            let mix = |p: u8, w: u8, a: u8| {
                ((u32::from(p) * base + u32::from(w) * white + u32::from(a) * gold) / cover) as u8
            };
            let i = ((py * size + px) * 4) as usize;
            out[i] = mix(pr, wr, ar);
            out[i + 1] = mix(pg, wg, ag);
            out[i + 2] = mix(pb, wb, ab);
            out[i + 3] = (cover * 255 / (SS * SS)) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_has_expected_shape() {
        let px = render_icon_rgba(32);
        assert_eq!(px.len(), 32 * 32 * 4);
        // Corner is transparent, an edge-centre pixel is opaque primary.
        assert_eq!(px[3], 0);
        let i = (16 * 32 + 1) * 4;
        assert_eq!(px[i + 3], 255);
        assert_eq!(&px[i..i + 3], &[0x8A, 0x15, 0x38]);
    }

    fn rel_lum(c: Rgb) -> f64 {
        let (r, g, b) = rgb_parts(c);
        let ch = |v: u8| {
            let s = f64::from(v) / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b)
    }

    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let (la, lb) = (rel_lum(a), rel_lum(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// WCAG AA (4.5:1) for body text on both surfaces, in both themes.
    #[test]
    fn text_contrast_meets_wcag_aa() {
        for p in [LIGHT, DARK] {
            for bg in [p.surface, p.surface_2] {
                assert!(contrast(p.text, bg) >= 4.5, "text on {bg:06X}");
                assert!(contrast(p.text_muted, bg) >= 4.5, "muted on {bg:06X}");
            }
        }
        // White text on the primary button color.
        assert!(contrast(0xFFFFFF, LIGHT.primary) >= 4.5);
        assert!(contrast(0xFFFFFF, DARK.primary) >= 4.5);
    }
}
