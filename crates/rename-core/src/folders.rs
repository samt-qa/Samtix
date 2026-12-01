//! Quick Folders: turn a short text into a tree of folders to create.
//!
//! The text has one folder per line. Nesting comes from
//! - indentation (Tab or any number of spaces; a line indented deeper than
//!   the line above goes inside it, like an outline), and
//! - path separators inside a line (`مشروع/صور/2026`, `\` works too), and
//! - tabs between cells, as pasted from a spreadsheet: `A<Tab>B<Tab>C` is
//!   `A/B/C`, and leading empty cells indent, so an Excel outline (one
//!   column per level) keeps its shape.
//!
//! With series on, braces expand like a shell: `فصل {1..10}`, zero padding
//! `{01..12}`, letters `{a..e}` (Arabic letters in alphabet order, `{أ..ي}`),
//! steps `{0..100..10}`, lists `{صور,فيديو}` and combinations
//! `{2025,2026}/{01..12}`. A brace that is not a list or a range stays as it
//! is. Child lines go inside every folder their parent line produced.
//!
//! Pure: no file system. The app checks what already exists and creates.

use serde::{Deserialize, Serialize};

use crate::options::Limits;
use crate::validate::{Conflict, check_name, utf16_len};

/// Most folders one text may produce.
pub const MAX_FOLDERS: usize = 10_000;

/// Columns a tab counts for when comparing indentation.
const TAB_WIDTH: usize = 4;

/// The 28 Arabic letters in alphabet (hijaʾi) order, for `{ا..ي}`.
const ARABIC_ALPHABET: [char; 28] = [
    'ا', 'ب', 'ت', 'ث', 'ج', 'ح', 'خ', 'د', 'ذ', 'ر', 'ز', 'س', 'ش', 'ص', 'ض', 'ط', 'ظ', 'ع', 'غ',
    'ف', 'ق', 'ك', 'ل', 'م', 'ن', 'ه', 'و', 'ي',
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FolderError {
    /// The text would produce more than [`MAX_FOLDERS`] folders.
    #[error("more than {limit} folders")]
    TooMany { limit: usize },
}

/// Why a folder cannot be created.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    Empty,
    InvalidChar,
    ReservedName,
    DotName,
    PathTooLong,
    /// Windows silently drops trailing dots and spaces.
    TrailingDotSpace,
    /// A folder above it cannot be created.
    ParentInvalid,
    /// A file (not a folder) already has this name. Set by the app.
    FileExists,
}

impl From<Conflict> for Problem {
    fn from(c: Conflict) -> Self {
        match c {
            Conflict::Empty => Problem::Empty,
            Conflict::InvalidChar => Problem::InvalidChar,
            Conflict::ReservedName => Problem::ReservedName,
            Conflict::DotName => Problem::DotName,
            // Duplicates are merged and existing folders are skipped, so
            // these two cannot happen for a folder name.
            Conflict::PathTooLong | Conflict::Duplicate | Conflict::Exists => Problem::PathTooLong,
        }
    }
}

/// How the text is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParseOptions {
    /// Expand `{...}` series. Off: braces are part of the name.
    pub series: bool,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self { series: true }
    }
}

/// A folder to create, relative to the target folder.
pub type FolderPath = Vec<String>;

// ---------------------------------------------------------------------------
// Brace expansion

/// Position of the `}` matching the `{` at byte `open`.
fn matching_close(s: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in s[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i);
                }
            }
            _ => {}
        }
    }
    None
}

/// Split `body` at commas that are not inside nested braces.
fn split_top_commas(body: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (i, c) in body.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&body[start..]);
    parts
}

fn too_many() -> FolderError {
    FolderError::TooMany { limit: MAX_FOLDERS }
}

/// Zero padding width of a range end: `01` → 2, `1` → 0.
fn pad_width(s: &str) -> usize {
    let digits = s.trim_start_matches(['-', '+']);
    if digits.len() > 1 && digits.starts_with('0') {
        s.len()
    } else {
        0
    }
}

