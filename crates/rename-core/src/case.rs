//! Case transforms, ported from PowerRename `lib/Helpers.cpp`
//! (`GetTransformedFileName`): words are split on whitespace and punctuation,
//! an apostrophe inside a word does not start a new one (`don't` → `Don't`),
//! Title Case keeps short words lowercase unless first or last.

use crate::arabic::is_tashkeel;
use crate::options::TextCase;

const TITLE_EXCEPTIONS: &[&str] = &[
    "a", "an", "to", "the", "at", "by", "for", "in", "of", "on", "up", "and", "as", "but", "or",
    "nor",
];

fn is_space(c: char) -> bool {
    c.is_whitespace()
}

/// Punctuation and symbols. Combining marks (Arabic harakat, Latin accents)
/// belong to the word they sit on.
fn is_punct(c: char) -> bool {
    !c.is_alphanumeric()
        && !c.is_whitespace()
        && !is_tashkeel(c)
        && !matches!(c, '\u{0300}'..='\u{036F}')
}

fn push_upper(out: &mut String, c: char) {
    out.extend(c.to_uppercase());
}

fn push_lower(out: &mut String, c: char) {
    out.extend(c.to_lowercase());
}

/// Transform a name *stem* (no extension) for Title / Capitalize / Sentence.
fn words(stem: &str, title: bool) -> String {
    let chars: Vec<char> = stem.chars().collect();
    let mut len = chars.len();
    while len > 0 && (is_space(chars[len - 1]) || is_punct(chars[len - 1])) {
        len -= 1;
    }
    let contraction_ok = |i: usize| {
        i == 0 || chars[i - 1] != '\'' || i == 1 || is_punct(chars[i - 2]) || is_space(chars[i - 2])
    };
    let mut out = String::with_capacity(stem.len());
    let mut first_word = true;
    for i in 0..len {
        let c = chars[i];
        let word_start =
            i == 0 || is_space(chars[i - 1]) || (is_punct(chars[i - 1]) && contraction_ok(i));
        if !word_start {
            push_lower(&mut out, c);
            continue;
        }
        if is_space(c) || is_punct(c) {
            out.push(c);
            continue;
        }
        if !title {
            push_upper(&mut out, c);
            continue;
        }
        let mut end = i;
        while end < len && !is_space(chars[end]) && !is_punct(chars[end]) {
            end += 1;
        }
        let word: String = chars[i..end]
            .iter()
            .flat_map(|c| c.to_lowercase())
            .collect();
        if first_word || end == len || !TITLE_EXCEPTIONS.contains(&word.as_str()) {
            push_upper(&mut out, c);
            first_word = false;
        } else {
            push_lower(&mut out, c);
        }
    }
    out.extend(&chars[len..]);
    out
}

fn sentence(stem: &str) -> String {
    let mut out = String::with_capacity(stem.len());
    let mut seen_letter = false;
    for c in stem.chars() {
        if !seen_letter && c.is_alphabetic() {
            push_upper(&mut out, c);
            seen_letter = true;
        } else {
            push_lower(&mut out, c);
        }
    }
    out
}

/// Apply `case` to a whole string (Upper/Lower) or a stem (word-based modes).
pub fn transform(s: &str, case: TextCase) -> String {
    match case {
        TextCase::None => s.to_owned(),
        TextCase::Upper => s.to_uppercase(),
        TextCase::Lower => s.to_lowercase(),
        TextCase::Title => words(s, true),
        TextCase::Capitalize => words(s, false),
        TextCase::Sentence => sentence(s),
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
