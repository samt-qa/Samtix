//! The Tailwind CSS default color palette and the nearest class of a color.
//!
//! The values are Tailwind v3's sRGB palette (`tailwindcss/colors`, v3.4,
//! shades 50–950). Tailwind v4 keeps the same names and shades but defines
//! them in `oklch()`; the sRGB hex values here are within a small ΔE of v4's,
//! so the nearest class is the same name in both versions.
//!
//! The nearest class is picked by the smallest ΔE in Oklab, like the color
//! names in [`crate::names`]. Because the palette is coarse, the class is an
//! approximation; the exact value is Tailwind's arbitrary value syntax
//! (`[#E07A5F]`), offered as its own format.

use std::sync::OnceLock;

use crate::Rgb;
use crate::convert::{self, Lab};

/// Shade numbers, in the order of the values in [`FAMILIES`].
pub const SHADES: [u16; 11] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];

/// Every color family of the default palette with its eleven shades.
pub const FAMILIES: &[(&str, [u32; 11])] = &[
    (
        "slate",
        [
            0xf8fafc, 0xf1f5f9, 0xe2e8f0, 0xcbd5e1, 0x94a3b8, 0x64748b, 0x475569, 0x334155,
            0x1e293b, 0x0f172a, 0x020617,
        ],
    ),
    (
        "gray",
        [
            0xf9fafb, 0xf3f4f6, 0xe5e7eb, 0xd1d5db, 0x9ca3af, 0x6b7280, 0x4b5563, 0x374151,
            0x1f2937, 0x111827, 0x030712,
        ],
    ),
    (
        "zinc",
        [
            0xfafafa, 0xf4f4f5, 0xe4e4e7, 0xd4d4d8, 0xa1a1aa, 0x71717a, 0x52525b, 0x3f3f46,
            0x27272a, 0x18181b, 0x09090b,
        ],
    ),
    (
        "neutral",
        [
            0xfafafa, 0xf5f5f5, 0xe5e5e5, 0xd4d4d4, 0xa3a3a3, 0x737373, 0x525252, 0x404040,
            0x262626, 0x171717, 0x0a0a0a,
        ],
    ),
    (
        "stone",
        [
            0xfafaf9, 0xf5f5f4, 0xe7e5e4, 0xd6d3d1, 0xa8a29e, 0x78716c, 0x57534e, 0x44403c,
            0x292524, 0x1c1917, 0x0c0a09,
        ],
    ),
    (
        "red",
        [
            0xfef2f2, 0xfee2e2, 0xfecaca, 0xfca5a5, 0xf87171, 0xef4444, 0xdc2626, 0xb91c1c,
            0x991b1b, 0x7f1d1d, 0x450a0a,
        ],
    ),
    (
        "orange",
        [
            0xfff7ed, 0xffedd5, 0xfed7aa, 0xfdba74, 0xfb923c, 0xf97316, 0xea580c, 0xc2410c,
            0x9a3412, 0x7c2d12, 0x431407,
        ],
    ),
    (
        "amber",
        [
            0xfffbeb, 0xfef3c7, 0xfde68a, 0xfcd34d, 0xfbbf24, 0xf59e0b, 0xd97706, 0xb45309,
            0x92400e, 0x78350f, 0x451a03,
        ],
    ),
    (
        "yellow",
        [
            0xfefce8, 0xfef9c3, 0xfef08a, 0xfde047, 0xfacc15, 0xeab308, 0xca8a04, 0xa16207,
            0x854d0e, 0x713f12, 0x422006,
        ],
    ),
    (
        "lime",
        [
            0xf7fee7, 0xecfccb, 0xd9f99d, 0xbef264, 0xa3e635, 0x84cc16, 0x65a30d, 0x4d7c0f,
            0x3f6212, 0x365314, 0x1a2e05,
        ],
    ),
    (
        "green",
        [
            0xf0fdf4, 0xdcfce7, 0xbbf7d0, 0x86efac, 0x4ade80, 0x22c55e, 0x16a34a, 0x15803d,
            0x166534, 0x14532d, 0x052e16,
        ],
    ),
    (
        "emerald",
        [
            0xecfdf5, 0xd1fae5, 0xa7f3d0, 0x6ee7b7, 0x34d399, 0x10b981, 0x059669, 0x047857,
            0x065f46, 0x064e3b, 0x022c22,
        ],
    ),
    (
        "teal",
        [
            0xf0fdfa, 0xccfbf1, 0x99f6e4, 0x5eead4, 0x2dd4bf, 0x14b8a6, 0x0d9488, 0x0f766e,
            0x115e59, 0x134e4a, 0x042f2e,
        ],
    ),
    (
        "cyan",
        [
            0xecfeff, 0xcffafe, 0xa5f3fc, 0x67e8f9, 0x22d3ee, 0x06b6d4, 0x0891b2, 0x0e7490,
            0x155e75, 0x164e63, 0x083344,
        ],
    ),
    (
        "sky",
        [
            0xf0f9ff, 0xe0f2fe, 0xbae6fd, 0x7dd3fc, 0x38bdf8, 0x0ea5e9, 0x0284c7, 0x0369a1,
            0x075985, 0x0c4a6e, 0x082f49,
        ],
    ),
    (
        "blue",
        [
            0xeff6ff, 0xdbeafe, 0xbfdbfe, 0x93c5fd, 0x60a5fa, 0x3b82f6, 0x2563eb, 0x1d4ed8,
            0x1e40af, 0x1e3a8a, 0x172554,
        ],
    ),
    (
        "indigo",
        [
            0xeef2ff, 0xe0e7ff, 0xc7d2fe, 0xa5b4fc, 0x818cf8, 0x6366f1, 0x4f46e5, 0x4338ca,
            0x3730a3, 0x312e81, 0x1e1b4b,
        ],
    ),
    (
        "violet",
        [
            0xf5f3ff, 0xede9fe, 0xddd6fe, 0xc4b5fd, 0xa78bfa, 0x8b5cf6, 0x7c3aed, 0x6d28d9,
            0x5b21b6, 0x4c1d95, 0x2e1065,
        ],
    ),
    (
        "purple",
        [
            0xfaf5ff, 0xf3e8ff, 0xe9d5ff, 0xd8b4fe, 0xc084fc, 0xa855f7, 0x9333ea, 0x7e22ce,
            0x6b21a8, 0x581c87, 0x3b0764,
        ],
    ),
    (
        "fuchsia",
        [
            0xfdf4ff, 0xfae8ff, 0xf5d0fe, 0xf0abfc, 0xe879f9, 0xd946ef, 0xc026d3, 0xa21caf,
            0x86198f, 0x701a75, 0x4a044e,
        ],
    ),
    (
        "pink",
        [
            0xfdf2f8, 0xfce7f3, 0xfbcfe8, 0xf9a8d4, 0xf472b6, 0xec4899, 0xdb2777, 0xbe185d,
            0x9d174d, 0x831843, 0x500724,
        ],
    ),
    (
        "rose",
        [
            0xfff1f2, 0xffe4e6, 0xfecdd3, 0xfda4af, 0xfb7185, 0xf43f5e, 0xe11d48, 0xbe123c,
            0x9f1239, 0x881337, 0x4c0519,
        ],
    ),
];

