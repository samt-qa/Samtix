//! Color conversions and formats (pure, OS-independent).
//!
//! Behaviour ported from Microsoft PowerToys (MIT):
//! - `src/common/ManagedCommon/ColorFormatHelper.cs` — every color space
//!   conversion, the `%Xx` template language and the default format templates
//!   ([`convert`], [`format`]).
//! - `src/modules/colorPicker/ColorPickerUI/Helpers/ColorRepresentationHelper.cs`
//!   — `%Na` (color name) replaced after the numeric parameters.
//! - `src/modules/colorPicker/ColorPickerUI/Controls/HSVColor.cs` — HSV → RGB.
//! - Reference values in the tests come from PowerToys
//!   `ColorPickerUI.UnitTests/Helpers/ColorConverterTest.cs` and
//!   `ColorFormatConversionTest.cs` (themselves taken from Wikipedia, culori and
//!   Bruce Lindbloom's calculator).
//!
//! Color names are new in Samtix: instead of PowerToys' HSL buckets
//! (`ColorNameHelper.cs`) the nearest entry of a name table is picked by ΔE in
//! Oklab ([`names`]).
//!
//! Also new in Samtix: developer formats (Tailwind classes, SwiftUI, Flutter
//! / Jetpack Compose, CSS `oklch()`), the Tailwind palette ([`tailwind`]) and
//! the WCAG 2.x contrast checker ([`contrast`]).
#![forbid(unsafe_code)]

pub mod contrast;
pub mod convert;
pub mod format;
pub mod names;
pub mod tailwind;

use std::fmt;
use std::str::FromStr;

/// An opaque sRGB color, 8 bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseColorError {
    #[error("`{0}` is not a #RRGGBB or #RGB color")]
    InvalidHex(String),
}

impl Rgb {
    pub const BLACK: Rgb = Rgb::new(0, 0, 0);
    pub const WHITE: Rgb = Rgb::new(255, 255, 255);

    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// From `0xRRGGBB` (the upper byte is ignored).
    pub const fn from_u32(v: u32) -> Self {
        Self::new((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    /// As `0xRRGGBB`.
    pub const fn to_u32(self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | self.b as u32
    }

    /// As `0xBBGGRR` (Win32 `COLORREF` order).
    pub const fn to_bgr_u32(self) -> u32 {
        ((self.b as u32) << 16) | ((self.g as u32) << 8) | self.r as u32
    }

    /// `#RRGGBB`, upper case.
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Parse `#RRGGBB`, `RRGGBB`, `#RGB` or `RGB` (case-insensitive,
    /// surrounding whitespace ignored).
    pub fn parse_hex(s: &str) -> Result<Self, ParseColorError> {
        let err = || ParseColorError::InvalidHex(s.to_owned());
        let t = s.trim();
        let t = t.strip_prefix('#').unwrap_or(t);
        if !t.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(err());
        }
        let v = u32::from_str_radix(t, 16).map_err(|_| err())?;
        match t.len() {
            6 => Ok(Self::from_u32(v)),
            3 => {
                let expand = |n: u32| ((n & 0xF) * 0x11) as u8;
                Ok(Self::new(expand(v >> 8), expand(v >> 4), expand(v)))
            }
            _ => Err(err()),
        }
    }

    /// Relative luminance (WCAG 2.x), 0 for black to 1 for white.
    pub fn luminance(self) -> f64 {
        let (r, g, b) = convert::linear_rgb(self);
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// Whether dark text reads better than light text on this color.
    pub fn prefers_dark_text(self) -> bool {
        // Contrast against black vs. white; the larger wins.
        let l = self.luminance();
        (l + 0.05) / 0.05 >= 1.05 / (l + 0.05)
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl FromStr for Rgb {
    type Err = ParseColorError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_hex(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_roundtrip() {
        let c = Rgb::new(0x8A, 0x15, 0x38);
        assert_eq!(c.to_hex(), "#8A1538");
        assert_eq!(Rgb::parse_hex("#8a1538"), Ok(c));
        assert_eq!(Rgb::parse_hex(" 8A1538 "), Ok(c));
        assert_eq!("#fa0".parse::<Rgb>(), Ok(Rgb::new(0xFF, 0xAA, 0x00)));
        assert!(Rgb::parse_hex("#12345").is_err());
        assert!(Rgb::parse_hex("#GGGGGG").is_err());
        assert!(Rgb::parse_hex("+12345").is_err());
        assert!(Rgb::parse_hex("").is_err());
    }

    #[test]
    fn integer_forms() {
        let c = Rgb::new(0x12, 0x34, 0x56);
        assert_eq!(c.to_u32(), 0x123456);
        assert_eq!(c.to_bgr_u32(), 0x563412);
        assert_eq!(Rgb::from_u32(0xFF123456), c);
    }

    #[test]
    fn text_contrast() {
        assert!(Rgb::WHITE.prefers_dark_text());
        assert!(!Rgb::BLACK.prefers_dark_text());
        assert!(Rgb::new(0xFF, 0xD7, 0x00).prefers_dark_text()); // gold
        assert!(!Rgb::new(0x8A, 0x15, 0x38).prefers_dark_text()); // brand primary
        assert!((Rgb::WHITE.luminance() - 1.0).abs() < 1e-12);
    }
}
