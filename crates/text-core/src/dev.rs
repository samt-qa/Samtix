//! Developer transforms: Base64, URL encoding, JSON formatting and quote
//! escaping. Decoders report invalid input instead of guessing.

/// Why a developer transform could not be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevError {
    InvalidBase64,
    InvalidJson,
    /// The decoded bytes are not UTF-8 text.
    NotText,
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard Base64 with padding, of the UTF-8 bytes.
pub fn base64_encode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn b64_value(c: u8) -> Option<u32> {
    Some(match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' | b'-' => 62,
        b'/' | b'_' => 63,
        _ => return None,
    } as u32)
}

/// Decode standard or URL-safe Base64; whitespace and missing padding are
/// accepted.
pub fn base64_decode(text: &str) -> Result<String, DevError> {
    let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let body = clean
        .strip_suffix(b"==")
        .or_else(|| clean.strip_suffix(b"="))
        .unwrap_or(&clean);
    if body.is_empty() || body.len() % 4 == 1 {
        return Err(DevError::InvalidBase64);
    }
    let mut out = Vec::with_capacity(body.len() * 3 / 4);
    for chunk in body.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= b64_value(c).ok_or(DevError::InvalidBase64)? << (18 - 6 * i);
        }
        let bytes = n.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    String::from_utf8(out).map_err(|_| DevError::NotText)
}

/// Percent-encode everything except the unreserved characters
/// (`A-Z a-z 0-9 - _ . ~`), like `encodeURIComponent`.
pub fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Decode `%XX` sequences. Malformed sequences are kept as they are.
pub fn url_decode(text: &str) -> Result<String, DevError> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = bytes.get(i + 1..i + 3)
            && let Ok(s) = std::str::from_utf8(hex)
            && let Ok(v) = u8::from_str_radix(s, 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).map_err(|_| DevError::NotText)
}

/// Reformat valid JSON, keeping the key order and every value exactly as
/// written. `indent = None` minifies.
fn reformat_json(text: &str, indent: Option<&str>) -> Result<String, DevError> {
    serde_json::from_str::<serde_json::Value>(text).map_err(|_| DevError::InvalidJson)?;
    let mut out = String::with_capacity(text.len());
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    let mut chars = text.chars().peekable();
    let newline = |out: &mut String, depth: usize| {
        if let Some(ind) = indent {
            out.push('\n');
            for _ in 0..depth {
                out.push_str(ind);
            }
        }
    };
    while let Some(c) = chars.next() {
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
            continue;
        }
        match c {
            '"' => {
                in_string = true;
                out.push(c);
            }
            '{' | '[' => {
                out.push(c);
                // Skip whitespace to see whether the container is empty.
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
                if matches!(chars.peek(), Some('}' | ']')) {
                    if let Some(close) = chars.next() {
                        out.push(close);
                    }
                } else {
                    depth += 1;
                    newline(&mut out, depth);
                }
            }
            '}' | ']' => {
                depth = depth.saturating_sub(1);
                newline(&mut out, depth);
                out.push(c);
            }
            ',' => {
                out.push(c);
                newline(&mut out, depth);
            }
            ':' => {
                out.push(':');
                if indent.is_some() {
                    out.push(' ');
                }
            }
            c if c.is_whitespace() => {}
            c => out.push(c),
        }
    }
    if indent.is_some() && text.ends_with('\n') {
        out.push('\n');
    }
    Ok(out)
}

pub fn json_pretty(text: &str) -> Result<String, DevError> {
    reformat_json(text, Some("  "))
}

pub fn json_minify(text: &str) -> Result<String, DevError> {
    reformat_json(text, None)
}

/// Backslash-escape `\`, `"` and `'` (for pasting into a string literal).
pub fn escape_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '"' | '\'') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Undo [`escape_quotes`]: `\\` → `\`, `\"` → `"`, `\'` → `'`. Other
/// backslashes are kept.
pub fn unescape_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&n) = chars.peek()
            && matches!(n, '\\' | '"' | '\'')
        {
            out.push(n);
            chars.next();
            continue;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64() {
        for (plain, enc) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
            ("سمتكس", "2LPZhdiq2YPYsw=="),
        ] {
            assert_eq!(base64_encode(plain), enc);
            if !plain.is_empty() {
                assert_eq!(base64_decode(enc).as_deref(), Ok(plain));
            }
        }
        assert_eq!(base64_decode("Zm9v\r\nYmFy").as_deref(), Ok("foobar"));
        assert_eq!(base64_decode("Zg").as_deref(), Ok("f"), "missing padding");
        assert_eq!(base64_decode("2LPZhdiq2YPYsw").as_deref(), Ok("سمتكس"));
        assert_eq!(base64_decode("not base64!"), Err(DevError::InvalidBase64));
        assert_eq!(base64_decode("/w=="), Err(DevError::NotText));
    }

    #[test]
    fn url() {
        assert_eq!(url_encode("a b&c=د/~"), "a%20b%26c%3D%D8%AF%2F~");
        assert_eq!(
            url_decode("a%20b%26c%3D%D8%AF%2F~").as_deref(),
            Ok("a b&c=د/~")
        );
        assert_eq!(url_decode("100% sure %zz").as_deref(), Ok("100% sure %zz"));
        assert_eq!(url_decode("%FF"), Err(DevError::NotText));
    }

    #[test]
    fn json() {
        let src = r#"{"b":1,"a":[1, 2,{}],"s":"x, {y}: \"z\"","e":[ ]}"#;
        assert_eq!(
            json_pretty(src).as_deref(),
            Ok(
                "{\n  \"b\": 1,\n  \"a\": [\n    1,\n    2,\n    {}\n  ],\n  \"s\": \"x, {y}: \\\"z\\\"\",\n  \"e\": []\n}"
            )
        );
        assert_eq!(
            json_minify(&json_pretty(src).unwrap_or_default()).as_deref(),
            Ok(r#"{"b":1,"a":[1,2,{}],"s":"x, {y}: \"z\"","e":[]}"#)
        );
        assert_eq!(json_pretty("{oops}"), Err(DevError::InvalidJson));
        assert_eq!(json_minify("[1,]"), Err(DevError::InvalidJson));
        assert_eq!(json_pretty("42").as_deref(), Ok("42"));
    }

    #[test]
    fn quotes() {
        let s = r#"He said "it's C:\temp""#;
        let e = escape_quotes(s);
        assert_eq!(e, r#"He said \"it\'s C:\\temp\""#);
        assert_eq!(unescape_quotes(&e), s);
        assert_eq!(unescape_quotes(r"a\nb"), r"a\nb");
    }
}
