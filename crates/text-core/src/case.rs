//! Case transforms, ported from PowerRename `lib/Helpers.cpp`
//! (`GetTransformedFileName`): words are split on whitespace and punctuation,
//! an apostrophe inside a word does not start a new one (`don't` → `Don't`),
//! Title Case keeps short words lowercase unless first or last.
//!
//! Moved here from `samtix-rename-core` so the Text Tools menu and Bulk
//! Rename share one implementation. [`sentences`] is new: it works on running
//! text with several sentences, where PowerRename's sentence case
//! ([`first_letter`]) only capitalizes the first letter of a file name.

use crate::arabic::is_tashkeel;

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

pub fn upper(s: &str) -> String {
    s.to_uppercase()
}

pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

/// Title Case (`title = true`) or Every Word Capitalized.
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

/// Title Case: small words (`a`, `of`, `the`...) stay lowercase unless first
/// or last.
pub fn title(s: &str) -> String {
    words(s, true)
}

/// Every Word Capitalized.
pub fn capitalize(s: &str) -> String {
    words(s, false)
}

/// Title Case applied to each line on its own, keeping the line breaks.
pub fn title_lines(s: &str) -> String {
    s.split_inclusive('\n').map(title).collect()
}

/// First letter capitalized, the rest lowercase (file names).
pub fn first_letter(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut seen_letter = false;
    for c in s.chars() {
        if !seen_letter && c.is_alphabetic() {
            push_upper(&mut out, c);
            seen_letter = true;
        } else {
            push_lower(&mut out, c);
        }
    }
    out
}

/// Sentence case for running text: everything lowercase except the first
/// letter of each sentence. A sentence starts at the beginning, after `.`,
/// `!`, `?` (or `؟`) followed by whitespace, and after an empty line.
pub fn sentences(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut capitalize_next = true;
    let mut after_end_mark = false;
    let mut newlines = 0;
    for c in s.chars() {
        if c.is_alphabetic() {
            if capitalize_next || newlines >= 2 {
                push_upper(&mut out, c);
            } else {
                push_lower(&mut out, c);
            }
            capitalize_next = false;
            after_end_mark = false;
            newlines = 0;
            continue;
        }
        out.push(c);
        if matches!(c, '.' | '!' | '?' | '؟' | '…') {
            after_end_mark = true;
        } else if c.is_whitespace() {
            if after_end_mark {
                capitalize_next = true;
            }
            if c == '\n' {
                newlines += 1;
            }
        } else if !matches!(c, '"' | '\'' | ')' | '»' | '”' | '’') {
            after_end_mark = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upper_lower() {
        assert_eq!(upper("Hello World"), "HELLO WORLD");
        assert_eq!(lower("Hello World"), "hello world");
        assert_eq!(upper("straße"), "STRASSE");
        assert_eq!(upper("كتاب Book"), "كتاب BOOK");
    }

    #[test]
    fn title_case() {
        assert_eq!(title("the lord of the rings"), "The Lord of the Rings");
        assert_eq!(title("WHAT IS UP"), "What Is Up");
        assert_eq!(title("don't stop"), "Don't Stop");
        assert_eq!(title("rock-and-roll"), "Rock-and-Roll");
        assert_eq!(title("a tale of two cities!!"), "A Tale of Two Cities!!");
        assert_eq!(
            title_lines("the end of it\r\na story of love\n"),
            "The End of It\r\nA Story of Love\n"
        );
    }

    #[test]
    fn capitalize_and_first_letter() {
        assert_eq!(capitalize("the lord OF the rings"), "The Lord Of The Rings");
        assert_eq!(capitalize("my_holiday photo"), "My_Holiday Photo");
        assert_eq!(first_letter("  hello WORLD"), "  Hello world");
        assert_eq!(first_letter("2026 report"), "2026 Report");
    }

    #[test]
    fn sentence_case_text() {
        assert_eq!(
            sentences("HELLO THERE. HOW ARE YOU? fine! ok"),
            "Hello there. How are you? Fine! Ok"
        );
        assert_eq!(sentences("version 1.5 is OUT"), "Version 1.5 is out");
        assert_eq!(
            sentences("first line\nSECOND LINE"),
            "First line\nsecond line"
        );
        assert_eq!(
            sentences("para one\r\n\r\nPARA TWO"),
            "Para one\r\n\r\nPara two"
        );
        assert_eq!(
            sentences("he said \"STOP.\" then LEFT"),
            "He said \"stop.\" Then left"
        );
    }

    #[test]
    fn arabic_is_untouched_by_word_modes() {
        assert_eq!(title("مُحَمَّد علي"), "مُحَمَّد علي");
        assert_eq!(capitalize("تقرير report"), "تقرير Report");
        assert_eq!(sentences("مرحبا. hello"), "مرحبا. Hello");
    }
}