/// One palette entry: class name (`orange-400`, `black`, `white`) and value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TailwindColor {
    pub class: String,
    pub rgb: Rgb,
}

fn palette() -> &'static [(TailwindColor, Lab)] {
    static PALETTE: OnceLock<Vec<(TailwindColor, Lab)>> = OnceLock::new();
    PALETTE.get_or_init(|| {
        let mut out = Vec::with_capacity(FAMILIES.len() * SHADES.len() + 2);
        for (class, rgb) in [("black", Rgb::BLACK), ("white", Rgb::WHITE)] {
            out.push((
                TailwindColor {
                    class: class.to_owned(),
                    rgb,
                },
                convert::to_oklab(rgb),
            ));
        }
        for (family, values) in FAMILIES {
            for (shade, v) in SHADES.iter().zip(values) {
                let rgb = Rgb::from_u32(*v);
                out.push((
                    TailwindColor {
                        class: format!("{family}-{shade}"),
                        rgb,
                    },
                    convert::to_oklab(rgb),
                ));
            }
        }
        out
    })
}

/// The nearest palette color of `c` and its ΔE_OK distance (0 when exact).
pub fn nearest(c: Rgb) -> (&'static TailwindColor, f64) {
    let lab = convert::to_oklab(c);
    let mut best: Option<(&'static TailwindColor, f64)> = None;
    for (entry, ref_lab) in palette() {
        let d = convert::delta_e_ok(lab, *ref_lab);
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((entry, d));
        }
    }
    // The palette is never empty; `black` is a harmless fallback.
    best.unwrap_or_else(|| (&palette()[0].0, 0.0))
}

/// Class name of the nearest palette color, e.g. `orange-400`.
pub fn nearest_class(c: Rgb) -> &'static str {
    &nearest(c).0.class
}

/// Tailwind's arbitrary value for exactly `c`, e.g. `[#E07A5F]`.
pub fn arbitrary(c: Rgb) -> String {
    format!("[{}]", c.to_hex())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn palette_is_complete_and_unique() {
        assert_eq!(FAMILIES.len(), 22);
        assert_eq!(palette().len(), 22 * 11 + 2);
        let classes: BTreeSet<_> = palette().iter().map(|(e, _)| e.class.clone()).collect();
        assert_eq!(classes.len(), palette().len(), "duplicate class");
    }

    #[test]
    fn exact_values_name_their_class() {
        let class = |v: u32| nearest_class(Rgb::from_u32(v));
        assert_eq!(class(0xfb923c), "orange-400");
        assert_eq!(class(0x3b82f6), "blue-500");
        assert_eq!(class(0x020617), "slate-950");
        assert_eq!(class(0x4c0519), "rose-950");
        assert_eq!(class(0x000000), "black");
        assert_eq!(class(0xffffff), "white");
        // Every distinct value names a class with the same value. (zinc-50 and
        // neutral-50 share #FAFAFA, so compare values, not names.)
        for (entry, _) in palette() {
            let (hit, d) = nearest(entry.rgb);
            assert_eq!(hit.rgb, entry.rgb, "{}", entry.class);
            assert_eq!(d, 0.0);
        }
    }

    #[test]
    fn near_values() {
        let class = |v: u32| nearest_class(Rgb::from_u32(v));
        // A terracotta: between red-400 and orange-500, closest to red-400
        // (ΔE_OK 0.053 vs 0.065, checked with an independent script).
        assert_eq!(class(0xE07A5F), "red-400");
        assert_eq!(class(0xFE0000), "red-500");
        assert_eq!(class(0x3C83F5), "blue-500");
        let (_, d) = nearest(Rgb::from_u32(0xE07A5F));
        assert!(d > 0.0 && d < 0.1, "{d}");
    }

    #[test]
    fn arbitrary_value() {
        assert_eq!(arbitrary(Rgb::from_u32(0xE07A5F)), "[#E07A5F]");
    }
}
