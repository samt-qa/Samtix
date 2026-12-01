//! Text helpers: search normalisation, one-line previews, writing direction
//! and a plain-text fallback for HTML.

/// Fold `s` for searching: lower case, Arabic letter variants unified
/// (أ إ آ ٱ → ا, ى → ي, ة → ه, ؤ → و, ئ → ي), diacritics and tatweel removed,
/// Arabic-Indic and Persian digits mapped to ASCII, whitespace collapsed.
/// So "إسلام" finds "اسلام", "مُحَمَّد" finds "محمد" and "٢٠٢٦" finds "2026".
pub fn normalize(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars() {
        let mapped = match c {
            // Harakat, Quranic marks, superscript alef, tatweel.
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' | '\u{06D6}'..='\u{06ED}' => continue,
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            'ؤ' => 'و',
            'ئ' => 'ي',
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            c if c.is_whitespace() => {
                if !space && !out.is_empty() {
                    out.push(' ');
                }
                space = true;
                continue;
            }
            c => c,
        };
        space = false;
        out.extend(mapped.to_lowercase());
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Whether the already normalised `haystack` contains every whitespace
/// separated term of `query` (normalised here). An empty query matches all.
pub fn matches(haystack_norm: &str, query: &str) -> bool {
    let q = normalize(query);
    q.split(' ')
        .filter(|t| !t.is_empty())
        .all(|t| haystack_norm.contains(t))
}

/// The first non-empty line of `s`, inner whitespace collapsed, cut to
/// `max_chars` characters with an ellipsis.
pub fn preview_line(s: &str, max_chars: usize) -> String {
    let line = s
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let mut out = String::new();
    let mut count = 0;
    let mut space = false;
    for c in line.chars() {
        if c.is_whitespace() || c.is_control() {
            if !space {
                out.push(' ');
                count += 1;
            }
            space = true;
        } else {
            out.push(c);
            count += 1;
            space = false;
        }
        if count >= max_chars {
            out.push('…');
            return out;
        }
    }
    out
}

/// `true` when the first strongly directional character of `s` is
/// right-to-left (Arabic, Hebrew, ...), `false` when it is left-to-right or
/// there is none. Used to give each history row its own reading order.
pub fn starts_rtl(s: &str) -> bool {
    for c in s.chars() {
        match c as u32 {
            0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF => return true,
            _ if c.is_alphabetic() => return false,
            _ => {}
        }
    }
    false
}

/// Rough plain text of an HTML fragment (tags removed, a few entities
/// decoded, block tags turned into line breaks). Only a fallback for display
/// and search when an app put HTML but no text on the clipboard.
pub fn html_to_text(html: &str) -> String {
    let body = html
        .find("<!--StartFragment-->")
        .map(|i| &html[i + "<!--StartFragment-->".len()..])
        .map(|rest| rest.split("<!--EndFragment-->").next().unwrap_or(rest))
        .unwrap_or(html);
    let mut out = String::new();
    let mut in_tag = false;
    let mut tag = String::new();
    for c in body.chars() {
        match (in_tag, c) {
            (false, '<') => {
                in_tag = true;
                tag.clear();
            }
            (true, '>') => {
                in_tag = false;
                let name = tag
                    .trim_start_matches('/')
                    .split(|c: char| c.is_whitespace() || c == '/')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if matches!(
                    name.as_str(),
                    "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
                ) && !out.ends_with('\n')
                {
                    out.push('\n');
                }
            }
            (true, c) => tag.push(c),
            (false, c) => out.push(c),
        }
    }
    let decoded = out
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    decoded.trim().to_owned()
}

/// File name part of a path (for list previews).
pub fn file_name(path: &str) -> &str {
    path.trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_normalisation() {
        assert_eq!(normalize("إسلام"), normalize("اسلام"));
        assert_eq!(normalize("مُحَمَّد"), "محمد");
        assert_eq!(normalize("مدرسة"), "مدرسه");
        assert_eq!(normalize("مستشفى"), "مستشفي");
        assert_eq!(normalize("كتـــاب"), "كتاب");
        assert_eq!(normalize("٢٠٢٦ و ۱۲"), "2026 و 12");
        assert_eq!(normalize("  Hello\t\n World "), "hello world");
    }

    #[test]
    fn term_matching() {
        let h = normalize("Invoice نهائية for شركة سمت 2026");
        assert!(matches(&h, ""));
        assert!(matches(&h, "invoice"));
        assert!(matches(&h, "نهائيه INVOICE"));
        assert!(matches(&h, "٢٠٢٦"));
        assert!(matches(&h, "سمت   شركه"));
        assert!(!matches(&h, "invoice draft"));
    }

    #[test]
    fn previews() {
        assert_eq!(
            preview_line("\n\n  first   line  \nsecond", 100),
            "first line"
        );
        assert_eq!(preview_line("abcdef", 3), "abc…");
        assert_eq!(preview_line("a\tb", 10), "a b");
        assert_eq!(preview_line("", 10), "");
    }

    #[test]
    fn direction() {
        assert!(starts_rtl("  123 مرحبا hello"));
        assert!(!starts_rtl("hello مرحبا"));
        assert!(!starts_rtl("123 !"));
        assert!(starts_rtl("שלום"));
    }

    #[test]
    fn html_fallback() {
        let html = "Version:0.9\r\nStartHTML:1\r\n<html><body><!--StartFragment--><p>Hi &amp; <b>there</b></p><br>x &lt;3<!--EndFragment--></body></html>";
        assert_eq!(html_to_text(html), "Hi & there\nx <3");
        assert_eq!(html_to_text("plain"), "plain");
    }

    #[test]
    fn file_names() {
        assert_eq!(file_name(r"C:\a\b.txt"), "b.txt");
        assert_eq!(file_name(r"C:\a\folder\"), "folder");
        assert_eq!(file_name("x"), "x");
    }
}
