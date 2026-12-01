//! Arabic text normalization for file names (not in PowerRename). The
//! character rules live in `samtix-text-core`, shared with the Text Tools.

use samtix_text_core::arabic::{DigitStyle, LetterOptions, convert_digit, normalize_letter};
pub use samtix_text_core::arabic::{TATWEEL, is_tashkeel};

use crate::options::{ArabicOptions, Digits};

/// Apply the selected Arabic options to `s`.
pub fn normalize(s: &str, o: &ArabicOptions) -> String {
    if !o.is_active() {
        return s.to_owned();
    }
    let letters = LetterOptions {
        hamza: o.normalize_hamza,
        taa_marbuta: o.taa_marbuta,
        alef_maqsura: o.alef_maqsura,
    };
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if o.strip_tashkeel && is_tashkeel(c) {
            continue;
        }
        if o.strip_tatweel && c == TATWEEL {
            continue;
        }
        let c = normalize_letter(c, letters);
        out.push(match o.digits {
            Digits::Keep => c,
            Digits::Western => convert_digit(c, DigitStyle::Latin),
            Digits::ArabicIndic => convert_digit(c, DigitStyle::ArabicIndic),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts() -> ArabicOptions {
        ArabicOptions::default()
    }

    #[test]
    fn inactive_is_identity() {
        let s = "مُحَمَّد أحمد ٣";
        assert_eq!(normalize(s, &opts()), s);
    }

    #[test]
    fn strips_tashkeel() {
        let o = ArabicOptions {
            strip_tashkeel: true,
            ..opts()
        };
        assert_eq!(normalize("مُحَمَّدٌ", &o), "محمد");
        assert_eq!(normalize("الرَّحْمٰنِ", &o), "الرحمن");
        // Tatweel is separate.
        assert_eq!(normalize("كتـــاب", &o), "كتـــاب");
        let o = ArabicOptions {
            strip_tatweel: true,
            ..opts()
        };
        assert_eq!(normalize("كتـــاب", &o), "كتاب");
    }

    #[test]
    fn hamza_taa_alef() {
        let o = ArabicOptions {
            normalize_hamza: true,
            ..opts()
        };
        assert_eq!(
            normalize("أحمد إبراهيم آمنة ٱلله", &o),
            "احمد ابراهيم امنة الله"
        );
        // Hamza on waw/yaa and a lone hamza are left alone.
        assert_eq!(normalize("مؤمن قائد ماء", &o), "مؤمن قائد ماء");
        let o = ArabicOptions {
            taa_marbuta: true,
            alef_maqsura: true,
            ..opts()
        };
        assert_eq!(normalize("مدرسة مستشفى", &o), "مدرسه مستشفي");
    }

    #[test]
    fn digits_both_ways() {
        let w = ArabicOptions {
            digits: Digits::Western,
            ..opts()
        };
        assert_eq!(normalize("صورة ٠١٢٣٤٥٦٧٨٩", &w), "صورة 0123456789");
        assert_eq!(normalize("۱۲۳", &w), "123");
        let a = ArabicOptions {
            digits: Digits::ArabicIndic,
            ..opts()
        };
        assert_eq!(normalize("IMG_0123456789.jpg", &a), "IMG_٠١٢٣٤٥٦٧٨٩.jpg");
        assert_eq!(normalize("۴", &a), "٤");
        // Round trip.
        assert_eq!(normalize(&normalize("2026-12-01", &a), &w), "2026-12-01");
    }

    #[test]
    fn everything_together() {
        let o = ArabicOptions {
            strip_tashkeel: true,
            strip_tatweel: true,
            normalize_hamza: true,
            taa_marbuta: true,
            alef_maqsura: true,
            digits: Digits::Western,
        };
        assert_eq!(normalize("إِجـازَةٌ ٢٠٢٦ عَلَى", &o), "اجازه 2026 علي");
    }
}
