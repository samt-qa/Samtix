//! WCAG 2.x contrast ratio and the AA/AAA success criteria.
//!
//! - Contrast ratio: `(L1 + 0.05) / (L2 + 0.05)` with `L1` the lighter
//!   relative luminance ([`Rgb::luminance`]); from 1 (none) to 21 (black on
//!   white). WCAG 2.2 SC 1.4.3 / SC 1.4.6, "contrast ratio" definition.
//! - Thresholds: AA 4.5 for normal text and 3 for large text (at least 18 pt,
//!   or 14 pt bold); AAA 7 and 4.5. The ratio is compared unrounded, as the
//!   WCAG understanding documents require (4.499 fails AA).

use crate::Rgb;

pub const AA_NORMAL: f64 = 4.5;
pub const AA_LARGE: f64 = 3.0;
pub const AAA_NORMAL: f64 = 7.0;
pub const AAA_LARGE: f64 = 4.5;

/// Contrast ratio of two colors, 1..=21, independent of their order.
pub fn contrast_ratio(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// The ratio and which criteria it passes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contrast {
    /// Unrounded ratio.
    pub ratio: f64,
    pub aa_normal: bool,
    pub aa_large: bool,
    pub aaa_normal: bool,
    pub aaa_large: bool,
}

/// Check text color `fg` on background `bg`.
pub fn check(fg: Rgb, bg: Rgb) -> Contrast {
    let ratio = contrast_ratio(fg, bg);
    Contrast {
        ratio,
        aa_normal: ratio >= AA_NORMAL,
        aa_large: ratio >= AA_LARGE,
        aaa_normal: ratio >= AAA_NORMAL,
        aaa_large: ratio >= AAA_LARGE,
    }
}

/// The ratio as it is usually shown: two decimals, truncated rather than
/// rounded so a failing ratio never displays as a passing one (4.499 shows as 4.49).
pub fn display_ratio(ratio: f64) -> String {
    let t = (ratio * 100.0).floor() / 100.0;
    format!("{t:.2}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ratio(a: u32, b: u32) -> f64 {
        contrast_ratio(Rgb::from_u32(a), Rgb::from_u32(b))
    }

    #[test]
    fn extremes_and_symmetry() {
        assert!((ratio(0x000000, 0xFFFFFF) - 21.0).abs() < 1e-9);
        assert!((ratio(0xFFFFFF, 0x000000) - 21.0).abs() < 1e-9);
        assert!((ratio(0x8A1538, 0x8A1538) - 1.0).abs() < 1e-12);
        assert_eq!(ratio(0x123456, 0xABCDEF), ratio(0xABCDEF, 0x123456));
    }

    #[test]
    fn reference_values() {
        // Values from the WebAIM contrast checker.
        assert_eq!(display_ratio(ratio(0x777777, 0xFFFFFF)), "4.47");
        assert_eq!(display_ratio(ratio(0x767676, 0xFFFFFF)), "4.54");
        assert_eq!(display_ratio(ratio(0x0000FF, 0xFFFFFF)), "8.59");
        assert_eq!(display_ratio(ratio(0xFF0000, 0xFFFFFF)), "3.99");
        assert_eq!(display_ratio(ratio(0x8A1538, 0xFFFFFF)), "9.35");
    }

    #[test]
    fn criteria() {
        // #777 on white: 4.48, large text only.
        let c = check(Rgb::from_u32(0x777777), Rgb::WHITE);
        assert!(c.aa_large && !c.aa_normal && c.aaa_large == (c.ratio >= 4.5));
        assert!(!c.aaa_normal);
        // #767676 on white just passes AA for normal text.
        let c = check(Rgb::from_u32(0x767676), Rgb::WHITE);
        assert!(c.aa_normal && c.aa_large && c.aaa_large && !c.aaa_normal);
        let c = check(Rgb::BLACK, Rgb::WHITE);
        assert!(c.aa_normal && c.aa_large && c.aaa_normal && c.aaa_large);
        let c = check(Rgb::from_u32(0xCCCCCC), Rgb::WHITE);
        assert!(!c.aa_normal && !c.aa_large && !c.aaa_normal && !c.aaa_large);
    }

    #[test]
    fn display_never_rounds_up() {
        assert_eq!(display_ratio(4.4999), "4.49");
        assert_eq!(display_ratio(21.0), "21.00");
        assert_eq!(display_ratio(1.0), "1.00");
    }
}
