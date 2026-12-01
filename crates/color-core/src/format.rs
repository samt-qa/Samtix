//! Text formats: the built-in formats and the `%Xx` template language for
//! custom ones.
//!
//! Ported from PowerToys `src/common/ManagedCommon/ColorFormatHelper.cs`
//! (`GetStringRepresentation`, `DefaultFormatTypes`,
//! `FormatTypeToStringFormatters`, `GetDefaultFormat`) and
//! `ColorPickerUI/Helpers/ColorRepresentationHelper.cs` (`%Na`).
//!
//! A template is plain text with parameters: `%` + a two-letter parameter +
//! an optional one-letter formatter, e.g. `rgb(%Re, %Gr, %Bl)` or
//! `#%ReX%GrX%BlX`.
//!
//! | Parameter | Meaning | Parameter | Meaning |
//! |---|---|---|---|
//! | `Re` `Gr` `Bl` `Al` | red, green, blue, alpha (byte) | `Cy` `Ma` `Ye` `Bk` | CMYK % |
//! | `Hu` | hue (°) | `Hn` | NCol hue (`R12`) |
//! | `Sl` `Ll` | HSL saturation, lightness % | `Sb` `Br` `Va` | HSB/HSV saturation, brightness % |
//! | `Si` `In` | HSI saturation, intensity % | `Wh` `Bn` | HWB whiteness, blackness % |
//! | `Lc` `Ca` `Cb` | CIELAB L, a, b | `Lo` `Oa` `Ob` | Oklab L, a, b |
//! | `Oc` `Oh` | Oklch chroma, hue | `Xv` `Yv` `Zv` | CIE XYZ × 100 |
//! | `Dr` | decimal `0xRRGGBB` | `Dv` | decimal `0xBBGGRR` |
//! | `Na` | color name (localized, supplied by the caller) | `Tw` | nearest Tailwind class (`orange-400`) |
//! | `Lp` | Oklab L in percent (`62.8`) | | |
//!
//! Formatters for the byte parameters: `b` decimal (default), `h`/`H` one hex
//! digit, `x`/`X` two hex digits, `f` float `0..1` (`0.5`), `F` float without
//! the leading zero (`.5`), `t` float `0..1` with up to three decimals
//! (`0.878`). `Lc`, `Ca`, `Cb` accept `i` (integer). The Oklab/Oklch values
//! (`Lo` `Oa` `Ob` `Oc` `Oh`) accept `t` for three decimals instead of two.

use crate::Rgb;
use crate::{convert, tailwind};

/// One built-in format: its stable name and template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinFormat {
    pub name: &'static str,
    pub template: &'static str,
}

const fn f(name: &'static str, template: &'static str) -> BuiltinFormat {
    BuiltinFormat { name, template }
}

/// Every built-in format, in the default display order.
///
/// Differences from PowerToys, on purpose:
/// - `HEX` is `#RRGGBB` in upper case (PowerToys: `rrggbb`), the form most
///   design tools and CSS expect.
/// - `Decimal` is the RGB integer `0xRRGGBB`; the Win32 `COLORREF` order
///   (PowerToys' "Decimal") is offered as `BGR`.
pub const BUILTIN: &[BuiltinFormat] = &[
    f("HEX", "#%ReX%GrX%BlX"),
    f("RGB", "rgb(%Re, %Gr, %Bl)"),
    f("HSL", "hsl(%Hu, %Sl%, %Ll%)"),
    f("HSV", "hsv(%Hu, %Sb%, %Va%)"),
    f("HSB", "hsb(%Hu, %Sb%, %Br%)"),
    f("HSI", "hsi(%Hu, %Si%, %In%)"),
    f("HWB", "hwb(%Hu, %Wh%, %Bn%)"),
    f("CMYK", "cmyk(%Cy%, %Ma%, %Ye%, %Bk%)"),
    f("CIELAB", "CIELab(%Lc, %Ca, %Cb)"),
    f("CIEXYZ", "XYZ(%Xv, %Yv, %Zv)"),
    f("Oklab", "oklab(%Lo, %Oa, %Ob)"),
    f("Oklch", "oklch(%Lo, %Oc, %Oh)"),
    f("NCol", "%Hn, %Wh%, %Bn%"),
    f("Decimal", "%Dr"),
    f("VEC4", "(%Reff, %Grff, %Blff, 1f)"),
    f("BGR", "%Dv"),
    f("HEX Int", "0xFF%ReX%GrX%BlX"),
    // Developer formats (new in Samtix).
    f("CSS oklch", "oklch(%Lp% %Oct %Oh)"),
    f("Tailwind", "%Tw"),
    f("Tailwind exact", "[#%ReX%GrX%BlX]"),
    f("SwiftUI", "Color(red: %Ret, green: %Grt, blue: %Blt)"),
    // Flutter's `Color(0xAARRGGBB)` is also valid Jetpack Compose (Kotlin)
    // code, so one format serves both.
    f("Flutter / Compose", "Color(0xFF%ReX%GrX%BlX)"),
];

