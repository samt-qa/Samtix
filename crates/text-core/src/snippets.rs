//! Saved texts ("snippets"), their placeholders and how they are inserted.

use serde_json::Value;

/// Hotkey action prefix of a snippet's own shortcut: `snippet:<id>`.
pub const ACTION_PREFIX: &str = "snippet:";

/// Longest text typed key by key in [`InsertMethod::Auto`] mode.
pub const AUTO_TYPE_MAX: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    /// Stable id (hotkey action `snippet:<id>`).
    pub id: String,
    pub name: String,
    pub text: String,
    /// Own shortcut, as text (`Ctrl+Alt+1`); parsed by the module.
    pub hotkey: Option<String>,
    pub enabled: bool,
}

impl Snippet {
    /// The name, or the start of the text when the name is empty.
    pub fn label(&self) -> String {
        let name = self.name.trim();
        if !name.is_empty() {
            return name.to_owned();
        }
        let first = self
            .text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        let mut label: String = first.trim().chars().take(40).collect();
        if first.trim().chars().count() > 40 {
            label.push('…');
        }
        label
    }

    pub fn action(&self) -> String {
        format!("{ACTION_PREFIX}{}", self.id)
    }

    /// Shown in the picker and usable by its own hotkey.
    pub fn is_usable(&self) -> bool {
        self.enabled && !self.text.is_empty()
    }
}

/// Parse the `snippets` array. Bad entries are skipped; missing or repeated
/// ids are replaced so every snippet has a unique one.
pub fn parse_list(v: Option<&Value>) -> Vec<Snippet> {
    let Some(Value::Array(items)) = v else {
        return Vec::new();
    };
    let mut out: Vec<Snippet> = Vec::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        let Value::Object(o) = item else { continue };
        let s = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        let mut id = s("id").trim().to_owned();
        if id.is_empty() || out.iter().any(|x| x.id == id) {
            id = format!("auto-{i}");
        }
        let hotkey = Some(s("hotkey").trim().to_owned()).filter(|h| !h.is_empty());
        out.push(Snippet {
            id,
            name: s("name"),
            text: s("text"),
            hotkey,
            enabled: o.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        });
    }
    out
}

/// Local date and time for the placeholders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DateTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
}

/// Replace `{date}` (`2026-12-01`) and `{time}` (`14:05`). Unknown
/// placeholders are left as they are.
pub fn expand(text: &str, now: DateTime) -> String {
    if !text.contains('{') {
        return text.to_owned();
    }
    let date = format!("{:04}-{:02}-{:02}", now.year, now.month, now.day);
    let time = format!("{:02}:{:02}", now.hour, now.minute);
    text.replace("{date}", &date).replace("{time}", &time)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InsertMethod {
    /// Type short single-line texts, paste the rest.
    #[default]
    Auto,
    /// Always type, key by key.
    Type,
    /// Always paste through the clipboard (restored afterwards).
    Paste,
}

impl InsertMethod {
    pub fn parse(s: Option<&str>) -> Self {
        match s {
            Some("type") => Self::Type,
            Some("paste") => Self::Paste,
            _ => Self::Auto,
        }
    }

    /// `true` to type `text`, `false` to paste it. In auto mode, text with a
    /// line break is pasted: typing Enter would send the message in many
    /// chat apps.
    pub fn types(self, text: &str) -> bool {
        match self {
            Self::Type => true,
            Self::Paste => false,
            Self::Auto => text.encode_utf16().count() <= AUTO_TYPE_MAX && !text.contains('\n'),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_and_repairs() {
        let list = parse_list(Some(&json!([
            {"id": "a", "name": "Email", "text": "me@example.com", "hotkey": "Ctrl+Alt+1", "enabled": true},
            {"id": "a", "name": "Dup", "text": "x"},
            {"name": "No id", "text": "y", "hotkey": "  ", "enabled": false},
            "garbage",
            {"id": "z"}
        ])));
        assert_eq!(list.len(), 4);
        assert_eq!(list[0].id, "a");
        assert_eq!(list[0].hotkey.as_deref(), Some("Ctrl+Alt+1"));
        assert_eq!(list[1].id, "auto-1");
        assert!(list[1].enabled, "enabled by default");
        assert_eq!(list[2].id, "auto-2");
        assert_eq!(list[2].hotkey, None);
        assert!(!list[2].is_usable());
        assert!(!list[3].is_usable(), "empty text");
        assert_eq!(list[0].action(), "snippet:a");
        assert!(parse_list(Some(&json!("x"))).is_empty());
        assert!(parse_list(None).is_empty());
    }

    #[test]
    fn labels() {
        let mut s = Snippet {
            id: "1".into(),
            name: "  ".into(),
            text: "\n  Kind regards,\nSam".into(),
            hotkey: None,
            enabled: true,
        };
        assert_eq!(s.label(), "Kind regards,");
        s.text = "x".repeat(50);
        assert_eq!(s.label().chars().count(), 41);
        s.name = "توقيع".into();
        assert_eq!(s.label(), "توقيع");
    }

    #[test]
    fn placeholders() {
        let now = DateTime {
            year: 2026,
            month: 3,
            day: 7,
            hour: 9,
            minute: 5,
        };
        assert_eq!(
            expand("Date: {date} {time} {unknown} {", now),
            "Date: 2026-03-07 09:05 {unknown} {"
        );
        assert_eq!(expand("plain", now), "plain");
    }

    #[test]
    fn insert_method() {
        assert_eq!(InsertMethod::parse(Some("type")), InsertMethod::Type);
        assert_eq!(InsertMethod::parse(Some("bogus")), InsertMethod::Auto);
        assert!(InsertMethod::Auto.types("me@example.com"));
        assert!(!InsertMethod::Auto.types("line 1\nline 2"));
        assert!(!InsertMethod::Auto.types(&"x".repeat(AUTO_TYPE_MAX + 1)));
        assert!(InsertMethod::Type.types("a\nb"));
        assert!(!InsertMethod::Paste.types("a"));
    }
}
