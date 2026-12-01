//! File names from a pattern such as `Screenshot {date} {time}`
//! → `Screenshot 2026-12-01 14-05-33`.
//!
//! Tokens: `{date}` (YYYY-MM-DD), `{time}` (HH-mm-ss), `{year}`, `{month}`,
//! `{day}`, `{hour}`, `{minute}`, `{second}`. Anything else is kept as is.
//! The result is made safe for Windows file names.

use std::path::{Path, PathBuf};

use samtix_platform::screenshot::LocalTime;

pub const TOKENS: &[&str] = &[
    "{date}", "{time}", "{year}", "{month}", "{day}", "{hour}", "{minute}", "{second}",
];
const MAX_STEM: usize = 180;
const FALLBACK: &str = "Screenshot";

/// Expand `pattern` for `t` and sanitize the result.
pub fn render(pattern: &str, t: &LocalTime) -> String {
    let date = format!("{:04}-{:02}-{:02}", t.year, t.month, t.day);
    let time = format!("{:02}-{:02}-{:02}", t.hour, t.minute, t.second);
    let expanded = pattern
        .replace("{date}", &date)
        .replace("{time}", &time)
        .replace("{year}", &format!("{:04}", t.year))
        .replace("{month}", &format!("{:02}", t.month))
        .replace("{day}", &format!("{:02}", t.day))
        .replace("{hour}", &format!("{:02}", t.hour))
        .replace("{minute}", &format!("{:02}", t.minute))
        .replace("{second}", &format!("{:02}", t.second));
    sanitize(&expanded)
}

/// Make `stem` a valid Windows file name (without extension).
pub fn sanitize(stem: &str) -> String {
    let mut s: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '-'
            } else {
                c
            }
        })
        .collect();
    if s.chars().count() > MAX_STEM {
        s = s.chars().take(MAX_STEM).collect();
    }
    let s = s.trim().trim_end_matches(['.', ' ']).to_owned();
    if s.is_empty() {
        return FALLBACK.to_owned();
    }
    let base = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((base.starts_with("COM") || base.starts_with("LPT"))
            && base.len() == 4
            && base.as_bytes()[3].is_ascii_digit());
    if reserved { format!("_{s}") } else { s }
}

/// `dir/stem.ext`, or `dir/stem (2).ext`, `(3)`... when taken.
pub fn unique_path(dir: &Path, stem: &str, ext: &str, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !exists(&first) {
        return first;
    }
    (2..10_000)
        .map(|n| dir.join(format!("{stem} ({n}).{ext}")))
        .find(|p| !exists(p))
        .unwrap_or(first)
}

/// UTC time from a Unix timestamp (used when the local time is unavailable).
pub fn from_unix(secs: u64) -> LocalTime {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as u16;
    LocalTime {
        year,
        month,
        day,
        hour: (rem / 3600) as u8,
        minute: (rem / 60 % 60) as u8,
        second: (rem % 60) as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: LocalTime = LocalTime {
        year: 2026,
        month: 12,
        day: 1,
        hour: 14,
        minute: 5,
        second: 33,
    };

    #[test]
    fn default_pattern() {
        assert_eq!(
            render("Screenshot {date} {time}", &T),
            "Screenshot 2026-12-01 14-05-33"
        );
    }

    #[test]
    fn every_token_and_arabic_text() {
        assert_eq!(
            render("لقطة {year}{month}{day}_{hour}{minute}{second}", &T),
            "لقطة 20261201_140533"
        );
        assert_eq!(render("{unknown} x", &T), "{unknown} x");
    }

    #[test]
    fn sanitizing() {
        assert_eq!(sanitize("a/b\\c:d*e?f\"g<h>i|j"), "a-b-c-d-e-f-g-h-i-j");
        assert_eq!(sanitize("  name.  "), "name");
        assert_eq!(sanitize("..."), "Screenshot");
        assert_eq!(sanitize(""), "Screenshot");
        assert_eq!(sanitize("CON"), "_CON");
        assert_eq!(sanitize("com1.x"), "_com1.x");
        assert_eq!(sanitize("COMPUTER"), "COMPUTER");
        assert_eq!(sanitize(&"x".repeat(500)).len(), MAX_STEM);
        assert_eq!(sanitize("tab\there"), "tab-here");
    }

    #[test]
    fn unique_names() {
        let dir = Path::new("d");
        let taken = [dir.join("s.png"), dir.join("s (2).png")];
        let p = unique_path(dir, "s", "png", |p| taken.iter().any(|t| t == p));
        assert_eq!(p, dir.join("s (3).png"));
        assert_eq!(unique_path(dir, "n", "jpg", |_| false), dir.join("n.jpg"));
    }

    #[test]
    fn unix_to_civil() {
        assert_eq!(
            from_unix(0),
            LocalTime {
                year: 1970,
                month: 1,
                day: 1,
                ..LocalTime::default()
            }
        );
        // 2026-12-01 14:05:33 UTC
        assert_eq!(from_unix(1_796_133_933), T);
        // Leap day.
        let t = from_unix(1_709_164_800); // 2024-02-29 00:00:00
        assert_eq!((t.year, t.month, t.day), (2024, 2, 29));
    }
}
