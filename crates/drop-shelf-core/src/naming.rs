//! File names for things the shelf has to write itself.
//!
//! Each stored thing gets its own entry folder in the shelf folder,
//! `samtix-shelf-<unix seconds>-<n>`, holding one file with a readable name
//! (`Meeting notes.txt`, `example.com.url`, the attachment's own name). The
//! readable name is what the target sees when the item is dragged out; the
//! entry folder keeps names from colliding and marks what the shelf may
//! clean up (see [`crate::cleanup`]).

/// Prefix of every entry folder the shelf creates.
pub const ENTRY_PREFIX: &str = "samtix-shelf-";
/// Longest file name the shelf writes (characters, extension included).
pub const MAX_NAME_CHARS: usize = 120;

/// Name of a new entry folder.
pub fn entry_name(now_secs: u64, seq: u64) -> String {
    format!("{ENTRY_PREFIX}{now_secs}-{seq}")
}

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// A single, valid Windows file name made from `name` (which may come from
/// another program and contain a path, reserved names or odd characters).
/// Falls back to `fallback` when nothing usable is left.
pub fn sanitize_file_name(name: &str, fallback: &str) -> String {
    // Only the last path component: never write outside the entry folder.
    let last = name.rsplit(['\\', '/']).next().unwrap_or("");
    let mut out: String = last
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    out = out.trim().trim_end_matches(['.', ' ']).to_owned();
    if out.is_empty() || out.chars().all(|c| c == '.' || c == '_') {
        out = fallback.to_owned();
    }
    let stem = out
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) {
        out.insert(0, '_');
    }
    truncate_keep_extension(&out, MAX_NAME_CHARS)
}

fn truncate_keep_extension(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        return name.to_owned();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && name.len() - i <= 16 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let keep = max.saturating_sub(ext.chars().count()).max(1);
    let stem: String = stem.chars().take(keep).collect();
    format!("{}{ext}", stem.trim_end_matches(['.', ' ']))
}

/// File name for dropped text: its first words, or `fallback`.
pub fn text_file_name(text: &str, fallback: &str) -> String {
    let first = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let mut words = String::new();
    for w in first.split_whitespace() {
        if words.chars().count() + w.chars().count() > 40 {
            break;
        }
        if !words.is_empty() {
            words.push(' ');
        }
        words.push_str(w);
    }
    if words.is_empty() {
        words = first.chars().take(40).collect();
    }
    let stem = sanitize_file_name(&words, fallback);
    format!("{stem}.txt")
}

/// A single web address (the whole text is one URL).
pub fn looks_like_url(text: &str) -> bool {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    ["http://", "https://", "ftp://"]
        .iter()
        .any(|p| lower.starts_with(p) && lower.len() > p.len())
        && !t.chars().any(char::is_whitespace)
}

/// `example.com.url` for `https://www.example.com/page`.
pub fn url_file_name(url: &str, fallback: &str) -> String {
    let rest = url.trim().split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    let host = host.split(':').next().unwrap_or(host);
    let host = host.strip_prefix("www.").unwrap_or(host);
    format!("{}.url", sanitize_file_name(host, fallback))
}

/// Contents of an Internet shortcut (`.url`) file.
pub fn url_file_contents(url: &str) -> String {
    let clean: String = url.trim().chars().filter(|c| !c.is_control()).collect();
    format!("[InternetShortcut]\r\nURL={clean}\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_names() {
        assert_eq!(entry_name(1700000000, 3), "samtix-shelf-1700000000-3");
    }

    #[test]
    fn sanitizing() {
        assert_eq!(sanitize_file_name("report.pdf", "x"), "report.pdf");
        assert_eq!(sanitize_file_name(r"..\..\evil.exe", "x"), "evil.exe");
        assert_eq!(sanitize_file_name("a/b/c.txt", "x"), "c.txt");
        assert_eq!(sanitize_file_name("what?<now>.txt", "x"), "what__now_.txt");
        assert_eq!(sanitize_file_name("trailing. . ", "x"), "trailing");
        assert_eq!(sanitize_file_name("", "File"), "File");
        assert_eq!(sanitize_file_name("..", "File"), "File");
        assert_eq!(sanitize_file_name("CON", "x"), "_CON");
        assert_eq!(sanitize_file_name("nul.txt", "x"), "_nul.txt");
        assert_eq!(sanitize_file_name("console.txt", "x"), "console.txt");
        assert_eq!(sanitize_file_name("صورة.png", "x"), "صورة.png");
        let long = format!("{}.jpeg", "a".repeat(300));
        let s = sanitize_file_name(&long, "x");
        assert_eq!(s.chars().count(), MAX_NAME_CHARS);
        assert!(s.ends_with(".jpeg"));
    }

    #[test]
    fn text_names() {
        assert_eq!(
            text_file_name("  \n Hello world \nmore", "Text"),
            "Hello world.txt"
        );
        assert_eq!(text_file_name("", "Text"), "Text.txt");
        assert_eq!(text_file_name("a:b", "Text"), "a_b.txt");
        let long = "word ".repeat(30);
        let n = text_file_name(&long, "Text");
        assert!(n.chars().count() <= 45, "{n}");
        assert_eq!(text_file_name(&"x".repeat(100), "Text").chars().count(), 44);
        assert_eq!(text_file_name("مرحبا بالعالم", "نص"), "مرحبا بالعالم.txt");
    }

    #[test]
    fn urls() {
        assert!(looks_like_url("https://example.com/a?b=c"));
        assert!(looks_like_url("  HTTP://x.org  "));
        assert!(!looks_like_url("see https://example.com"));
        assert!(!looks_like_url("https://"));
        assert!(!looks_like_url("example.com"));
        assert_eq!(
            url_file_name("https://www.example.com/page", "Link"),
            "example.com.url"
        );
        assert_eq!(
            url_file_name("https://u:p@host.io:8080/x", "Link"),
            "host.io.url"
        );
        assert_eq!(url_file_name("https:///", "Link"), "Link.url");
        assert_eq!(
            url_file_contents("https://a.b/c\n"),
            "[InternetShortcut]\r\nURL=https://a.b/c\r\n"
        );
    }
}
