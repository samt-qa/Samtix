//! Arabic character transforms: tashkeel and tatweel removal, letter
//! normalization and digit conversion. Moved here from the Bulk Rename engine
//! (`samtix-rename-core`), which now builds its file-name options on these.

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

/// The tatweel / kashida stretch character `ـ`.
pub const TATWEEL: char = '\u{0640}';

/// Which digits to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DigitStyle {
    /// `0123456789`
    Latin,
    /// `٠١٢٣٤٥٦٧٨٩`
    ArabicIndic,
}

/// Convert one digit (Latin, Arabic-Indic or Eastern/Persian); other
/// characters pass through.
pub fn convert_digit(c: char, to: DigitStyle) -> char {
    match to {
        DigitStyle::Latin => match c {
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            _ => c,
        },
        DigitStyle::ArabicIndic => match c {
            '0'..='9' => char::from_u32(0x0660 + (c as u32 - '0' as u32)).unwrap_or(c),
            '\u{06F0}'..='\u{06F9}' => char::from_u32(c as u32 - 0x06F0 + 0x0660).unwrap_or(c),
            _ => c,
        },
    }
}

/// Which letters [`normalize_letter`] unifies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LetterOptions {
    /// `أ إ آ ٱ` → `ا`
    pub hamza: bool,
    /// `ة` → `ه`
    pub taa_marbuta: bool,
    /// `ى` → `ي`
    pub alef_maqsura: bool,
}

impl LetterOptions {
    pub const ALL: Self = Self {
        hamza: true,
        taa_marbuta: true,
        alef_maqsura: true,
    };

    pub fn is_active(&self) -> bool {
        self.hamza || self.taa_marbuta || self.alef_maqsura
    }
}

/// Normalize one letter; hamza on waw/yaa and the lone hamza are kept.
pub fn normalize_letter(c: char, o: LetterOptions) -> char {
    match c {
        'أ' | 'إ' | 'آ' | 'ٱ' if o.hamza => 'ا',
        'ة' if o.taa_marbuta => 'ه',
        'ى' if o.alef_maqsura => 'ي',
        _ => c,
    }
}

pub fn strip_tashkeel(s: &str) -> String {
    s.chars().filter(|&c| !is_tashkeel(c)).collect()
}

pub fn strip_tatweel(s: &str) -> String {
    s.chars().filter(|&c| c != TATWEEL).collect()
}

pub fn normalize_letters(s: &str, o: LetterOptions) -> String {
    s.chars().map(|c| normalize_letter(c, o)).collect()
}

pub fn convert_digits(s: &str, to: DigitStyle) -> String {
    s.chars().map(|c| convert_digit(c, to)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tashkeel_and_tatweel() {
        assert_eq!(strip_tashkeel("مُحَمَّدٌ"), "محمد");
        assert_eq!(strip_tashkeel("الرَّحْمٰنِ"), "الرحمن");
        assert_eq!(strip_tashkeel("كتـــاب"), "كتـــاب");
        assert_eq!(strip_tatweel("كتـــاب"), "كتاب");
        assert_eq!(strip_tatweel("مُـحَـمَّد"), "مُحَمَّد");
    }

    #[test]
    fn letters() {
        assert_eq!(
            normalize_letters("أحمد إبراهيم آمنة ٱلله مستشفى", LetterOptions::ALL),
            "احمد ابراهيم امنه الله مستشفي"
        );
        assert_eq!(
            normalize_letters("مؤمن قائد ماء", LetterOptions::ALL),
            "مؤمن قائد ماء"
        );
        let only_hamza = LetterOptions {
            hamza: true,
            ..LetterOptions::default()
        };
        assert_eq!(normalize_letters("أسامة على", only_hamza), "اسامة على");
        assert!(!LetterOptions::default().is_active());
    }

    #[test]
    fn digits() {
        assert_eq!(
            convert_digits("2026-12-01", DigitStyle::ArabicIndic),
            "٢٠٢٦-١٢-٠١"
        );
        assert_eq!(
            convert_digits("٠١٢٣٤٥٦٧٨٩ ۱۲۳", DigitStyle::Latin),
            "0123456789 123"
        );
        assert_eq!(convert_digits("۴", DigitStyle::ArabicIndic), "٤");
        assert_eq!(
            convert_digits(
                &convert_digits("Tel 123", DigitStyle::ArabicIndic),
                DigitStyle::Latin
            ),
            "Tel 123"
        );
    }
}
