//! OS-independent hotkey representation.
//!
//! Behaviour derived from PowerToys `src/common/SettingsAPI/settings_objects.h`
//! (`HotkeyObject`) and `src/runner/centralized_hotkeys.cpp` (string form
//! `win+ctrl+alt+shift+KEY`). The text form here is `Win+Shift+C`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Modifier bit set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Self = Self(0);
    pub const CTRL: Self = Self(1);
    pub const ALT: Self = Self(2);
    pub const SHIFT: Self = Self(4);
    /// Windows key / Super / Command.
    pub const META: Self = Self(8);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub const fn bits(self) -> u8 {
        self.0
    }
}

impl std::ops::BitOr for Modifiers {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

/// A physical key, independent of any OS key-code table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    /// `A`..=`Z` (always stored upper-case).
    Letter(char),
    /// `0`..=`9` on the main row.
    Digit(u8),
    /// `F1`..=`F24`.
    F(u8),
    Space,
    Enter,
    Tab,
    Escape,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    PrintScreen,
    Pause,
    Minus,
    Equal,
    Comma,
    Period,
    Slash,
    Backslash,
    Semicolon,
    Quote,
    BracketLeft,
    BracketRight,
    Backquote,
}

const NAMED: &[(&str, Key)] = &[
    ("Space", Key::Space),
    ("Enter", Key::Enter),
    ("Tab", Key::Tab),
    ("Esc", Key::Escape),
    ("Backspace", Key::Backspace),
    ("Delete", Key::Delete),
    ("Insert", Key::Insert),
    ("Home", Key::Home),
    ("End", Key::End),
    ("PageUp", Key::PageUp),
    ("PageDown", Key::PageDown),
    ("Up", Key::Up),
    ("Down", Key::Down),
    ("Left", Key::Left),
    ("Right", Key::Right),
    ("PrintScreen", Key::PrintScreen),
    ("Pause", Key::Pause),
    ("-", Key::Minus),
    ("=", Key::Equal),
    (",", Key::Comma),
    (".", Key::Period),
    ("/", Key::Slash),
    ("\\", Key::Backslash),
    (";", Key::Semicolon),
    ("'", Key::Quote),
    ("[", Key::BracketLeft),
    ("]", Key::BracketRight),
    ("`", Key::Backquote),
];

const ALIASES: &[(&str, Key)] = &[
    ("escape", Key::Escape),
    ("return", Key::Enter),
    ("del", Key::Delete),
    ("ins", Key::Insert),
    ("pgup", Key::PageUp),
    ("pgdn", Key::PageDown),
    ("prtsc", Key::PrintScreen),
];

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Key::Letter(c) => write!(f, "{c}"),
            Key::Digit(d) => write!(f, "{d}"),
            Key::F(n) => write!(f, "F{n}"),
            other => {
                let name = NAMED
                    .iter()
                    .find(|(_, k)| k == other)
                    .map_or("?", |(n, _)| n);
                f.write_str(name)
            }
        }
    }
}

impl FromStr for Key {
    type Err = HotkeyParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        let mut chars = s.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if c.is_ascii_alphabetic() {
                return Ok(Key::Letter(c.to_ascii_uppercase()));
            }
            if let Some(d) = c.to_digit(10) {
                return Ok(Key::Digit(d as u8));
            }
        }
        if let Some(n) = s
            .strip_prefix(['F', 'f'])
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| (1..=24).contains(n))
        {
            return Ok(Key::F(n));
        }
        NAMED
            .iter()
            .chain(ALIASES)
            .find(|(n, _)| n.eq_ignore_ascii_case(s))
            .map(|(_, k)| *k)
            .ok_or_else(|| HotkeyParseError::UnknownKey(s.to_owned()))
    }
}

