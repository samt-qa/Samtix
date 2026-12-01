//! The text actions of the Text Tools menu.

use crate::arabic::{self, DigitStyle, LetterOptions};
use crate::dev::{self, DevError};
use crate::lines::{self, Counts};
use crate::{case, translit};

/// Menu group of an action (a submenu or a section between separators).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    Arabic,
    Case,
    Lines,
    Developer,
    /// Actions that show something instead of changing the text.
    Info,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::Arabic,
        Group::Case,
        Group::Lines,
        Group::Developer,
        Group::Info,
    ];

    /// Stable id: message `tt-group-<id>`.
    pub const fn id(self) -> &'static str {
        match self {
            Group::Arabic => "arabic",
            Group::Case => "case",
            Group::Lines => "lines",
            Group::Developer => "developer",
            Group::Info => "info",
        }
    }
}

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
    SortAsc,
    SortDesc,
    RemoveDuplicateLines,
    ReverseLines,
    JoinLines,
    UnwrapParagraphs,
    Base64Encode,
    Base64Decode,
    UrlEncode,
    UrlDecode,
    JsonPretty,
    JsonMinify,
    EscapeQuotes,
    UnescapeQuotes,
    Counts,
}

/// What an action produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Replace the selection with this text.
    Replace(String),
    /// Show these counts; the selection stays as it is.
    Counts(Counts),
    /// The text is not valid input for the action; leave it unchanged.
    Error(DevError),
}

