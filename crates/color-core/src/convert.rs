//! Color space conversions.
//!
//! Ported from PowerToys `src/common/ManagedCommon/ColorFormatHelper.cs`
//! (same formulas and constants, so the numbers match PowerToys), plus the
//! inverse HSV/HSL conversions used by the editor (`HSVColor.cs`).
//!
//! Ranges: hue in degrees `[0, 360)`; saturation, lightness, value,
//! whiteness, blackness, CMYK, XYZ and Oklab lightness in `[0, 1]`; CIELAB
//! lightness in `[0, 100]`.

use crate::Rgb;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsl {
    pub h: f64,
    pub s: f64,
    pub l: f64,
}

/// Also used for HSB: HSB and HSV are the same color space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub h: f64,
    pub s: f64,
    pub v: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsi {
    pub h: f64,
    pub s: f64,
    pub i: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hwb {
    pub h: f64,
    pub w: f64,
    pub b: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cmyk {
    pub c: f64,
    pub m: f64,
    pub y: f64,
    pub k: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Xyz {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

/// CIELAB (D65) or Oklab, depending on the function that produced it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lab {
    pub l: f64,
    pub a: f64,
    pub b: f64,
}

/// Polar form of a Lab color (Oklch).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

/// NCol ("natural color"): hue as a letter plus percent, whiteness, blackness.
#[derive(Debug, Clone, PartialEq)]
pub struct NCol {
    pub hue: String,
    pub w: f64,
    pub b: f64,
}

fn unit(c: Rgb) -> (f64, f64, f64) {
    (
        f64::from(c.r) / 255.0,
        f64::from(c.g) / 255.0,
        f64::from(c.b) / 255.0,
    )
}

fn min_max(c: Rgb) -> (f64, f64) {
    let min = c.r.min(c.g).min(c.b);
    let max = c.r.max(c.g).max(c.b);
    (f64::from(min) / 255.0, f64::from(max) / 255.0)
}

/// Hue in degrees, `0` for grays (`System.Drawing.Color.GetHue`).
pub fn hue(c: Rgb) -> f64 {
    let (r, g, b) = unit(c);
    let (min, max) = min_max(c);
    if max == min {
        return 0.0;
    }
    let delta = max - min;
    let h = if r == max {
        (g - b) / delta
    } else if g == max {
        2.0 + (b - r) / delta
    } else {
        4.0 + (r - g) / delta
    } * 60.0;
    if h < 0.0 { h + 360.0 } else { h }
}

pub fn to_hsl(c: Rgb) -> Hsl {
    let (min, max) = min_max(c);
    let l = (max + min) / 2.0;
    let s = if l == 0.0 || min == max {
        0.0
    } else if l <= 0.5 {
        (max - min) / (max + min)
    } else {
        (max - min) / (2.0 - (max + min))
    };
    Hsl { h: hue(c), s, l }
}

pub fn to_hsv(c: Rgb) -> Hsv {
    let (min, max) = min_max(c);
    Hsv {
        h: hue(c),
        s: if max == 0.0 { 0.0 } else { (max - min) / max },
        v: max,
    }
}

pub fn to_hsi(c: Rgb) -> Hsi {
    if c == Rgb::BLACK {
        return Hsi {
            h: 0.0,
            s: 0.0,
            i: 0.0,
        };
    }
    let (r, g, b) = unit(c);
    let i = (r + g + b) / 3.0;
    let (min, _) = min_max(c);
    Hsi {
        h: hue(c),
        s: 1.0 - min / i,
        i,
    }
}

pub fn to_hwb(c: Rgb) -> Hwb {
    let (min, max) = min_max(c);
    Hwb {
        h: hue(c),
        w: min,
        b: 1.0 - max,
    }
}

pub fn to_cmyk(c: Rgb) -> Cmyk {
    let black = Cmyk {
        c: 0.0,
        m: 0.0,
        y: 0.0,
        k: 1.0,
    };
    let (r, g, b) = unit(c);
    let k = 1.0 - r.max(g).max(b);
    if 1.0 - k == 0.0 {
        return black;
    }
    Cmyk {
        c: (1.0 - r - k) / (1.0 - k),
        m: (1.0 - g - k) / (1.0 - k),
        y: (1.0 - b - k) / (1.0 - k),
        k,
    }
}

fn srgb_to_linear(v: f64) -> f64 {
    if v > 0.04045 {
        ((v + 0.055) / 1.055).powf(2.4)
    } else {
        v / 12.92
    }
}

/// sRGB transfer function undone (linear-light RGB in `[0, 1]`).
pub fn linear_rgb(c: Rgb) -> (f64, f64, f64) {
    let (r, g, b) = unit(c);
    (srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b))
}

/// CIE 1931 XYZ, D65, `Y = 1` for white.
pub fn to_xyz(c: Rgb) -> Xyz {
    let (r, g, b) = linear_rgb(c);
    Xyz {
        x: r * 0.412_390_799_265_959_5 + g * 0.357_584_339_383_878 + b * 0.180_480_788_401_834_3,
        y: r * 0.212_639_005_871_510_36 + g * 0.715_168_678_767_756 + b * 0.072_192_315_360_733_72,
        z: r * 0.019_330_818_715_591_85 + g * 0.119_194_779_794_626 + b * 0.950_532_152_249_660_6,
    }
}

/// CIELAB relative to the sRGB D65 white point.
pub fn to_lab(c: Rgb) -> Lab {
    let Xyz { x, y, z } = to_xyz(c);
    // D65 white (x = 0.3127, y = 0.3290) converted to XYZ with Y = 1.
    let (xn, yn, zn) = (0.950_455_927_051_671_7, 1.0, 1.089_057_750_759_878_4);
    let delta: f64 = 6.0 / 29.0;
    let m = delta.powi(-2) / 3.0;
    let t = delta.powi(3);
    let f = |v: f64| {
        if v > t {
            v.cbrt()
        } else {
            v * m + 16.0 / 116.0
        }
    };
    let (fx, fy, fz) = (f(x / xn), f(y / yn), f(z / zn));
    Lab {
        l: 116.0 * fy - 16.0,
        a: 500.0 * (fx - fy),
        b: 200.0 * (fy - fz),
    }
}

/// Oklab (Björn Ottosson), constants from culori as in PowerToys.
pub fn to_oklab(c: Rgb) -> Lab {
    let (r, g, b) = linear_rgb(c);
    let l = 0.412_221_470_799_999_93 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
    let m = 0.211_903_498_199_999_9 * r + 0.680_699_545_099_999_9 * g + 0.107_396_956_6 * b;
    let s = 0.088_302_461_899_999_98 * r + 0.281_718_837_6 * g + 0.629_978_700_500_000_2 * b;
    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
    Lab {
        l: 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s,
        a: 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s,
        b: 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s,
    }
}

/// Cartesian → polar. Hue is `0` when the chroma rounds to zero.
pub fn lab_to_lch(lab: Lab) -> Lch {
    let c = lab.a.hypot(lab.b);
    let h = if (c * 1000.0).round_ties_even() == 0.0 {
        0.0
    } else {
        (lab.b.atan2(lab.a).to_degrees() + 360.0) % 360.0
    };
    Lch { l: lab.l, c, h }
}

pub fn to_oklch(c: Rgb) -> Lch {
    lab_to_lch(to_oklab(c))
}

/// NCol: R, Y, G, C, B or M followed by the percentage towards the next hue.
pub fn to_ncol(c: Rgb) -> NCol {
    let h = hue(c);
    let (letter, base) = match h {
        h if h < 60.0 => ('R', 0.0),
        h if h < 120.0 => ('Y', 60.0),
        h if h < 180.0 => ('G', 120.0),
        h if h < 240.0 => ('C', 180.0),
        h if h < 300.0 => ('B', 240.0),
        _ => ('M', 300.0),
    };
    let percent = ((h - base) / 0.6).round_ties_even();
    let hwb = to_hwb(c);
    NCol {
        hue: format!("{letter}{percent}"),
        w: hwb.w,
        b: hwb.b,
    }
}

fn channel(v: f64) -> u8 {
    // Clamped first, so the cast cannot truncate out-of-range values.
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// HSV (or HSB) → RGB. Inputs are clamped to their ranges; hue wraps.
pub fn from_hsv(hsv: Hsv) -> Rgb {
    let h = hsv.h.rem_euclid(360.0);
    let s = hsv.s.clamp(0.0, 1.0);
    let v = hsv.v.clamp(0.0, 1.0);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    Rgb::new(channel(r + m), channel(g + m), channel(b + m))
}

/// HSL → RGB. Inputs are clamped to their ranges; hue wraps.
pub fn from_hsl(hsl: Hsl) -> Rgb {
    let s = hsl.s.clamp(0.0, 1.0);
    let l = hsl.l.clamp(0.0, 1.0);
    let v = l + s * l.min(1.0 - l);
    let sv = if v == 0.0 { 0.0 } else { 2.0 * (1.0 - l / v) };
    from_hsv(Hsv { h: hsl.h, s: sv, v })
}

/// `steps` lighter tints (towards white), nearest first, keeping the hue
/// and saturation (HSL lightness moved by equal steps).
pub fn lighter(c: Rgb, steps: usize) -> Vec<Rgb> {
    let hsl = to_hsl(c);
    (1..=steps)
        .map(|i| {
            let t = i as f64 / (steps + 1) as f64;
            from_hsl(Hsl {
                l: hsl.l + (1.0 - hsl.l) * t,
                ..hsl
            })
        })
        .collect()
}

/// `steps` darker shades (towards black), nearest first.
pub fn darker(c: Rgb, steps: usize) -> Vec<Rgb> {
    let hsl = to_hsl(c);
    (1..=steps)
        .map(|i| {
            let t = i as f64 / (steps + 1) as f64;
            from_hsl(Hsl {
                l: hsl.l * (1.0 - t),
                ..hsl
            })
        })
        .collect()
}

/// Euclidean distance in Oklab (ΔE_OK).
pub fn delta_e_ok(a: Lab, b: Lab) -> f64 {
    ((a.l - b.l).powi(2) + (a.a - b.a).powi(2) + (a.b - b.b).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    //! Reference tables from PowerToys `ColorConverterTest.cs`.
    use super::*;

    fn rgb_pct(r: f64, g: f64, b: f64) -> Rgb {
        // The PowerToys tables give RGB in percent; same conversion they use.
        let ch = |v: f64| (v / 100.0 * 255.0).round() as u8;
        Rgb::new(ch(r), ch(g), ch(b))
    }

    fn hex(s: &str) -> Rgb {
        Rgb::parse_hex(s).expect("valid hex in test table")
    }

    fn close(actual: f64, expected: f64, tol: f64, what: &str) {
        assert!(
            (actual - expected).abs() <= tol,
            "{what}: got {actual}, expected {expected} ± {tol}"
        );
    }

    fn round(v: f64, digits: i32) -> f64 {
        let p = 10f64.powi(digits);
        (v * p).round_ties_even() / p
    }

    /// (hue, sat %, light-or-value %, r %, g %, b %)
    const HSL_TABLE: &[(f64, f64, f64, f64, f64, f64)] = &[
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        (0.0, 0.0, 100.0, 100.0, 100.0, 100.0),
        (0.0, 100.0, 50.0, 100.0, 0.0, 0.0),
        (15.0, 100.0, 50.0, 100.0, 25.0, 0.0),
        (20.0, 60.0, 22.5, 36.0, 18.0, 9.0),
        (30.0, 100.0, 50.0, 100.0, 50.0, 0.0),
        (45.0, 100.0, 50.0, 100.0, 75.0, 0.0),
        (60.0, 100.0, 50.0, 100.0, 100.0, 0.0),
        (75.0, 100.0, 50.0, 75.0, 100.0, 0.0),
        (90.0, 100.0, 50.0, 50.0, 100.0, 0.0),
        (105.0, 100.0, 50.0, 25.0, 100.0, 0.0),
        (120.0, 100.0, 25.0, 0.0, 50.0, 0.0),
        (120.0, 100.0, 50.0, 0.0, 100.0, 0.0),
        (135.0, 100.0, 50.0, 0.0, 100.0, 25.0),
        (150.0, 100.0, 50.0, 0.0, 100.0, 50.0),
        (165.0, 100.0, 50.0, 0.0, 100.0, 75.0),
        (180.0, 100.0, 50.0, 0.0, 100.0, 100.0),
        (195.0, 100.0, 50.0, 0.0, 75.0, 100.0),
        (210.0, 100.0, 50.0, 0.0, 50.0, 100.0),
        (225.0, 100.0, 50.0, 0.0, 25.0, 100.0),
        (240.0, 100.0, 50.0, 0.0, 0.0, 100.0),
        (255.0, 100.0, 50.0, 25.0, 0.0, 100.0),
        (270.0, 100.0, 50.0, 50.0, 0.0, 100.0),
        (285.0, 100.0, 50.0, 75.0, 0.0, 100.0),
        (300.0, 100.0, 50.0, 100.0, 0.0, 100.0),
        (315.0, 100.0, 50.0, 100.0, 0.0, 75.0),
        (330.0, 100.0, 50.0, 100.0, 0.0, 50.0),
        (345.0, 100.0, 50.0, 100.0, 0.0, 25.0),
    ];

    const HSV_TABLE: &[(f64, f64, f64, f64, f64, f64)] = &[
        (0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        (0.0, 0.0, 100.0, 100.0, 100.0, 100.0),
        (0.0, 100.0, 100.0, 100.0, 0.0, 0.0),
        (15.0, 100.0, 100.0, 100.0, 25.0, 0.0),
        (20.0, 75.0, 36.0, 36.0, 18.0, 9.0),
        (30.0, 100.0, 100.0, 100.0, 50.0, 0.0),
        (45.0, 100.0, 100.0, 100.0, 75.0, 0.0),
        (60.0, 100.0, 100.0, 100.0, 100.0, 0.0),
        (75.0, 100.0, 100.0, 75.0, 100.0, 0.0),
        (90.0, 100.0, 100.0, 50.0, 100.0, 0.0),
        (105.0, 100.0, 100.0, 25.0, 100.0, 0.0),
        (120.0, 100.0, 50.0, 0.0, 50.0, 0.0),
        (120.0, 100.0, 100.0, 0.0, 100.0, 0.0),
        (135.0, 100.0, 100.0, 0.0, 100.0, 25.0),
        (150.0, 100.0, 100.0, 0.0, 100.0, 50.0),
        (165.0, 100.0, 100.0, 0.0, 100.0, 75.0),
        (180.0, 100.0, 100.0, 0.0, 100.0, 100.0),
        (195.0, 100.0, 100.0, 0.0, 75.0, 100.0),
        (210.0, 100.0, 100.0, 0.0, 50.0, 100.0),
        (225.0, 100.0, 100.0, 0.0, 25.0, 100.0),
        (240.0, 100.0, 100.0, 0.0, 0.0, 100.0),
        (255.0, 100.0, 100.0, 25.0, 0.0, 100.0),
        (270.0, 100.0, 100.0, 50.0, 0.0, 100.0),
        (285.0, 100.0, 100.0, 75.0, 0.0, 100.0),
        (300.0, 100.0, 100.0, 100.0, 0.0, 100.0),
        (315.0, 100.0, 100.0, 100.0, 0.0, 75.0),
        (330.0, 100.0, 100.0, 100.0, 0.0, 50.0),
        (345.0, 100.0, 100.0, 100.0, 0.0, 25.0),
    ];

    #[test]
    fn rgb_to_hsl() {
        for &(h, s, l, r, g, b) in HSL_TABLE {
            let c = rgb_pct(r, g, b);
            let hsl = to_hsl(c);
            // PowerToys tolerance is 0.2; the RGB→byte rounding of the
            // percent table needs a little more for the brown row.
            close(hsl.h, h, 0.5, &format!("{c} hue"));
            close(hsl.s * 100.0, s, 0.5, &format!("{c} saturation"));
            close(hsl.l * 100.0, l, 0.5, &format!("{c} lightness"));
        }
    }

    #[test]
    fn rgb_to_hsv_and_hsb() {
        for &(h, s, v, r, g, b) in HSV_TABLE {
            let c = rgb_pct(r, g, b);
            let hsv = to_hsv(c);
            close(hsv.h, h, 0.5, &format!("{c} hue"));
            close(hsv.s * 100.0, s, 0.5, &format!("{c} saturation"));
            close(hsv.v * 100.0, v, 0.5, &format!("{c} value"));
        }
    }

    #[test]
    fn hsv_and_hsl_back_to_rgb() {
        for &(h, s, v, r, g, b) in HSV_TABLE {
            let expected = rgb_pct(r, g, b);
            let got = from_hsv(Hsv {
                h,
                s: s / 100.0,
                v: v / 100.0,
            });
            for (a, e) in [
                (got.r, expected.r),
                (got.g, expected.g),
                (got.b, expected.b),
            ] {
                assert!(
                    a.abs_diff(e) <= 1,
                    "hsv({h},{s},{v}) -> {got}, expected {expected}"
                );
            }
        }
        for &(h, s, l, r, g, b) in HSL_TABLE {
            let expected = rgb_pct(r, g, b);
            let got = from_hsl(Hsl {
                h,
                s: s / 100.0,
                l: l / 100.0,
            });
            for (a, e) in [
                (got.r, expected.r),
                (got.g, expected.g),
                (got.b, expected.b),
            ] {
                assert!(
                    a.abs_diff(e) <= 1,
                    "hsl({h},{s},{l}) -> {got}, expected {expected}"
                );
            }
        }
        // Every byte color survives RGB → HSL → RGB exactly.
        for v in (0..=0xFF_FFFFu32).step_by(0x01_0305) {
            let c = Rgb::from_u32(v);
            assert_eq!(from_hsl(to_hsl(c)), c);
            assert_eq!(from_hsv(to_hsv(c)), c);
        }
    }

    #[test]
    fn rgb_to_cmyk() {
        // (c, m, y, k, r, g, b) in percent / bytes.
        let table: &[(f64, f64, f64, f64, u8, u8, u8)] = &[
            (0.0, 0.0, 0.0, 100.0, 0, 0, 0),
            (0.0, 0.0, 0.0, 0.0, 255, 255, 255),
            (0.0, 100.0, 100.0, 0.0, 255, 0, 0),
            (0.0, 75.0, 100.0, 0.0, 255, 64, 0),
            (0.0, 50.0, 75.0, 64.0, 92, 46, 23),
            (0.0, 50.0, 100.0, 0.0, 255, 128, 0),
            (0.0, 25.0, 100.0, 0.0, 255, 192, 0),
            (0.0, 0.0, 100.0, 0.0, 255, 255, 0),
            (25.0, 0.0, 100.0, 0.0, 192, 255, 0),
            (50.0, 0.0, 100.0, 0.0, 128, 255, 0),
            (75.0, 0.0, 100.0, 0.0, 64, 255, 0),
            (100.0, 0.0, 100.0, 50.0, 0, 128, 0),
            (100.0, 0.0, 100.0, 0.0, 0, 255, 0),
            (100.0, 0.0, 75.0, 0.0, 0, 255, 64),
            (100.0, 0.0, 50.0, 0.0, 0, 255, 128),
            (100.0, 0.0, 25.0, 0.0, 0, 255, 192),
            (100.0, 0.0, 0.0, 0.0, 0, 255, 255),
            (100.0, 25.0, 0.0, 0.0, 0, 192, 255),
            (100.0, 50.0, 0.0, 0.0, 0, 128, 255),
            (100.0, 75.0, 0.0, 0.0, 0, 64, 255),
            (100.0, 100.0, 0.0, 0.0, 0, 0, 255),
            (75.0, 100.0, 0.0, 0.0, 64, 0, 255),
            (50.0, 100.0, 0.0, 0.0, 128, 0, 255),
            (25.0, 100.0, 0.0, 0.0, 192, 0, 255),
            (0.0, 100.0, 0.0, 0.0, 255, 0, 255),
            (0.0, 100.0, 25.0, 0.0, 255, 0, 192),
            (0.0, 100.0, 50.0, 0.0, 255, 0, 128),
            (0.0, 100.0, 75.0, 0.0, 255, 0, 64),
        ];
        for &(c, m, y, k, r, g, b) in table {
            let col = Rgb::new(r, g, b);
            let v = to_cmyk(col);
            close(v.c * 100.0, c, 0.5, &format!("{col} cyan"));
            close(v.m * 100.0, m, 0.5, &format!("{col} magenta"));
            close(v.y * 100.0, y, 0.5, &format!("{col} yellow"));
            close(v.k * 100.0, k, 0.5, &format!("{col} black"));
            assert!(v.c.is_finite() && v.m.is_finite() && v.y.is_finite());
        }
    }

    #[test]
    fn rgb_to_hsi() {
        let table: &[(&str, f64, f64, f64)] = &[
            ("FFFFFF", 0.0, 0.0, 100.0),
            ("808080", 0.0, 0.0, 50.0),
            ("000000", 0.0, 0.0, 0.0),
            ("FF0000", 0.0, 100.0, 33.3),
            ("BFBF00", 60.0, 100.0, 50.0),
            ("008000", 120.0, 100.0, 16.7),
            ("80FFFF", 180.0, 40.0, 83.3),
            ("8080FF", 240.0, 25.0, 66.7),
            ("BF40BF", 300.0, 57.1, 58.3),
            ("A0A424", 61.8, 69.9, 47.1),
            ("411BEA", 251.1, 75.6, 42.6),
            ("1EAC41", 134.9, 66.7, 34.9),
            ("F0C80E", 49.5, 91.1, 59.3),
            ("B430E5", 283.7, 68.6, 59.6),
            ("ED7651", 14.3, 44.6, 57.0),
            ("FEF888", 56.9, 36.3, 83.5),
            ("19CB97", 162.4, 80.0, 49.5),
            ("362698", 248.3, 53.3, 31.9),
            ("7E7EB8", 240.5, 13.5, 57.0),
        ];
        for &(h, hue, s, i) in table {
            let v = to_hsi(hex(h));
            close(v.h, hue, 0.5, &format!("{h} hue"));
            close(v.s * 100.0, s, 0.5, &format!("{h} saturation"));
            close(v.i * 100.0, i, 0.5, &format!("{h} intensity"));
        }
    }

    /// (hex, hue, whiteness %, blackness %, NCol hue)
    const HWB_TABLE: &[(&str, f64, f64, f64, &str)] = &[
        ("FFFFFF", 0.0, 100.0, 0.0, "R0"),
        ("808080", 0.0, 50.0, 50.0, "R0"),
        ("000000", 0.0, 0.0, 100.0, "R0"),
        ("FF0000", 0.0, 0.0, 0.0, "R0"),
        ("BFBF00", 60.0, 0.0, 25.0, "Y0"),
        ("008000", 120.0, 0.0, 50.0, "G0"),
        ("80FFFF", 180.0, 50.0, 0.0, "C0"),
        ("8080FF", 240.0, 50.0, 0.0, "B0"),
        ("BF40BF", 300.0, 25.0, 25.0, "M0"),
        ("A0A424", 62.0, 14.0, 36.0, "Y3"),
        ("411BEA", 251.0, 11.0, 8.0, "B18"),
        ("1EAC41", 135.0, 12.0, 33.0, "G25"),
        ("F0C80E", 49.0, 5.0, 6.0, "R82"),
        ("B430E5", 284.0, 19.0, 10.0, "B73"),
        ("ED7651", 14.0, 32.0, 7.0, "R24"),
        ("FEF888", 57.0, 53.0, 0.0, "R95"),
        ("19CB97", 162.0, 10.0, 20.0, "G71"),
        ("362698", 248.0, 15.0, 40.0, "B14"),
        ("7E7EB8", 240.0, 49.0, 28.0, "B0"),
    ];

    #[test]
    fn rgb_to_hwb_and_ncol() {
        for &(h, hue_deg, w, b, ncol) in HWB_TABLE {
            let v = to_hwb(hex(h));
            close(v.h, hue_deg, 0.5, &format!("{h} hue"));
            close(v.w * 100.0, w, 0.5, &format!("{h} whiteness"));
            close(v.b * 100.0, b, 0.5, &format!("{h} blackness"));
            let n = to_ncol(hex(h));
            assert_eq!(n.hue, ncol, "{h} NCol hue");
            close(n.w, v.w, 0.0, "ncol whiteness");
            close(n.b, v.b, 0.0, "ncol blackness");
        }
    }

    #[test]
    fn rgb_to_cielab() {
        let table: &[(&str, f64, f64, f64)] = &[
            ("FFFFFF", 100.00, 0.00, 0.00),
            ("808080", 53.59, 0.00, 0.00),
            ("000000", 0.00, 0.00, 0.00),
            ("FF0000", 53.24, 80.09, 67.20),
            ("008000", 46.23, -51.70, 49.90),
            ("80FFFF", 93.16, -35.23, -10.87),
            ("8080FF", 59.20, 33.10, -63.46),
            ("BF40BF", 50.10, 65.50, -41.48),
            ("BFBF00", 75.04, -17.35, 76.03),
            ("0048BA", 34.35, 27.94, -64.80),
            ("B0BF1A", 73.91, -23.39, 71.15),
            ("D0FF14", 93.87, -40.20, 88.97),
            ("1B4D3E", 29.13, -20.96, 3.95),
            ("FFEF00", 93.01, -13.86, 91.48),
            ("FFA600", 75.16, 23.41, 79.10),
            ("1A2421", 13.18, -5.23, 0.56),
            ("003399", 25.76, 28.89, -59.09),
            ("D70A53", 46.03, 71.90, 18.03),
            ("80FFD5", 92.09, -45.08, 9.29),
            ("EFDFBB", 89.26, -0.13, 19.65),
            ("5218FA", 36.65, 75.63, -97.70),
            ("FF496C", 59.08, 69.89, 21.80),
            ("545AA7", 41.20, 19.32, -42.34),
            ("E6A8D7", 75.91, 30.13, -14.79),
            ("ADDFAD", 84.32, -25.67, 19.37),
            ("E3F988", 94.25, -23.70, 51.58),
        ];
        for &(h, l, a, b) in table {
            let v = to_lab(hex(h));
            // Same check as PowerToys: equal after rounding to 2 digits.
            close(round(v.l, 2), l, 1e-9, &format!("{h} L"));
            close(round(v.a, 2) + 0.0, a, 1e-9, &format!("{h} a"));
            close(round(v.b, 2) + 0.0, b, 1e-9, &format!("{h} b"));
        }
    }

    /// (hex, L, a, b, C, h) — Oklab and Oklch.
    const OKLAB_TABLE: &[(&str, f64, f64, f64, f64, f64)] = &[
        ("FFFFFF", 1.00, 0.00, 0.00, 0.0, 0.0),
        ("808080", 0.6, 0.00, 0.00, 0.0, 0.0),
        ("000000", 0.00, 0.00, 0.00, 0.0, 0.0),
        ("FF0000", 0.628, 0.22, 0.13, 0.258, 29.23),
        ("008000", 0.52, -0.14, 0.11, 0.177, 142.5),
        ("80FFFF", 0.928, -0.11, -0.03, 0.113, 195.38),
        ("8080FF", 0.661, 0.03, -0.18, 0.184, 280.13),
        ("BF40BF", 0.598, 0.18, -0.11, 0.216, 327.86),
        ("BFBF00", 0.779, -0.06, 0.16, 0.17, 109.77),
        ("0048BA", 0.444, -0.03, -0.19, 0.19, 260.86),
        ("B0BF1A", 0.767, -0.07, 0.15, 0.169, 115.4),
        ("D0FF14", 0.934, -0.12, 0.19, 0.224, 122.28),
        ("1B4D3E", 0.382, -0.06, 0.01, 0.06, 170.28),
        ("FFEF00", 0.935, -0.05, 0.19, 0.198, 104.67),
        ("FFA600", 0.794, 0.06, 0.16, 0.171, 71.19),
        ("1A2421", 0.25, -0.02, 0.0, 0.015, 174.74),
        ("003399", 0.371, -0.02, -0.17, 0.173, 262.12),
        ("D70A53", 0.563, 0.22, 0.04, 0.222, 11.5),
        ("80FFD5", 0.916, -0.13, 0.02, 0.129, 169.38),
        ("EFDFBB", 0.907, 0.0, 0.05, 0.05, 86.89),
        ("5218FA", 0.489, 0.05, -0.28, 0.286, 279.13),
        ("FF496C", 0.675, 0.21, 0.05, 0.217, 14.37),
        ("545AA7", 0.5, 0.02, -0.12, 0.121, 277.7),
        ("E6A8D7", 0.804, 0.09, -0.04, 0.095, 335.4),
        ("ADDFAD", 0.856, -0.07, 0.05, 0.086, 144.78),
        ("E3F988", 0.942, -0.07, 0.12, 0.141, 118.24),
    ];

    #[test]
    fn rgb_to_oklab_and_oklch() {
        for &(h, l, a, b, c, hue_deg) in OKLAB_TABLE {
            let lab = to_oklab(hex(h));
            close(round(lab.l, 3), l, 1e-9, &format!("{h} L"));
            close(round(lab.a, 2) + 0.0, a, 1e-9, &format!("{h} a"));
            close(round(lab.b, 2) + 0.0, b, 1e-9, &format!("{h} b"));
            let lch = to_oklch(hex(h));
            close(round(lch.l, 3), l, 1e-9, &format!("{h} Lch L"));
            close(round(lch.c, 3), c, 1e-9, &format!("{h} C"));
            close(round(lch.h, 2), hue_deg, 1e-9, &format!("{h} h"));
        }
    }

    #[test]
    fn rgb_to_ciexyz() {
        let table: &[(&str, f64, f64, f64)] = &[
            ("FFFFFF", 95.0456, 100.0000, 108.9058),
            ("808080", 20.5166, 21.5861, 23.5085),
            ("000000", 0.0, 0.0, 0.0),
            ("FF0000", 41.2391, 21.2639, 1.9331),
            ("008000", 7.7188, 15.4377, 2.5729),
            ("80FFFF", 62.7084, 83.3261, 107.3900),
            ("8080FF", 34.6688, 27.2469, 98.0434),
            ("BF40BF", 32.7217, 18.5062, 51.1405),
            ("BFBF00", 40.1154, 48.3384, 7.2171),
            ("0048BA", 11.1792, 8.1793, 47.4455),
            ("B0BF1A", 36.7205, 46.5663, 8.0311),
            ("D0FF14", 61.8965, 84.9797, 13.8037),
            ("1B4D3E", 3.9752, 5.8883, 5.4847),
            ("FFEF00", 72.1042, 82.9942, 12.2215),
            ("FFA600", 54.8747, 48.5351, 6.4783),
            ("1A2421", 1.3313, 1.5911, 1.6759),
            ("003399", 6.9329, 4.6672, 30.6735),
            ("D70A53", 29.6934, 15.2913, 9.5719),
            ("80FFD5", 56.6693, 80.9105, 75.5840),
            ("EFDFBB", 70.9510, 74.7146, 57.6991),
            ("5218FA", 21.0597, 9.3488, 91.1403),
            ("FF496C", 46.3280, 27.1114, 16.9814),
            ("545AA7", 14.2864, 11.9869, 38.1214),
            ("E6A8D7", 58.8989, 49.7359, 70.7897),
            ("ADDFAD", 51.1617, 64.6757, 49.3246),
            ("E3F988", 69.9955, 85.8597, 36.1785),
        ];
        for &(h, x, y, z) in table {
            let v = to_xyz(hex(h));
            close(round(v.x * 100.0, 4), x, 1e-9, &format!("{h} X"));
            close(round(v.y * 100.0, 4), y, 1e-9, &format!("{h} Y"));
            close(round(v.z * 100.0, 4), z, 1e-9, &format!("{h} Z"));
        }
    }

    #[test]
    fn shades_move_lightness_only() {
        let c = hex("8A1538");
        let base = to_hsl(c);
        let up = lighter(c, 3);
        let down = darker(c, 3);
        assert_eq!(up.len(), 3);
        assert_eq!(down.len(), 3);
        let mut prev = base.l;
        for s in &up {
            let hsl = to_hsl(*s);
            assert!(hsl.l > prev, "lighter must get lighter: {s}");
            close(hsl.h, base.h, 1.5, "hue kept");
            prev = hsl.l;
        }
        let mut prev = base.l;
        for s in &down {
            let l = to_hsl(*s).l;
            assert!(l < prev, "darker must get darker: {s}");
            prev = l;
        }
        assert_eq!(lighter(Rgb::WHITE, 2), vec![Rgb::WHITE; 2]);
        assert_eq!(darker(Rgb::BLACK, 2), vec![Rgb::BLACK; 2]);
    }

    #[test]
    fn delta_e_is_a_metric() {
        let a = to_oklab(hex("FF0000"));
        let b = to_oklab(hex("00FF00"));
        assert_eq!(delta_e_ok(a, a), 0.0);
        close(delta_e_ok(a, b), delta_e_ok(b, a), 1e-15, "symmetric");
        close(
            delta_e_ok(to_oklab(Rgb::BLACK), to_oklab(Rgb::WHITE)),
            1.0,
            1e-3,
            "black-white",
        );
    }
}
