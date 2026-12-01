//! Single-name checks. Rules from PowerRename `lib/Renaming.cpp` (`DoRename`:
//! forbidden characters, 260/247 path limits) and the Windows naming
//! conventions (reserved device names), which PowerRename leaves to the OS.

use serde::{Deserialize, Serialize};

use crate::options::Limits;

/// Why a new name cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Conflict {
    /// Nothing left after trimming.
    Empty,
    /// `< > : " / \ | ? *` or a control character.
    InvalidChar,
    /// `CON`, `PRN`, `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`...
    ReservedName,
    /// `.` or `..`
    DotName,
    /// The full path would be longer than the limit.
    PathTooLong,
    /// Two items would get the same name in the same folder.
    Duplicate,
    /// Another file or folder already has that name.
    Exists,
}

pub fn has_forbidden_char(name: &str, windows: bool) -> bool {
    if windows {
        name.chars().any(|c| {
            matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 32
        })
    } else {
        name.contains(['/', '\0'])
    }
}

/// Reserved DOS device names, with or without an extension (`nul.txt`).
pub fn is_reserved(name: &str) -> bool {
    let base = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let upper = base.to_ascii_uppercase();
    match upper.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" => true,
        _ => {
            let mut chars = base.chars();
            let prefix: String = chars
                .by_ref()
                .take(3)
                .collect::<String>()
                .to_ascii_uppercase();
            let rest: Vec<char> = chars.collect();
            (prefix == "COM" || prefix == "LPT")
                && rest.len() == 1
                && matches!(rest[0], '1'..='9' | '¹' | '²' | '³')
        }
    }
}

/// UTF-16 length, which is what Windows path limits count.
pub fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Check a single new name. `parent_len` is the UTF-16 length of the parent
/// folder path (without a trailing separator).
pub fn check_name(
    name: &str,
    is_dir: bool,
    parent_len: usize,
    limits: &Limits,
) -> Option<Conflict> {
    if name.is_empty() {
        return Some(Conflict::Empty);
    }
    if name == "." || name == ".." {
        return Some(Conflict::DotName);
    }
    if has_forbidden_char(name, limits.windows_names) {
        return Some(Conflict::InvalidChar);
    }
    if limits.windows_names && is_reserved(name) {
        return Some(Conflict::ReservedName);
    }
    let max = if is_dir {
        limits.max_dir_path
    } else {
        limits.max_file_path
    };
    if parent_len + 1 + utf16_len(name) > max {
        return Some(Conflict::PathTooLong);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: Limits = Limits::WINDOWS;

    #[test]
    fn forbidden_chars() {
        for bad in [
            "a<b", "a>b", "a:b", "a\"b", "a/b", "a\\b", "a|b", "a?b", "a*b", "a\u{1}b",
        ] {
            assert_eq!(
                check_name(bad, false, 3, &W),
                Some(Conflict::InvalidChar),
                "{bad}"
            );
        }
        assert_eq!(check_name("تقرير (1) – final.txt", false, 3, &W), None);
    }

    #[test]
    fn reserved_names() {
        for r in [
            "CON",
            "con",
            "Nul.txt",
            "aux.tar.gz",
            "COM1",
            "lpt9.log",
            "com¹",
            "PRN ",
            "CONOUT$",
        ] {
            assert!(is_reserved(r), "{r}");
            assert_eq!(
                check_name(r, false, 3, &W),
                Some(Conflict::ReservedName),
                "{r}"
            );
        }
        for ok in [
            "CONSOLE",
            "COM0",
            "COM10",
            "LPT",
            "nully.txt",
            "icon.png",
            "xcon",
        ] {
            assert!(!is_reserved(ok), "{ok}");
        }
    }

    #[test]
    fn empty_and_dots() {
        assert_eq!(check_name("", false, 3, &W), Some(Conflict::Empty));
        assert_eq!(check_name(".", true, 3, &W), Some(Conflict::DotName));
        assert_eq!(check_name("..", true, 3, &W), Some(Conflict::DotName));
    }

    #[test]
    fn path_length() {
        // C:\dir (6) + \ + name
        let name = "a".repeat(252);
        assert_eq!(check_name(&name, false, 6, &W), None); // 259
        let name = "a".repeat(253);
        assert_eq!(check_name(&name, false, 6, &W), Some(Conflict::PathTooLong));
        // Folders are limited to 247.
        let name = "a".repeat(241);
        assert_eq!(check_name(&name, true, 5, &W), None); // 247
        assert_eq!(check_name(&name, true, 6, &W), Some(Conflict::PathTooLong));
        // Counted in UTF-16 units: one emoji is two.
        assert_eq!(utf16_len("😀"), 2);
    }

    #[test]
    fn posix_rules_are_looser() {
        let l = Limits {
            max_file_path: 4095,
            max_dir_path: 4095,
            case_insensitive: false,
            windows_names: false,
        };
        assert_eq!(check_name("a:b?.txt", false, 3, &l), None);
        assert_eq!(check_name("CON", false, 3, &l), None);
        assert_eq!(check_name("a/b", false, 3, &l), Some(Conflict::InvalidChar));
    }
}