impl Transform {
    pub const ALL: [Transform; 27] = [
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
        Transform::SortAsc,
        Transform::SortDesc,
        Transform::RemoveDuplicateLines,
        Transform::ReverseLines,
        Transform::JoinLines,
        Transform::UnwrapParagraphs,
        Transform::Base64Encode,
        Transform::Base64Decode,
        Transform::UrlEncode,
        Transform::UrlDecode,
        Transform::JsonPretty,
        Transform::JsonMinify,
        Transform::EscapeQuotes,
        Transform::UnescapeQuotes,
        Transform::Counts,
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
            Transform::SortAsc => "sort_asc",
            Transform::SortDesc => "sort_desc",
            Transform::RemoveDuplicateLines => "remove_duplicate_lines",
            Transform::ReverseLines => "reverse_lines",
            Transform::JoinLines => "join_lines",
            Transform::UnwrapParagraphs => "unwrap_paragraphs",
            Transform::Base64Encode => "base64_encode",
            Transform::Base64Decode => "base64_decode",
            Transform::UrlEncode => "url_encode",
            Transform::UrlDecode => "url_decode",
            Transform::JsonPretty => "json_pretty",
            Transform::JsonMinify => "json_minify",
            Transform::EscapeQuotes => "escape_quotes",
            Transform::UnescapeQuotes => "unescape_quotes",
            Transform::Counts => "counts",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.id() == id)
    }

    pub const fn group(self) -> Group {
        use Transform::*;
        match self {
            RemoveTashkeel | RemoveTatweel | NormalizeLetters | DigitsArabic | DigitsLatin
            | Transliterate => Group::Arabic,
            Upper | Lower | Title | Sentence => Group::Case,
            TrimSpaces | RemoveEmptyLines | SortAsc | SortDesc | RemoveDuplicateLines
            | ReverseLines | JoinLines | UnwrapParagraphs => Group::Lines,
            Base64Encode | Base64Decode | UrlEncode | UrlDecode | JsonPretty | JsonMinify
            | EscapeQuotes | UnescapeQuotes => Group::Developer,
            Counts => Group::Info,
        }
    }

    /// Switched on in a fresh install: everything but the developer tools.
    pub const fn default_on(self) -> bool {
        !matches!(self.group(), Group::Developer)
    }

    /// Run the action on `text`.
    pub fn run(self, text: &str, letters: LetterOptions) -> Outcome {
        let replaced = |r: Result<String, DevError>| match r {
            Ok(s) => Outcome::Replace(s),
            Err(e) => Outcome::Error(e),
        };
        match self {
            Transform::Counts => Outcome::Counts(lines::counts(text)),
            Transform::Base64Decode => replaced(dev::base64_decode(text)),
            Transform::UrlDecode => replaced(dev::url_decode(text)),
            Transform::JsonPretty => replaced(dev::json_pretty(text)),
            Transform::JsonMinify => replaced(dev::json_minify(text)),
            other => Outcome::Replace(other.apply(text, letters)),
        }
    }

    /// The new text for actions that always succeed; the others return the
    /// text unchanged when it is not valid input (see [`Transform::run`]).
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
            Transform::TrimSpaces => lines::trim_spaces(text),
            Transform::RemoveEmptyLines => lines::remove_empty_lines(text),
            Transform::SortAsc => lines::sort(text, false),
            Transform::SortDesc => lines::sort(text, true),
            Transform::RemoveDuplicateLines => lines::remove_duplicates(text),
            Transform::ReverseLines => lines::reverse(text),
            Transform::JoinLines => lines::join(text),
            Transform::UnwrapParagraphs => lines::unwrap_paragraphs(text),
            Transform::Base64Encode => dev::base64_encode(text),
            Transform::UrlEncode => dev::url_encode(text),
            Transform::EscapeQuotes => dev::escape_quotes(text),
            Transform::UnescapeQuotes => dev::unescape_quotes(text),
            Transform::Base64Decode
            | Transform::UrlDecode
            | Transform::JsonPretty
            | Transform::JsonMinify => match self.run(text, letters) {
                Outcome::Replace(s) => s,
                _ => text.to_owned(),
            },
            Transform::Counts => text.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(t: Transform, s: &str) -> String {
        t.apply(s, LetterOptions::ALL)
    }

    #[test]
    fn ids_round_trip_and_groups() {
        for t in Transform::ALL {
            assert_eq!(Transform::from_id(t.id()), Some(t));
        }
        assert_eq!(Transform::from_id("nope"), None);
        // ALL is ordered by group, so each group is one block in the menu.
        let groups: Vec<Group> = Transform::ALL.iter().map(|t| t.group()).collect();
        let mut seen = Vec::new();
        for g in groups {
            if seen.last() != Some(&g) {
                assert!(!seen.contains(&g), "{g:?} is split");
                seen.push(g);
            }
        }
        assert_eq!(seen, Group::ALL);
        assert!(!Transform::JsonPretty.default_on());
        assert!(Transform::SortAsc.default_on() && Transform::Counts.default_on());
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
    fn case_and_line_actions() {
        assert_eq!(apply(Transform::Upper, "abc"), "ABC");
        assert_eq!(apply(Transform::Lower, "ABC"), "abc");
        assert_eq!(apply(Transform::Title, "war and peace"), "War and Peace");
        assert_eq!(apply(Transform::Sentence, "HI. BYE"), "Hi. Bye");
        assert_eq!(apply(Transform::SortDesc, "a\nc\nb"), "c\nb\na");
        assert_eq!(apply(Transform::JoinLines, "a\nb"), "a b");
    }

    #[test]
    fn outcomes() {
        let l = LetterOptions::ALL;
        assert_eq!(
            Transform::JsonMinify.run("{ \"a\": 1 }", l),
            Outcome::Replace("{\"a\":1}".into())
        );
        assert_eq!(
            Transform::JsonPretty.run("{bad", l),
            Outcome::Error(DevError::InvalidJson)
        );
        assert_eq!(apply(Transform::JsonPretty, "{bad"), "{bad");
        assert!(matches!(
            Transform::Counts.run("a b", l),
            Outcome::Counts(Counts { words: 2, .. })
        ));
        assert_eq!(
            Transform::Base64Encode.run("hi", l),
            Outcome::Replace("aGk=".into())
        );
    }
}