/// Formats enabled out of the box (same three as PowerToys).
pub const DEFAULT_ENABLED: &[&str] = &["HEX", "RGB", "HSL"];

/// The color name placeholder, replaced after all numeric parameters.
pub const NAME_PARAMETER: &str = "%Na";

/// Template of a built-in format.
pub fn builtin_template(name: &str) -> Option<&'static str> {
    BUILTIN.iter().find(|b| b.name == name).map(|b| b.template)
}

/// Default formatter of each parameter (`DefaultFormatTypes`).
fn default_formatter(param: &str) -> Option<char> {
    Some(match param {
        "Re" | "Gr" | "Bl" | "Al" => 'b',
        "Hu" | "Hn" | "Xv" | "Yv" | "Zv" | "Dr" | "Dv" | "Tw" => 'i',
        "Cy" | "Ma" | "Ye" | "Bk" | "Si" | "Sl" | "Sb" | "Br" | "In" | "Ll" | "Va" | "Wh"
        | "Bn" | "Lc" | "Ca" | "Cb" | "Lo" | "Oa" | "Ob" | "Oc" | "Oh" | "Lp" => 'p',
        _ => return None,
    })
}

fn is_formatter(c: char) -> bool {
    matches!(
        c,
        'b' | 'h' | 'H' | 'x' | 'X' | 'f' | 'F' | 'p' | 'i' | 's' | 't'
    )
}

/// `Math.Round(v, digits)` (ties to even) printed like .NET's invariant
/// `double.ToString()`: shortest round-trip form, no trailing zeros. `-0`
/// prints as `0`.
fn num(v: f64, digits: i32) -> String {
    let p = 10f64.powi(digits);
    let r = (v * p).round_ties_even() / p;
    let r = if r == 0.0 { 0.0 } else { r };
    format!("{r}")
}

fn percent(v: f64) -> String {
    num(v * 100.0, 0)
}

/// `0.##` style: up to two decimals, trailing zeros removed.
fn short_float(v: f64, leading_zero: bool) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    match s.strip_prefix("0.") {
        Some(rest) if !leading_zero => format!(".{rest}"),
        _ => s.to_owned(),
    }
}

fn byte(v: u8, fmt: char) -> String {
    match fmt {
        'h' => format!("{:x}", v / 16),
        'H' => format!("{:X}", v / 16),
        'x' => format!("{v:02x}"),
        'X' => format!("{v:02X}"),
        'f' => short_float(f64::from(v) / 255.0, true),
        'F' => short_float(f64::from(v) / 255.0, false),
        't' => num(f64::from(v) / 255.0, 3),
        _ => v.to_string(),
    }
}

/// CIELAB values: integer with `i`, two decimals otherwise.
fn lab_value(v: f64, fmt: char) -> String {
    if fmt == 'i' { num(v, 0) } else { num(v, 2) }
}

