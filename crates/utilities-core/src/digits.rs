//! Digits that follow the app language: Latin `0123456789` or Arabic-Indic
//! `٠١٢٣٤٥٦٧٨٩` (U+0660–U+0669).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Digits {
    #[default]
    Latin,
    ArabicIndic,
}

impl Digits {
    /// Arabic-Indic for Arabic, Latin otherwise.
    pub fn for_language(lang: &str) -> Self {
        let primary = lang.split(['-', '_']).next().unwrap_or("").to_lowercase();
        if primary == "ar" {
            Self::ArabicIndic
        } else {
            Self::Latin
        }
    }

    /// Setting value `"auto"` (follow `lang`), `"latin"` or `"arabic_indic"`.
    pub fn from_setting(setting: &str, lang: &str) -> Self {
        match setting {
            "latin" => Self::Latin,
            "arabic_indic" => Self::ArabicIndic,
            _ => Self::for_language(lang),
        }
    }

    /// Replace the ASCII digits of `s`.
    pub fn apply(self, s: &str) -> String {
        match self {
            Self::Latin => s.to_owned(),
            Self::ArabicIndic => s
                .chars()
                .map(|c| match c.to_digit(10) {
                    Some(d) if c.is_ascii_digit() => char::from_u32(0x0660 + d).unwrap_or(c),
                    _ => c,
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_and_setting() {
        assert_eq!(Digits::for_language("ar"), Digits::ArabicIndic);
        assert_eq!(Digits::for_language("ar-QA"), Digits::ArabicIndic);
        assert_eq!(Digits::for_language("en"), Digits::Latin);
        assert_eq!(Digits::from_setting("latin", "ar"), Digits::Latin);
        assert_eq!(
            Digits::from_setting("arabic_indic", "en"),
            Digits::ArabicIndic
        );
        assert_eq!(Digits::from_setting("auto", "ar"), Digits::ArabicIndic);
    }

    #[test]
    fn mapping() {
        assert_eq!(Digits::ArabicIndic.apply("25:09"), "٢٥:٠٩");
        assert_eq!(Digits::ArabicIndic.apply("x1y"), "x١y");
        assert_eq!(Digits::Latin.apply("25:09"), "25:09");
        // Already Arabic-Indic digits stay as they are.
        assert_eq!(Digits::ArabicIndic.apply("٣"), "٣");
    }
}
