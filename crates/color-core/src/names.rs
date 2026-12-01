//! Approximate color names.
//!
//! A small table of well-known colors; the name of a color is the entry with
//! the smallest ΔE in Oklab (Euclidean distance, perceptually uniform). The
//! table holds stable ids only: the Arabic and English names live in
//! `locales/{ar,en}/common.ftl` as `color-<id>`, like every other string.
//!
//! PowerToys names colors with HSL buckets (`ColorNameHelper.cs`); Samtix uses
//! a nearest-neighbour search instead, as its spec asks.

use std::sync::OnceLock;

use crate::Rgb;
use crate::convert::{self, Lab};

/// One named reference color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamedColor {
    /// Message id suffix: the localized name is `color-<id>`.
    pub id: &'static str,
    pub rgb: Rgb,
}

const fn n(id: &'static str, hex: u32) -> NamedColor {
    NamedColor {
        id,
        rgb: Rgb::from_u32(hex),
    }
}

/// The name table. Values follow CSS/X11 and common design usage.
pub const TABLE: &[NamedColor] = &[
    // Neutrals
    n("black", 0x000000),
    n("charcoal", 0x36454F),
    n("dark-gray", 0x404040),
    n("gray", 0x808080),
    n("slate-gray", 0x708090),
    n("light-gray", 0xC0C0C0),
    n("white", 0xFFFFFF),
    n("ivory", 0xFFFFF0),
    n("cream", 0xFFFDD0),
    n("beige", 0xF5F5DC),
    // Reds and pinks
    n("red", 0xFF0000),
    n("dark-red", 0x8B0000),
    n("crimson", 0xDC143C),
    n("maroon", 0x800000),
    n("burgundy", 0x800020),
    n("wine", 0x722F37),
    n("brick", 0xB22222),
    n("tomato", 0xFF6347),
    n("coral", 0xFF7F50),
    n("salmon", 0xFA8072),
    n("light-pink", 0xFFB6C1),
    n("pink", 0xFF69B4),
    n("deep-pink", 0xFF1493),
    // Oranges and browns
    n("orange", 0xFFA500),
    n("dark-orange", 0xFF8C00),
    n("light-orange", 0xFFD580),
    n("peach", 0xFFE5B4),
    n("amber", 0xFFBF00),
    n("rust", 0xB7410E),
    n("copper", 0xB87333),
    n("bronze", 0xCD7F32),
    n("chocolate", 0xD2691E),
    n("brown", 0x964B00),
    n("dark-brown", 0x5C4033),
    n("light-brown", 0xB5651D),
    n("coffee", 0x6F4E37),
    n("tan", 0xD2B48C),
    n("wheat", 0xF5DEB3),
    n("sand", 0xC2B280),
    // Yellows
    n("gold", 0xFFD700),
    n("yellow", 0xFFFF00),
    n("light-yellow", 0xFFFFE0),
    n("lemon", 0xFFF44F),
    n("mustard", 0xE1AD01),
    n("khaki", 0xF0E68C),
    n("dark-yellow", 0x9B870C),
    // Greens
    n("olive", 0x808000),
    n("olive-green", 0x6B8E23),
    n("lime", 0x00FF00),
    n("chartreuse", 0x7FFF00),
    n("pistachio", 0x93C572),
    n("light-green", 0x90EE90),
    n("mint", 0x98FF98),
    n("green", 0x008000),
    n("dark-green", 0x006400),
    n("forest-green", 0x228B22),
    n("sea-green", 0x2E8B57),
    n("emerald", 0x50C878),
    // Cyans and blues
    n("teal", 0x008080),
    n("turquoise", 0x40E0D0),
    n("cyan", 0x00FFFF),
    n("sky-blue", 0x87CEEB),
    n("light-blue", 0xADD8E6),
    n("azure", 0x007FFF),
    n("steel-blue", 0x4682B4),
    n("blue-gray", 0x7393B3),
    n("royal-blue", 0x4169E1),
    n("blue", 0x0000FF),
    n("dark-blue", 0x00008B),
    n("navy", 0x000080),
    n("indigo", 0x4B0082),
    // Purples
    n("violet", 0x8F00FF),
    n("purple", 0x800080),
    n("dark-purple", 0x301934),
    n("plum", 0x8E4585),
    n("orchid", 0xDA70D6),
    n("magenta", 0xFF00FF),
    n("lilac", 0xC8A2C8),
    n("lavender", 0xE6E6FA),
    n("periwinkle", 0xCCCCFF),
    n("mauve", 0xE0B0FF),
];

fn table_lab() -> &'static [Lab] {
    static LAB: OnceLock<Vec<Lab>> = OnceLock::new();
    LAB.get_or_init(|| TABLE.iter().map(|e| convert::to_oklab(e.rgb)).collect())
}

/// The nearest named color and its ΔE_OK distance.
pub fn nearest(c: Rgb) -> (NamedColor, f64) {
    let lab = convert::to_oklab(c);
    let mut best = (TABLE[0], f64::INFINITY);
    for (entry, ref_lab) in TABLE.iter().zip(table_lab()) {
        let d = convert::delta_e_ok(lab, *ref_lab);
        if d < best.1 {
            best = (*entry, d);
        }
    }
    best
}

/// Fluent message id of the nearest name, e.g. `color-crimson`.
pub fn message_id(c: Rgb) -> String {
    format!("color-{}", nearest(c).0.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn table_is_consistent() {
        let ids: BTreeSet<_> = TABLE.iter().map(|e| e.id).collect();
        assert_eq!(ids.len(), TABLE.len(), "duplicate id");
        let colors: BTreeSet<_> = TABLE.iter().map(|e| e.rgb).collect();
        assert_eq!(colors.len(), TABLE.len(), "duplicate color");
        for e in TABLE {
            assert!(
                e.id.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{}",
                e.id
            );
        }
    }

    #[test]
    fn exact_entries_name_themselves() {
        for e in TABLE {
            let (hit, d) = nearest(e.rgb);
            assert_eq!(hit.id, e.id);
            assert_eq!(d, 0.0);
        }
    }

    #[test]
    fn near_colors() {
        let name = |v: u32| nearest(Rgb::from_u32(v)).0.id;
        assert_eq!(name(0xFE0101), "red");
        assert_eq!(name(0x050505), "black");
        assert_eq!(name(0xFAFAFA), "white");
        assert_eq!(name(0x7F7F7F), "gray");
        assert_eq!(name(0x8A1538), "burgundy");
        assert_eq!(name(0x0000F0), "blue");
        assert_eq!(name(0x00FE00), "lime");
        assert_eq!(name(0xFFD800), "gold");
        assert_eq!(name(0x1E90FF), "azure"); // dodger blue
        assert_eq!(message_id(Rgb::new(0, 0x80, 0x01)), "color-green");
    }
}