/// A global shortcut such as `Win+Shift+C`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hotkey {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl Hotkey {
    pub const fn new(modifiers: Modifiers, key: Key) -> Self {
        Self { modifiers, key }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HotkeyParseError {
    #[error("empty hotkey")]
    Empty,
    #[error("unknown key `{0}`")]
    UnknownKey(String),
    #[error("hotkey must contain exactly one non-modifier key")]
    KeyCount,
    #[error("hotkey needs at least one modifier")]
    NoModifier,
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Fixed order: Win, Ctrl, Alt, Shift (same as Windows UI conventions).
        for (m, name) in [
            (Modifiers::META, "Win"),
            (Modifiers::CTRL, "Ctrl"),
            (Modifiers::ALT, "Alt"),
            (Modifiers::SHIFT, "Shift"),
        ] {
            if self.modifiers.contains(m) {
                write!(f, "{name}+")?;
            }
        }
        write!(f, "{}", self.key)
    }
}

impl FromStr for Hotkey {
    type Err = HotkeyParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        if s.is_empty() {
            return Err(HotkeyParseError::Empty);
        }
        let mut modifiers = Modifiers::NONE;
        let mut key = None;
        // `+` itself is not a supported key, so splitting on it is safe.
        for part in s.split('+').map(str::trim) {
            let m = match part.to_ascii_lowercase().as_str() {
                "win" | "meta" | "super" | "cmd" => Some(Modifiers::META),
                "ctrl" | "control" => Some(Modifiers::CTRL),
                "alt" | "option" => Some(Modifiers::ALT),
                "shift" => Some(Modifiers::SHIFT),
                _ => None,
            };
            match m {
                Some(m) => modifiers = modifiers | m,
                None if key.is_none() => key = Some(part.parse::<Key>()?),
                None => return Err(HotkeyParseError::KeyCount),
            }
        }
        let key = key.ok_or(HotkeyParseError::KeyCount)?;
        if modifiers.is_empty() {
            return Err(HotkeyParseError::NoModifier);
        }
        Ok(Self { modifiers, key })
    }
}

impl Serialize for Hotkey {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Hotkey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_display_roundtrip() {
        for s in [
            "Win+Shift+C",
            "Win+Ctrl+T",
            "Ctrl+Alt+F12",
            "Alt+Space",
            "Ctrl+/",
        ] {
            let hk: Hotkey = s.parse().expect("parse");
            assert_eq!(hk.to_string(), s);
        }
    }

    #[test]
    fn parse_is_lenient_and_normalises() {
        let hk: Hotkey = " shift + win + c ".parse().expect("parse");
        assert_eq!(hk.to_string(), "Win+Shift+C");
        assert_eq!(hk.key, Key::Letter('C'));
        let hk: Hotkey = "ctrl+escape".parse().expect("parse");
        assert_eq!(hk.key, Key::Escape);
    }

    #[test]
    fn parse_errors() {
        assert_eq!("".parse::<Hotkey>(), Err(HotkeyParseError::Empty));
        assert_eq!("C".parse::<Hotkey>(), Err(HotkeyParseError::NoModifier));
        assert_eq!(
            "Ctrl+A+B".parse::<Hotkey>(),
            Err(HotkeyParseError::KeyCount)
        );
        assert_eq!(
            "Ctrl+Shift".parse::<Hotkey>(),
            Err(HotkeyParseError::KeyCount)
        );
        assert!(matches!(
            "Ctrl+Foo".parse::<Hotkey>(),
            Err(HotkeyParseError::UnknownKey(_))
        ));
        assert!("Ctrl+F25".parse::<Hotkey>().is_err());
    }

    #[test]
    fn serde_as_string() {
        let hk: Hotkey = "Win+Ctrl+T".parse().expect("parse");
        let json = serde_json::to_string(&hk).expect("ser");
        assert_eq!(json, "\"Win+Ctrl+T\"");
        let back: Hotkey = serde_json::from_str(&json).expect("de");
        assert_eq!(back, hk);
    }
}
