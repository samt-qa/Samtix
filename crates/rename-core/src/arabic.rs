//! Arabic text normalization for file names (not in PowerRename).

use crate::options::{ArabicOptions, Digits};

/// Harakat, tanween, shadda, sukun, the superscript alef and the Quranic
/// annotation marks.
pub fn is_tashkeel(c: char) -> bool {
    matches!(c,
        '\u{0610}'..='\u{061A}'
        | '\u{064B}'..='\u{065F}'
        | '\u{0670}'
        | '\u{06D6}'..='\u{06DC}'
        | '\u{06DF}'..='\u{06E4}'
        | '\u{06E7}'..='\u{06E8}'
        | '\u{06EA}'..='\u{06ED}')
}

pub const TATWEEL: char = '\u{0640}';

/// Convert one digit; other characters pass through.
fn convert_digit(c: char, to: Digits) -> char {
    match to {
        Digits::Keep => c,
        Digits::Western => match c {
            // Arabic-Indic ٠..٩ and Eastern (Persian/Urdu) ۰..۹.
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            _ => c,
        },
        Digits::ArabicIndic => match c {
            '0'..='9' => char::from_u32(0x0660 + (c as u32 - '0' as u32)).unwrap_or(c),
            '\u{06F0}'..='\u{06F9}' => char::from_u32(c as u32 - 0x06F0 + 0x0660).unwrap_or(c),
            _ => c,
        },
    }
}

/// Apply the selected Arabic options to `s`.
pub fn normalize(s: &str, o: &ArabicOptions) -> String {
    if !o.is_active() {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if o.strip_tashkeel && is_tashkeel(c) {
            continue;
        }
        if o.strip_tatweel && c == TATWEEL {
            continue;
        }
        let c = match c {
            'أ' | 'إ' | 'آ' | 'ٱ' if o.normalize_hamza => 'ا',
            'ة' if o.taa_marbuta => 'ه',
            'ى' if o.alef_maqsura => 'ي',
            _ => convert_digit(c, o.digits),
        };
        out.push(c);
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