fn parameter(c: Rgb, param: &str, fmt: char) -> String {
    // Oklab/Oklch decimals: three with `t`, two otherwise.
    let ok = if fmt == 't' { 3 } else { 2 };
    match param {
        "Re" => byte(c.r, fmt),
        "Gr" => byte(c.g, fmt),
        "Bl" => byte(c.b, fmt),
        "Al" => byte(255, fmt),
        "Cy" => percent(convert::to_cmyk(c).c),
        "Ma" => percent(convert::to_cmyk(c).m),
        "Ye" => percent(convert::to_cmyk(c).y),
        "Bk" => percent(convert::to_cmyk(c).k),
        "Hu" => num(convert::hue(c), 0),
        "Hn" => convert::to_ncol(c).hue,
        "Sb" => percent(convert::to_hsv(c).s),
        "Si" => percent(convert::to_hsi(c).s),
        "Sl" => percent(convert::to_hsl(c).s),
        "Va" | "Br" => percent(convert::to_hsv(c).v),
        "In" => percent(convert::to_hsi(c).i),
        "Ll" => percent(convert::to_hsl(c).l),
        "Lc" => lab_value(convert::to_lab(c).l, fmt),
        "Ca" => lab_value(convert::to_lab(c).a, fmt),
        "Cb" => lab_value(convert::to_lab(c).b, fmt),
        "Lo" => num(convert::to_oklab(c).l, ok),
        "Lp" => num(convert::to_oklab(c).l * 100.0, 2),
        "Oa" => num(convert::to_oklab(c).a, ok),
        "Ob" => num(convert::to_oklab(c).b, ok),
        "Oc" => num(convert::to_oklch(c).c, ok),
        "Oh" => num(convert::to_oklch(c).h, ok),
        "Tw" => tailwind::nearest_class(c).to_owned(),
        "Wh" => percent(convert::to_hwb(c).w),
        "Bn" => percent(convert::to_hwb(c).b),
        "Xv" => num(convert::to_xyz(c).x * 100.0, 4),
        "Yv" => num(convert::to_xyz(c).y * 100.0, 4),
        "Zv" => num(convert::to_xyz(c).z * 100.0, 4),
        "Dr" => c.to_u32().to_string(),
        "Dv" => c.to_bgr_u32().to_string(),
        _ => String::new(),
    }
}

/// Render `template` for `c`. `name` replaces `%Na` (pass `None` to leave
/// it as is, e.g. when names are turned off).
pub fn format_color(c: Rgb, template: &str, name: Option<&str>) -> String {
    let mut s: Vec<char> = template.chars().collect();
    let find = |s: &[char], from: usize| {
        s.get(from..)
            .and_then(|tail| tail.iter().position(|&ch| ch == '%'))
            .map(|i| i + from)
    };
    let mut pos = find(&s, 0);
    while let Some(p) = pos {
        if p + 2 >= s.len() {
            break; // `%` too close to the end to start a parameter
        }
        let param: String = s[p + 1..p + 3].iter().collect();
        if let Some(default) = default_formatter(&param) {
            let (fmt, len) = match s.get(p + 3) {
                Some(&c) if is_formatter(c) => (c, 4),
                _ => (default, 3),
            };
            let value: Vec<char> = parameter(c, &param, fmt).chars().collect();
            s.splice(p..p + len, value);
        }
        pos = find(&s, p + 1);
    }
    let out: String = s.into_iter().collect();
    match name {
        Some(n) if out.contains(NAME_PARAMETER) => out.replace(NAME_PARAMETER, n),
        _ => out,
    }
}

