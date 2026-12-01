//! Case transforms, ported from PowerRename `lib/Helpers.cpp`
//! (`GetTransformedFileName`). The implementation lives in
//! `samtix_text_core::case`, shared with the Text Tools menu.

use samtix_text_core::case;

use crate::options::TextCase;

/// Apply `case` to a whole string (Upper/Lower) or a stem (word-based modes).
pub fn transform(s: &str, case: TextCase) -> String {
    match case {
        TextCase::None => s.to_owned(),
        TextCase::Upper => case::upper(s),
        TextCase::Lower => case::lower(s),
        TextCase::Title => case::title(s),
        TextCase::Capitalize => case::capitalize(s),
        TextCase::Sentence => case::first_letter(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upper_lower() {
        assert_eq!(transform("Hello World", TextCase::Upper), "HELLO WORLD");
        assert_eq!(transform("Hello World", TextCase::Lower), "hello world");
        assert_eq!(transform("straße", TextCase::Upper), "STRASSE");
        assert_eq!(transform("كتاب Book", TextCase::Upper), "كتاب BOOK");
    }

    #[test]
    fn title_case() {
        assert_eq!(
            transform("the lord of the rings", TextCase::Title),
            "The Lord of the Rings"
        );
        assert_eq!(transform("WHAT IS UP", TextCase::Title), "What Is Up");
        assert_eq!(transform("don't stop", TextCase::Title), "Don't Stop");
        assert_eq!(transform("rock-and-roll", TextCase::Title), "Rock-and-Roll");
        // Trailing punctuation is kept as is.
        assert_eq!(
            transform("a tale of two cities!!", TextCase::Title),
            "A Tale of Two Cities!!"
        );
    }

    #[test]
    fn capitalize_and_sentence() {
        assert_eq!(
            transform("the lord OF the rings", TextCase::Capitalize),
            "The Lord Of The Rings"
        );
        assert_eq!(
            transform("my_holiday photo", TextCase::Capitalize),
            "My_Holiday Photo"
        );
        assert_eq!(
            transform("  hello WORLD", TextCase::Sentence),
            "  Hello world"
        );
        assert_eq!(transform("2026 report", TextCase::Sentence), "2026 Report");
    }

    #[test]
    fn arabic_is_untouched_by_word_modes() {
        assert_eq!(transform("مُحَمَّد علي", TextCase::Title), "مُحَمَّد علي");
        assert_eq!(
            transform("تقرير report", TextCase::Capitalize),
            "تقرير Report"
        );
    }
}