/// `{a..b}` / `{a..b..step}` values, or `None` when `body` is not a range.
fn range(body: &str) -> Option<Result<Vec<String>, FolderError>> {
    let parts: Vec<&str> = body.split("..").collect();
    if !(parts.len() == 2 || parts.len() == 3) {
        return None;
    }
    let step: u64 = match parts.get(2) {
        Some(s) => s
            .trim()
            .trim_start_matches('-')
            .parse()
            .ok()
            .filter(|&n| n > 0)?,
        None => 1,
    };
    let (a, b) = (parts[0].trim(), parts[1].trim());
    if let (Ok(x), Ok(y)) = (a.parse::<i64>(), b.parse::<i64>()) {
        let count = x.abs_diff(y) / step + 1;
        if count > MAX_FOLDERS as u64 {
            return Some(Err(too_many()));
        }
        let width = pad_width(a).max(pad_width(b));
        let mut out = Vec::new();
        let mut v = i128::from(x);
        let (end, delta) = (
            i128::from(y),
            if x <= y {
                i128::from(step)
            } else {
                -i128::from(step)
            },
        );
        while (delta > 0 && v <= end) || (delta < 0 && v >= end) {
            out.push(if v < 0 {
                format!("-{:0w$}", -v, w = width.saturating_sub(1))
            } else {
                format!("{v:0width$}")
            });
            v += delta;
        }
        return Some(Ok(out));
    }
    let (mut ac, mut bc) = (a.chars(), b.chars());
    let (Some(x), None, Some(y), None) = (ac.next(), ac.next(), bc.next(), bc.next()) else {
        return None;
    };
    let step = usize::try_from(step).ok()?;
    let letters: Vec<char> = if let (Some(i), Some(j)) = (
        ARABIC_ALPHABET.iter().position(|&c| c == x),
        ARABIC_ALPHABET.iter().position(|&c| c == y),
    ) {
        if i <= j {
            ARABIC_ALPHABET[i..=j]
                .iter()
                .step_by(step)
                .copied()
                .collect()
        } else {
            ARABIC_ALPHABET[j..=i]
                .iter()
                .rev()
                .step_by(step)
                .copied()
                .collect()
        }
    } else if x.is_ascii_alphabetic() && y.is_ascii_alphabetic() {
        let (lo, hi) = (x.min(y), x.max(y));
        let mut v: Vec<char> = (lo..=hi).filter(char::is_ascii_alphabetic).collect();
        if x > y {
            v.reverse();
        }
        v.into_iter().step_by(step).collect()
    } else {
        return None;
    };
    Some(Ok(letters.into_iter().map(String::from).collect()))
}

/// Expand every brace series in `s` (cartesian product, left to right).
pub fn expand(s: &str) -> Result<Vec<String>, FolderError> {
    let mut search = 0;
    while let Some(rel) = s[search..].find('{') {
        let open = search + rel;
        let Some(close) = matching_close(s, open) else {
            break;
        };
        let body = &s[open + 1..close];
        let alternatives = if let Some(r) = range(body) {
            Some(r?)
        } else {
            let parts = split_top_commas(body);
            if parts.len() > 1 {
                let mut alts = Vec::new();
                for p in parts {
                    alts.extend(expand(p)?);
                    if alts.len() > MAX_FOLDERS {
                        return Err(too_many());
                    }
                }
                Some(alts)
            } else {
                None
            }
        };
        let Some(alternatives) = alternatives else {
            search = open + 1; // not a series: keep the brace as text
            continue;
        };
        let (prefix, suffix) = (&s[..open], &s[close + 1..]);
        let rests = expand(suffix)?;
        if alternatives.len().saturating_mul(rests.len()) > MAX_FOLDERS {
            return Err(too_many());
        }
        let mut out = Vec::with_capacity(alternatives.len() * rests.len());
        for a in &alternatives {
            for r in &rests {
                out.push(format!("{prefix}{a}{r}"));
            }
        }
        return Ok(out);
    }
    Ok(vec![s.to_owned()])
}

// ---------------------------------------------------------------------------
// Lines and indentation

/// Indentation width and the rest of the line. Leading tabs (empty cells
/// of a pasted spreadsheet row) count as indentation.
fn indent(line: &str) -> (usize, &str) {
    let mut width = 0;
    for (i, c) in line.char_indices() {
        match c {
            ' ' | '\u{a0}' => width += 1,
            '\t' => width += TAB_WIDTH,
            _ => return (width, &line[i..]),
        }
    }
    (width, "")
}

