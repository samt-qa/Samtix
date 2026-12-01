//! The text actions of the Text Tools menu.

use crate::arabic::{self, DigitStyle, LetterOptions};
use crate::{case, translit};

/// One action of the menu. The order of [`Transform::ALL`] is the menu order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Transform {
    RemoveTashkeel,
    RemoveTatweel,
    NormalizeLetters,
    DigitsArabic,
    DigitsLatin,
    Transliterate,
    Upper,
    Lower,
    Title,
    Sentence,
    TrimSpaces,
    RemoveEmptyLines,
}

impl Transform {
    pub const ALL: [Transform; 12] = [
        Transform::RemoveTashkeel,
        Transform::RemoveTatweel,
        Transform::NormalizeLetters,
        Transform::DigitsArabic,
        Transform::DigitsLatin,
        Transform::Transliterate,
        Transform::Upper,
        Transform::Lower,
        Transform::Title,
        Transform::Sentence,
        Transform::TrimSpaces,
        Transform::RemoveEmptyLines,
    ];

    /// Stable id: settings key `action_<id>` and message `tt-action-<id>`.
    pub const fn id(self) -> &'static str {
        match self {
            Transform::RemoveTashkeel => "remove_tashkeel",
            Transform::RemoveTatweel => "remove_tatweel",
            Transform::NormalizeLetters => "normalize_letters",
            Transform::DigitsArabic => "digits_arabic",
            Transform::DigitsLatin => "digits_latin",
            Transform::Transliterate => "transliterate",
            Transform::Upper => "upper",
            Transform::Lower => "lower",
            Transform::Title => "title",
            Transform::Sentence => "sentence",
            Transform::TrimSpaces => "trim_spaces",
            Transform::RemoveEmptyLines => "remove_empty_lines",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id() == id)
    }

    /// Arabic actions come first in the menu, then a separator, then the rest.
    pub const fn is_arabic(self) -> bool {
        matches!(
            self,
            Transform::RemoveTashkeel
                | Transform::RemoveTatweel
                | Transform::NormalizeLetters
                | Transform::DigitsArabic
                | Transform::DigitsLatin
                | Transform::Transliterate
        )
    }

    pub fn apply(self, text: &str, letters: LetterOptions) -> String {
        match self {
            Transform::RemoveTashkeel => arabic::strip_tashkeel(text),
            Transform::RemoveTatweel => arabic::strip_tatweel(text),
            Transform::NormalizeLetters => arabic::normalize_letters(text, letters),
            Transform::DigitsArabic => arabic::convert_digits(text, DigitStyle::ArabicIndic),
            Transform::DigitsLatin => arabic::convert_digits(text, DigitStyle::Latin),
            Transform::Transliterate => translit::to_latin(text),
            Transform::Upper => case::upper(text),
            Transform::Lower => case::lower(text),
            Transform::Title => case::title_lines(text),
            Transform::Sentence => case::sentences(text),
            Transform::TrimSpaces => trim_spaces(text),
            Transform::RemoveEmptyLines => remove_empty_lines(text),
        }
    }
}

/// Split into `(line, line ending)` pairs, keeping `\r\n`, `\n` or nothing.
fn lines(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.split_inclusive('\n').map(|l| {
        if let Some(body) = l.strip_suffix("\r\n") {
            (body, "\r\n")
        } else if let Some(body) = l.strip_suffix('\n') {
            (body, "\n")
        } else {
            (l, "")
        }
    })
}

/// Trim every line and collapse runs of spaces and tabs inside it to one
/// space. Line breaks are kept.
pub fn trim_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (line, end) in lines(text) {
        let mut first = true;
        for word in line.split([' ', '\t', '\u{00A0}', '\u{3000}']) {
            if word.is_empty() {
                continue;
            }
            if !first {
                out.push(' ');
            }
            out.push_str(word.trim());
            first = false;
        }
        out.push_str(end);
    }
    out
}

/// Remove lines that are empty or only whitespace.
pub fn remove_empty_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (line, end) in lines(text) {
        if !line.trim().is_empty() {
            out.push_str(line);
            out.push_str(end);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(t: Transform, s: &str) -> String {
        t.apply(s, LetterOptions::ALL)
    }

    #[test]
    fn ids_round_trip() {
        for t in Transform::ALL {
            assert_eq!(Transform::from_id(t.id()), Some(t));
        }
        assert_eq!(Transform::from_id("nope"), None);
    }

    #[test]
    fn arabic_actions() {
        assert_eq!(apply(Transform::RemoveTashkeel, "مُحَمَّدٌ"), "محمد");
        assert_eq!(apply(Transform::RemoveTatweel, "كتـــاب"), "كتاب");
        assert_eq!(
            apply(Transform::NormalizeLetters, "إلى مدرسة أحمد"),
            "الي مدرسه احمد"
        );
        let only_hamza = LetterOptions {
            hamza: true,
            ..LetterOptions::default()
        };
        assert_eq!(
            Transform::NormalizeLetters.apply("إلى مدرسة", only_hamza),
            "الى مدرسة"
        );
        assert_eq!(apply(Transform::DigitsArabic, "Room 12"), "Room ١٢");
        assert_eq!(apply(Transform::DigitsLatin, "غرفة ١٢"), "غرفة 12");
        assert_eq!(apply(Transform::Transliterate, "مُحَمَّد"), "muhammad");
    }

    #[test]
    fn case_actions() {
        assert_eq!(apply(Transform::Upper, "abc"), "ABC");
        assert_eq!(apply(Transform::Lower, "ABC"), "abc");
        assert_eq!(apply(Transform::Title, "war and peace"), "War and Peace");
        assert_eq!(apply(Transform::Sentence, "HI. BYE"), "Hi. Bye");
    }

    #[test]
    fn spaces() {
        assert_eq!(
            trim_spaces("  hello    world \t!\r\n\t a  b  \nlast  "),
            "hello world !\r\na b\nlast"
        );
        assert_eq!(trim_spaces(""), "");
        assert_eq!(trim_spaces("مرحبا   بك"), "مرحبا بك");
    }

    #[test]
    fn empty_lines() {
        assert_eq!(remove_empty_lines("a\n\n  \nb\n"), "a\nb\n");
        assert_eq!(remove_empty_lines("a\r\n\r\nb"), "a\r\nb");
        assert_eq!(remove_empty_lines("a\n\n\n"), "a\n");
        assert_eq!(remove_empty_lines("\n\n"), "");
        assert_eq!(remove_empty_lines("a\nb"), "a\nb");
    }
}
