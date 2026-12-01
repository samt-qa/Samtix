//! Line-based transforms: spaces, empty lines, sorting, duplicates, order,
//! joining. Line endings (`\r\n` or `\n`) are kept as the text had them.

use std::cmp::Ordering;
use std::collections::HashSet;

/// Split into `(line, line ending)` pairs, keeping `\r\n`, `\n` or nothing.
pub fn split(text: &str) -> impl Iterator<Item = (&str, &str)> {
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

/// The line ending the text uses (`\r\n` wins when present).
fn ending(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Reassemble `lines` with `text`'s line ending, keeping a final line break
/// if `text` had one.
fn rejoin(text: &str, lines: &[&str]) -> String {
    let eol = ending(text);
    let mut out = lines.join(eol);
    if text.ends_with('\n') && !lines.is_empty() {
        out.push_str(eol);
    }
    out
}

fn bodies(text: &str) -> Vec<&str> {
    split(text).map(|(l, _)| l).collect()
}

/// Trim every line and collapse runs of spaces and tabs inside it to one
/// space. Line breaks are kept.
pub fn trim_spaces(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (line, end) in split(text) {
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
    for (line, end) in split(text) {
        if !line.trim().is_empty() {
            out.push_str(line);
            out.push_str(end);
        }
    }
    out
}

/// Natural-ish order: ignoring case first, then exact, so `apple` < `Banana`.
fn compare(a: &str, b: &str) -> Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| a.cmp(b))
}

pub fn sort(text: &str, descending: bool) -> String {
    let mut lines = bodies(text);
    lines.sort_by(|a, b| {
        let o = compare(a, b);
        if descending { o.reverse() } else { o }
    });
    rejoin(text, &lines)
}

/// Keep the first occurrence of every line.
pub fn remove_duplicates(text: &str) -> String {
    let mut seen = HashSet::new();
    let lines: Vec<&str> = bodies(text)
        .into_iter()
        .filter(|l| seen.insert(*l))
        .collect();
    rejoin(text, &lines)
}

pub fn reverse(text: &str) -> String {
    let mut lines = bodies(text);
    lines.reverse();
    rejoin(text, &lines)
}

/// All non-empty lines on one line, separated by a space.
pub fn join(text: &str) -> String {
    bodies(text)
        .iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Join the lines inside each paragraph; paragraphs (separated by empty
/// lines) stay apart. Useful for text copied from PDFs and e-mails.
pub fn unwrap_paragraphs(text: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut paragraph: Vec<&str> = Vec::new();
    for line in bodies(text) {
        let t = line.trim();
        if t.is_empty() {
            if !paragraph.is_empty() {
                out.push(paragraph.join(" "));
                paragraph.clear();
            }
            out.push(String::new());
        } else {
            paragraph.push(t);
        }
    }
    if !paragraph.is_empty() {
        out.push(paragraph.join(" "));
    }
    let refs: Vec<&str> = out.iter().map(String::as_str).collect();
    rejoin(text, &refs)
}

/// Words, characters and lines of a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    pub words: usize,
    pub chars: usize,
    pub chars_no_spaces: usize,
    pub lines: usize,
}

pub fn counts(text: &str) -> Counts {
    Counts {
        words: text.split_whitespace().count(),
        chars: text.chars().filter(|&c| c != '\r').count(),
        chars_no_spaces: text.chars().filter(|c| !c.is_whitespace()).count(),
        lines: if text.is_empty() {
            0
        } else {
            text.lines().count()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }

    #[test]
    fn sorting() {
        assert_eq!(
            sort("pear\nApple\nbanana\n", false),
            "Apple\nbanana\npear\n"
        );
        assert_eq!(
            sort("pear\r\nApple\r\nbanana", true),
            "pear\r\nbanana\r\nApple"
        );
        assert_eq!(sort("ب\nا\nت", false), "ا\nب\nت");
        assert_eq!(sort("b\na", false), "a\nb");
    }

    #[test]
    fn duplicates_and_reverse() {
        assert_eq!(remove_duplicates("a\nb\na\nc\nb\n"), "a\nb\nc\n");
        assert_eq!(reverse("1\n2\n3"), "3\n2\n1");
        assert_eq!(reverse("1\r\n2\r\n"), "2\r\n1\r\n");
    }

    #[test]
    fn joining() {
        assert_eq!(join("  one\n\ntwo \r\nthree\n"), "one two three");
        assert_eq!(
            unwrap_paragraphs("This is a\nwrapped line.\n\nSecond\nparagraph.\n"),
            "This is a wrapped line.\n\nSecond paragraph.\n"
        );
        assert_eq!(unwrap_paragraphs("a\r\nb\r\n\r\n\r\nc"), "a b\r\n\r\n\r\nc");
        assert_eq!(unwrap_paragraphs("single"), "single");
    }

    #[test]
    fn counting() {
        let c = counts("Hello world\r\nمرحبا بالعالم\n");
        assert_eq!(c.words, 4);
        assert_eq!(c.lines, 2);
        assert_eq!(c.chars, 26);
        assert_eq!(c.chars_no_spaces, 22);
        assert_eq!(counts("").lines, 0);
    }
}