/// Render a built-in format by name (`None` for an unknown name).
pub fn format_builtin(c: Rgb, name: &str) -> Option<String> {
    builtin_template(name).map(|t| format_color(c, t, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(c: Rgb, expected: &[(&str, &str)]) {
        for (name, want) in expected {
            assert_eq!(
                format_builtin(c, name).as_deref(),
                Some(*want),
                "{name} of {c}"
            );
        }
    }

    #[test]
    fn black_every_format() {
        // PowerToys `ColorRepresentationHelperTest` (HEX/Decimal adapted, see BUILTIN).
        all(
            Rgb::BLACK,
            &[
                ("CMYK", "cmyk(0%, 0%, 0%, 100%)"),
                ("HEX", "#000000"),
                ("NCol", "R0, 0%, 100%"),
                ("HSB", "hsb(0, 0%, 0%)"),
                ("HSI", "hsi(0, 0%, 0%)"),
                ("HSL", "hsl(0, 0%, 0%)"),
                ("HSV", "hsv(0, 0%, 0%)"),
                ("HWB", "hwb(0, 0%, 100%)"),
                ("RGB", "rgb(0, 0, 0)"),
                ("CIEXYZ", "XYZ(0, 0, 0)"),
                ("CIELAB", "CIELab(0, 0, 0)"),
                ("Oklab", "oklab(0, 0, 0)"),
                ("Oklch", "oklch(0, 0, 0)"),
                ("VEC4", "(0f, 0f, 0f, 1f)"),
                ("Decimal", "0"),
                ("BGR", "0"),
                ("HEX Int", "0xFF000000"),
            ],
        );
    }

    #[test]
    fn primaries() {
        // PowerToys `ColorFormatConversionTest.GetStringRepresentation_*`.
        all(
            Rgb::new(255, 0, 0),
            &[
                ("CMYK", "cmyk(0%, 100%, 100%, 0%)"),
                ("HEX", "#FF0000"),
                ("RGB", "rgb(255, 0, 0)"),
                ("HSL", "hsl(0, 100%, 50%)"),
                ("HSV", "hsv(0, 100%, 100%)"),
                ("HSB", "hsb(0, 100%, 100%)"),
                ("HSI", "hsi(0, 100%, 33%)"),
                ("HWB", "hwb(0, 0%, 0%)"),
                ("BGR", "255"),
                ("Decimal", "16711680"),
                ("HEX Int", "0xFFFF0000"),
                ("VEC4", "(1f, 0f, 0f, 1f)"),
                ("CIELAB", "CIELab(53.24, 80.09, 67.2)"),
                ("CIEXYZ", "XYZ(41.2391, 21.2639, 1.9331)"),
                ("Oklab", "oklab(0.63, 0.22, 0.13)"),
                ("Oklch", "oklch(0.63, 0.26, 29.23)"),
                ("NCol", "R0, 0%, 0%"),
            ],
        );
        all(
            Rgb::WHITE,
            &[
                ("CMYK", "cmyk(0%, 0%, 0%, 0%)"),
                ("HEX", "#FFFFFF"),
                ("RGB", "rgb(255, 255, 255)"),
                ("HSL", "hsl(0, 0%, 100%)"),
                ("HSV", "hsv(0, 0%, 100%)"),
                ("Decimal", "16777215"),
                ("BGR", "16777215"),
                ("HEX Int", "0xFFFFFFFF"),
                ("VEC4", "(1f, 1f, 1f, 1f)"),
                ("Oklab", "oklab(1, 0, 0)"),
                ("Oklch", "oklch(1, 0, 0)"),
            ],
        );
        all(
            Rgb::new(0, 255, 0),
            &[
                ("CMYK", "cmyk(100%, 0%, 100%, 0%)"),
                ("HEX", "#00FF00"),
                ("RGB", "rgb(0, 255, 0)"),
                ("HSL", "hsl(120, 100%, 50%)"),
                ("HSV", "hsv(120, 100%, 100%)"),
                ("Decimal", "65280"),
                ("BGR", "65280"),
                ("HEX Int", "0xFF00FF00"),
            ],
        );
        all(
            Rgb::new(0, 0, 255),
            &[
                ("CMYK", "cmyk(100%, 100%, 0%, 0%)"),
                ("HEX", "#0000FF"),
                ("RGB", "rgb(0, 0, 255)"),
                ("HSL", "hsl(240, 100%, 50%)"),
                ("HSV", "hsv(240, 100%, 100%)"),
                ("Decimal", "255"),
                ("BGR", "16711680"),
                ("HEX Int", "0xFF0000FF"),
            ],
        );
    }

    #[test]
    fn mid_color_every_format() {
        // #8A1538 (brand primary), values checked by hand and with an independent script.
        all(
            Rgb::new(0x8A, 0x15, 0x38),
            &[
                ("HEX", "#8A1538"),
                ("RGB", "rgb(138, 21, 56)"),
                ("HSL", "hsl(342, 74%, 31%)"),
                ("HSV", "hsv(342, 85%, 54%)"),
                ("HSB", "hsb(342, 85%, 54%)"),
                ("HSI", "hsi(342, 71%, 28%)"),
                ("HWB", "hwb(342, 8%, 46%)"),
                ("CMYK", "cmyk(0%, 85%, 59%, 46%)"),
                ("NCol", "M70, 8%, 46%"),
                ("Decimal", "9049400"),
                ("BGR", "3675530"),
                ("VEC4", "(0.54f, 0.08f, 0.22f, 1f)"),
                ("HEX Int", "0xFF8A1538"),
            ],
        );
    }

    #[test]
    fn lab_spaces_against_references() {
        // Reference values: PowerToys ColorConverterTest (CIELAB, XYZ, Oklab, Oklch).
        let c = Rgb::new(0x54, 0x5A, 0xA7); // "liberty"
        assert_eq!(
            format_builtin(c, "CIELAB").as_deref(),
            Some("CIELab(41.2, 19.32, -42.34)")
        );
        assert_eq!(
            format_builtin(c, "CIEXYZ").as_deref(),
            Some("XYZ(14.2864, 11.9869, 38.1214)")
        );
        assert_eq!(
            format_builtin(c, "Oklab").as_deref(),
            Some("oklab(0.5, 0.02, -0.12)")
        );
        assert_eq!(
            format_builtin(c, "Oklch").as_deref(),
            Some("oklch(0.5, 0.12, 277.7)")
        );
        // Gray: chroma is zero, hue 0, no "-0".
        let g = Rgb::new(0x80, 0x80, 0x80);
        assert_eq!(
            format_builtin(g, "Oklch").as_deref(),
            Some("oklch(0.6, 0, 0)")
        );
        assert_eq!(
            format_builtin(g, "CIELAB").as_deref(),
            Some("CIELab(53.59, 0, 0)")
        );
    }

    #[test]
    fn developer_formats() {
        let c = Rgb::new(0xE0, 0x7A, 0x5F);
        all(
            c,
            &[
                ("SwiftUI", "Color(red: 0.878, green: 0.478, blue: 0.373)"),
                ("Flutter / Compose", "Color(0xFFE07A5F)"),
                ("Tailwind", "red-400"),
                ("Tailwind exact", "[#E07A5F]"),
                ("CSS oklch", "oklch(68.78% 0.133 35.78)"),
            ],
        );
        all(
            Rgb::new(255, 0, 0),
            &[
                ("SwiftUI", "Color(red: 1, green: 0, blue: 0)"),
                // Reference: CSS Color 4 / culori, red = oklch(62.8% 0.2577 29.23).
                ("CSS oklch", "oklch(62.8% 0.258 29.23)"),
                ("Tailwind exact", "[#FF0000]"),
            ],
        );
        all(
            Rgb::BLACK,
            &[
                ("CSS oklch", "oklch(0% 0 0)"),
                ("Tailwind", "black"),
                ("SwiftUI", "Color(red: 0, green: 0, blue: 0)"),
                ("Flutter / Compose", "Color(0xFF000000)"),
            ],
        );
        all(
            Rgb::WHITE,
            &[("CSS oklch", "oklch(100% 0 0)"), ("Tailwind", "white")],
        );
        // Tailwind palette values name their own class.
        all(Rgb::from_u32(0xfb923c), &[("Tailwind", "orange-400")]);
        assert_eq!(format_color(c, "%Lot %Lo", None), "0.688 0.69");
        assert_eq!(format_color(c, "%Rex%Ret", None), "e00.878");
    }

    #[test]
    fn custom_templates() {
        let c = Rgb::new(0xFF, 0x80, 0x0A);
        let t = |tpl: &str| format_color(c, tpl, Some("Orange"));
        assert_eq!(t("rgb(%Re, %Gr, %Bl)"), "rgb(255, 128, 10)");
        assert_eq!(t("%Rex%Grx%Blx"), "ff800a");
        assert_eq!(t("%ReH%GrH%BlH"), "F80");
        assert_eq!(t("%Reh%Grh%Blh"), "f80");
        assert_eq!(t("%Ref %GrF %BlF"), "1 .5 .04");
        assert_eq!(t("%Alx"), "ff");
        assert_eq!(t("%Lci/%Cai/%Cbi"), "67/43/73");
        assert_eq!(t("%Na: %Re"), "Orange: 255");
        assert_eq!(format_color(c, "%Na", None), "%Na");
        // Unknown parameters, trailing and doubled % are left alone.
        assert_eq!(t("100%"), "100%");
        assert_eq!(t("%"), "%");
        assert_eq!(t("%R"), "%R");
        assert_eq!(t("%Zz %Re"), "%Zz 255");
        assert_eq!(t("%%Re"), "%255");
        // A formatter letter that is not valid falls back to the default.
        assert_eq!(t("%Rez"), "255z");
        // Non-ASCII text around parameters is preserved.
        assert_eq!(t("أحمر=%Re، أخضر=%Gr"), "أحمر=255، أخضر=128");
        // Parameter at the very end, with and without a formatter.
        assert_eq!(t("x%Bl"), "x10");
        assert_eq!(t("x%BlX"), "x0A");
    }

    #[test]
    fn every_builtin_renders_without_leftover_parameters() {
        for f in BUILTIN {
            for v in [0u32, 0xFFFFFF, 0x123456, 0x8A1538, 0x808080] {
                let s = format_color(Rgb::from_u32(v), f.template, None);
                assert!(!s.is_empty(), "{}", f.name);
                // `%` may only remain as a literal percent sign.
                for (i, _) in s.match_indices('%') {
                    let next = s[i + 1..].chars().next();
                    assert!(
                        next.is_none_or(|n| !n.is_ascii_alphabetic()),
                        "{}: {s}",
                        f.name
                    );
                }
            }
        }
        assert!(
            DEFAULT_ENABLED
                .iter()
                .all(|n| builtin_template(n).is_some())
        );
    }
}