/// Path segments of one expanded line: cells and separators, trimmed.
fn segments(s: &str) -> Vec<String> {
    s.split(['/', '\\', '\t'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect()
}

#[derive(Debug, Default)]
struct Node {
    name: String,
    children: Vec<Node>,
}

/// Case-insensitive like Windows: `Photos` and `photos` are one folder.
fn same_name(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

impl Node {
    /// Insert `path` below this node; returns how many nodes were new.
    fn insert(&mut self, path: &[String]) -> usize {
        let Some((first, rest)) = path.split_first() else {
            return 0;
        };
        let (child, new) = match self.children.iter().position(|c| same_name(&c.name, first)) {
            Some(i) => (&mut self.children[i], 0),
            None => {
                self.children.push(Node {
                    name: first.clone(),
                    children: Vec::new(),
                });
                let last = self.children.len() - 1;
                (&mut self.children[last], 1)
            }
        };
        new + child.insert(rest)
    }

    fn flatten(&self, prefix: &mut FolderPath, out: &mut Vec<FolderPath>) {
        for c in &self.children {
            prefix.push(c.name.clone());
            out.push(prefix.clone());
            c.flatten(prefix, out);
            prefix.pop();
        }
    }
}

/// Every folder the text describes, parents before children, siblings in
/// the order they first appear, duplicates merged.
pub fn parse(text: &str, opts: ParseOptions) -> Result<Vec<FolderPath>, FolderError> {
    let mut root = Node::default();
    let mut total = 0usize;
    // (indentation, the folders this line produced)
    let mut stack: Vec<(usize, Vec<FolderPath>)> = Vec::new();
    for raw in text.lines() {
        let (width, rest) = indent(raw.trim_end_matches(['\r', '\n']));
        if rest.trim().is_empty() {
            continue;
        }
        while stack.last().is_some_and(|(w, _)| *w >= width) {
            stack.pop();
        }
        let expanded = if opts.series {
            expand(rest)?
        } else {
            vec![rest.to_owned()]
        };
        let own: Vec<FolderPath> = expanded
            .iter()
            .map(|e| segments(e))
            .filter(|s| !s.is_empty())
            .collect();
        if own.is_empty() {
            continue;
        }
        let parents: Vec<FolderPath> = stack
            .last()
            .map_or_else(|| vec![Vec::new()], |(_, p)| p.clone());
        if parents.len().saturating_mul(own.len()) > MAX_FOLDERS {
            return Err(too_many());
        }
        let mut produced = Vec::with_capacity(parents.len() * own.len());
        for p in &parents {
            for o in &own {
                let mut full = p.clone();
                full.extend(o.iter().cloned());
                total += root.insert(&full);
                if total > MAX_FOLDERS {
                    return Err(too_many());
                }
                produced.push(full);
            }
        }
        stack.push((width, produced));
    }
    let mut out = Vec::with_capacity(total);
    root.flatten(&mut Vec::new(), &mut out);
    Ok(out)
}

/// The text for a list of folders (parents before children), indented two
/// spaces per level, e.g. to copy the structure of an existing folder.
pub fn to_text(folders: &[FolderPath]) -> String {
    let mut out = String::new();
    for f in folders {
        let Some(name) = f.last() else { continue };
        for _ in 1..f.len() {
            out.push_str("  ");
        }
        out.push_str(name);
        out.push('\n');
    }
    out
}

// ---------------------------------------------------------------------------
// Validation

/// Problem with creating the last folder of `path` inside a target folder
/// whose path is `target_len` UTF-16 units long. Folders above it are
/// checked too (they are created first).
pub fn check_folder(path: &[String], target_len: usize, limits: &Limits) -> Option<Problem> {
    let mut parent_len = target_len;
    let last = path.len().saturating_sub(1);
    for (i, name) in path.iter().enumerate() {
        let problem = check_name(name, true, parent_len, limits)
            .map(Problem::from)
            .or_else(|| {
                (limits.windows_names && name.ends_with(['.', ' ']))
                    .then_some(Problem::TrailingDotSpace)
            });
        if let Some(p) = problem {
            return Some(if i == last { p } else { Problem::ParentInvalid });
        }
        parent_len += 1 + utf16_len(name);
    }
    None
}

// ---------------------------------------------------------------------------
// Templates and snippets

/// A template that ships with Samtix. Its name is the `qf-tpl-<id>` string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BuiltinTemplate {
    pub id: &'static str,
    pub en: &'static str,
    pub ar: &'static str,
}

pub const BUILTIN_TEMPLATES: &[BuiltinTemplate] = &[
    BuiltinTemplate {
        id: "design",
        en: "Design project\n  Brief\n  Assets\n    Fonts\n    Images\n    Icons\n  Drafts\n  Exports\n    Print\n    Web\n  Delivered\n",
        ar: "مشروع تصميم\n  المتطلبات\n  الموارد\n    الخطوط\n    الصور\n    الأيقونات\n  المسودات\n  التصدير\n    طباعة\n    ويب\n  التسليم\n",
    },
    BuiltinTemplate {
        id: "course",
        en: "Course\n  Unit {1..6}\n    Lessons\n    Assignments\n  Exams\n  References\n",
        ar: "المقرر\n  الوحدة {1..6}\n    الدروس\n    الواجبات\n  الاختبارات\n  المراجع\n",
    },
    BuiltinTemplate {
        id: "year",
        en: "Archive\n  {01..12}\n",
        ar: "الأرشيف\n  {01..12}\n",
    },
    BuiltinTemplate {
        id: "clients",
        en: "Clients\n  {Client A,Client B,Client C}\n    Contracts\n    Invoices\n    Correspondence\n",
        ar: "العملاء\n  {عميل أ,عميل ب,عميل ج}\n    العقود\n    الفواتير\n    المراسلات\n",
    },
];

/// Something the "Insert" menu adds to the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Snippet {
    Numbers,
    MonthNumbers,
    MonthNames,
    DayNumbers,
    Weekdays,
    Years,
    Today,
}

const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const MONTHS_AR: [&str; 12] = [
    "يناير",
    "فبراير",
    "مارس",
    "أبريل",
    "مايو",
    "يونيو",
    "يوليو",
    "أغسطس",
    "سبتمبر",
    "أكتوبر",
    "نوفمبر",
    "ديسمبر",
];
const DAYS_EN: [&str; 7] = [
    "Saturday",
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
];
const DAYS_AR: [&str; 7] = [
    "السبت",
    "الأحد",
    "الاثنين",
    "الثلاثاء",
    "الأربعاء",
    "الخميس",
    "الجمعة",
];

/// The text a snippet inserts. Month and day names use Arabic when
/// `arabic`; `today` is (year, month, day). Names get a number prefix so
/// folders sort in calendar order.
pub fn snippet(kind: Snippet, arabic: bool, today: (i32, u8, u8)) -> String {
    let list = |names: &[&str]| -> String {
        let items: Vec<String> = names
            .iter()
            .enumerate()
            .map(|(i, n)| format!("{:02} {n}", i + 1))
            .collect();
        format!("{{{}}}", items.join(","))
    };
    let (y, m, d) = today;
    match kind {
        Snippet::Numbers => "{1..10}".to_owned(),
        Snippet::MonthNumbers => "{01..12}".to_owned(),
        Snippet::MonthNames => list(if arabic { &MONTHS_AR } else { &MONTHS_EN }),
        Snippet::DayNumbers => "{01..31}".to_owned(),
        Snippet::Weekdays => list(if arabic { &DAYS_AR } else { &DAYS_EN }),
        Snippet::Years => format!("{{{y}..{}}}", y + 2),
        Snippet::Today => format!("{y:04}-{m:02}-{d:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(text: &str) -> Vec<String> {
        parse(text, ParseOptions::default())
            .expect("parse")
            .into_iter()
            .map(|f| f.join("/"))
            .collect()
    }

    fn e(s: &str) -> Vec<String> {
        expand(s).expect("expand")
    }

    #[test]
    fn numeric_ranges_padding_and_steps() {
        assert_eq!(e("فصل {1..3}"), ["فصل 1", "فصل 2", "فصل 3"]);
        assert_eq!(e("{01..03}"), ["01", "02", "03"]);
        assert_eq!(e("{8..11}"), ["8", "9", "10", "11"]);
        assert_eq!(e("{08..11}"), ["08", "09", "10", "11"]);
        assert_eq!(e("{0..30..10}"), ["0", "10", "20", "30"]);
        assert_eq!(e("{3..1}"), ["3", "2", "1"]);
        assert_eq!(e("{10..0..5}"), ["10", "5", "0"]);
        assert_eq!(e("{001..2}"), ["001", "002"]);
        assert_eq!(e("{-1..1}"), ["-1", "0", "1"]);
    }

    #[test]
    fn letters_and_lists() {
        assert_eq!(e("{a..e}"), ["a", "b", "c", "d", "e"]);
        assert_eq!(e("{C..A}"), ["C", "B", "A"]);
        assert_eq!(e("{a..e..2}"), ["a", "c", "e"]);
        // أ is not one of the 28 alphabet letters: not a range, kept as text.
        assert_eq!(e("قسم {أ..ت}"), ["قسم {أ..ت}"]);
    }

    #[test]
    fn arabic_alphabet_order() {
        assert_eq!(e("{ا..ث}"), ["ا", "ب", "ت", "ث"]);
        assert_eq!(e("{ي..و}"), ["ي", "و"]);
        assert_eq!(e("{صور,فيديو,مستندات}"), ["صور", "فيديو", "مستندات"]);
    }

    #[test]
    fn cartesian_nested_and_literal_braces() {
        assert_eq!(
            e("{2025,2026}/{01..02}"),
            ["2025/01", "2025/02", "2026/01", "2026/02"]
        );
        assert_eq!(e("{a,b{1..2}}"), ["a", "b1", "b2"]);
        assert_eq!(e("{x}"), ["{x}"], "one item is not a list");
        assert_eq!(e("a {b"), ["a {b"]);
        assert_eq!(e("{} {1..2}"), ["{} 1", "{} 2"]);
        assert_eq!(e("{1..x}"), ["{1..x}"]);
        assert_eq!(e("{1..5..0}"), ["{1..5..0}"], "a zero step is not a range");
    }

    #[test]
    fn expansion_is_capped() {
        assert_eq!(
            expand("{1..100000}"),
            Err(FolderError::TooMany { limit: MAX_FOLDERS })
        );
        assert_eq!(
            expand("{1..200}{1..200}"),
            Err(FolderError::TooMany { limit: MAX_FOLDERS })
        );
        assert!(parse("{1..100}\n  {1..200}", ParseOptions::default()).is_err());
    }

    #[test]
    fn indentation_with_spaces_and_tabs() {
        let text = "مشروع\n  صور\n    2026\n  فيديو\nأرشيف\n\tقديم\n";
        assert_eq!(
            p(text),
            [
                "مشروع",
                "مشروع/صور",
                "مشروع/صور/2026",
                "مشروع/فيديو",
                "أرشيف",
                "أرشيف/قديم"
            ]
        );
        // Four-space indentation works the same.
        assert_eq!(
            p("A\n    B\n        C\n    D"),
            ["A", "A/B", "A/B/C", "A/D"]
        );
        // Odd indentation: deeper than the line above is enough.
        assert_eq!(p("A\n B\n   C\n  D"), ["A", "A/B", "A/B/C", "A/B/D"]);
    }

    #[test]
    fn separators_and_deep_nesting() {
        assert_eq!(
            p("مشروع/صور/2026"),
            ["مشروع", "مشروع/صور", "مشروع/صور/2026"]
        );
        assert_eq!(p(r"a\b / c"), ["a", "a/b", "a/b/c"]);
        let deep: Vec<String> = (1..=60).map(|i| format!("L{i}")).collect();
        let r = p(&deep.join("/"));
        assert_eq!(r.len(), 60);
        assert_eq!(r[59].split('/').count(), 60);
        // Indentation 40 levels deep.
        let text: String = (0..40)
            .map(|i| format!("{}d{i}\n", " ".repeat(i)))
            .collect();
        let r = parse(&text, ParseOptions::default()).expect("parse");
        assert_eq!(r.len(), 40);
        assert_eq!(r[39].len(), 40);
    }

    #[test]
    fn children_go_into_every_expanded_parent() {
        assert_eq!(
            p("فصل {1..2}\n  صور\n  نصوص"),
            [
                "فصل 1",
                "فصل 1/صور",
                "فصل 1/نصوص",
                "فصل 2",
                "فصل 2/صور",
                "فصل 2/نصوص"
            ]
        );
        assert_eq!(p("{2025,2026}/{01..02}").len(), 6);
    }

    #[test]
    fn duplicates_merge_case_insensitively() {
        assert_eq!(p("A/b\na/B/c\nA"), ["A", "A/b", "A/b/c"]);
    }

    #[test]
    fn spreadsheet_rows() {
        // Cells form a path; leading empty cells indent (outline columns).
        let text = "Year\tMonth\n\t\tWeek 1\n\t\tWeek 2\nOther\n";
        assert_eq!(
            p(text),
            [
                "Year",
                "Year/Month",
                "Year/Month/Week 1",
                "Year/Month/Week 2",
                "Other"
            ]
        );
        // Empty inner cells are skipped.
        assert_eq!(p("A\t\tB\r\n"), ["A", "A/B"]);
    }

    #[test]
    fn series_off_keeps_braces() {
        let r = parse("فصل {1..3}", ParseOptions { series: false }).expect("parse");
        assert_eq!(r, [vec!["فصل {1..3}".to_owned()]]);
    }

    #[test]
    fn blank_and_separator_only_lines_are_ignored() {
        assert_eq!(p("\n   \n/\nA\n\n"), ["A"]);
        assert!(p("").is_empty());
    }

    #[test]
    fn validation() {
        let w = Limits::WINDOWS;
        let v = |s: &str| check_folder(&s.split('/').map(str::to_owned).collect::<Vec<_>>(), 3, &w);
        assert_eq!(v("صور 2026"), None);
        assert_eq!(v("a:b"), Some(Problem::InvalidChar));
        assert_eq!(v("CON"), Some(Problem::ReservedName));
        assert_eq!(v("nul.txt"), Some(Problem::ReservedName));
        assert_eq!(v("end."), Some(Problem::TrailingDotSpace));
        assert_eq!(v(".."), Some(Problem::DotName));
        assert_eq!(v("a?/child"), Some(Problem::ParentInvalid));
        let long = "x".repeat(250);
        assert_eq!(v(&long), Some(Problem::PathTooLong));
        let mid = "y".repeat(125);
        assert_eq!(v(&format!("{mid}/{mid}")), Some(Problem::PathTooLong));
        assert_eq!(v(&format!("{mid}/{mid}/z")), Some(Problem::ParentInvalid));
    }

    #[test]
    fn text_round_trip() {
        let text = "مشروع\n  صور\n    2026\n  فيديو\nأرشيف\n";
        let parsed = parse(text, ParseOptions::default()).expect("parse");
        assert_eq!(to_text(&parsed), text);
    }

    #[test]
    fn builtin_templates_parse() {
        for t in BUILTIN_TEMPLATES {
            for text in [t.en, t.ar] {
                let r = parse(text, ParseOptions::default()).expect("template parses");
                assert!(r.len() >= 4, "{}", t.id);
                assert!(
                    r.iter()
                        .all(|f| check_folder(f, 3, &Limits::WINDOWS).is_none())
                );
            }
        }
        let course = parse(BUILTIN_TEMPLATES[1].ar, ParseOptions::default()).expect("parse");
        assert!(
            course
                .iter()
                .any(|f| f.join("/") == "المقرر/الوحدة 6/الواجبات")
        );
    }

    #[test]
    fn snippets() {
        let today = (2026, 12, 1);
        assert_eq!(snippet(Snippet::Today, false, today), "2026-12-01");
        assert_eq!(snippet(Snippet::Years, true, today), "{2026..2028}");
        let months = snippet(Snippet::MonthNames, true, today);
        assert!(months.starts_with("{01 يناير,02 فبراير"));
        let folders = expand(&months).expect("expand");
        assert_eq!(folders.len(), 12);
        assert_eq!(folders[11], "12 ديسمبر");
        assert_eq!(
            expand(&snippet(Snippet::Weekdays, false, today))
                .expect("x")
                .len(),
            7
        );
        assert_eq!(
            expand(&snippet(Snippet::DayNumbers, false, today))
                .expect("x")
                .len(),
            31
        );
    }
}
