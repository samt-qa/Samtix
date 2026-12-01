//! Localization with Project Fluent. The same `.ftl` files in `locales/` are
//! used by the settings UI (`@fluent/react`), so every user-facing string has
//! exactly one source.

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use unic_langid::LanguageIdentifier;

/// Embedded locale sources: (language, file name, contents).
const SOURCES: &[(&str, &str, &str)] = &[
    (
        "ar",
        "common.ftl",
        include_str!("../../../locales/ar/common.ftl"),
    ),
    (
        "ar",
        "runner.ftl",
        include_str!("../../../locales/ar/runner.ftl"),
    ),
    (
        "en",
        "common.ftl",
        include_str!("../../../locales/en/common.ftl"),
    ),
    (
        "en",
        "runner.ftl",
        include_str!("../../../locales/en/runner.ftl"),
    ),
];

pub const SUPPORTED: &[&str] = &["ar", "en"];
pub const FALLBACK: &str = "en";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Ltr,
    Rtl,
}

/// Writing direction of a language.
pub fn direction(lang: &str) -> Direction {
    match primary(lang) {
        "ar" | "fa" | "he" | "ur" => Direction::Rtl,
        _ => Direction::Ltr,
    }
}

fn primary(lang: &str) -> &str {
    lang.split(['-', '_']).next().unwrap_or(lang)
}

/// Map any language tag to a supported one (`ar-SA` → `ar`, `fr` → `en`).
pub fn normalize(lang: &str) -> &'static str {
    let p = primary(lang);
    SUPPORTED
        .iter()
        .find(|s| s.eq_ignore_ascii_case(p))
        .copied()
        .unwrap_or(FALLBACK)
}

pub struct Localizer {
    lang: &'static str,
    bundle: FluentBundle<FluentResource>,
    fallback: Option<FluentBundle<FluentResource>>,
}

impl std::fmt::Debug for Localizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Localizer")
            .field("lang", &self.lang)
            .finish()
    }
}

fn build_bundle(lang: &'static str) -> FluentBundle<FluentResource> {
    let id: LanguageIdentifier = lang.parse().unwrap_or_default();
    let mut bundle = FluentBundle::new(vec![id]);
    // Native widgets (tray menus, notifications) render bidi isolation marks
    // as visible boxes on some systems; the web UI applies `dir` itself.
    bundle.set_use_isolating(false);
    for (_, _, src) in SOURCES.iter().filter(|(l, _, _)| *l == lang) {
        // Sources are compile-time constants validated by the tests below,
        // so a parse error can only drop the broken entries.
        let res = FluentResource::try_new((*src).to_owned()).unwrap_or_else(|(res, _)| res);
        let _ = bundle.add_resource(res);
    }
    bundle
}

impl Localizer {
    pub fn new(lang: &str) -> Self {
        let lang = normalize(lang);
        let fallback = (lang != FALLBACK).then(|| build_bundle(FALLBACK));
        Self {
            lang,
            bundle: build_bundle(lang),
            fallback,
        }
    }

    pub fn language(&self) -> &'static str {
        self.lang
    }

    pub fn direction(&self) -> Direction {
        direction(self.lang)
    }

    /// Translate `id`; falls back to English, then to the id itself.
    pub fn t(&self, id: &str) -> String {
        self.format(id, None)
    }

    /// Translate `id` with named arguments.
    pub fn t_args(&self, id: &str, args: &[(&str, &str)]) -> String {
        let mut fa = FluentArgs::new();
        for (k, v) in args {
            fa.set(*k, FluentValue::from(*v));
        }
        self.format(id, Some(&fa))
    }

    /// Translate `id` with one numeric argument, so the message can select
    /// a plural form (`{ $n -> [one] … *[other] … }`).
    pub fn t_count(&self, id: &str, name: &str, n: i64) -> String {
        let mut fa = FluentArgs::new();
        fa.set(name.to_owned(), FluentValue::from(n));
        self.format(id, Some(&fa))
    }

    fn format(&self, id: &str, args: Option<&FluentArgs<'_>>) -> String {
        for bundle in std::iter::once(&self.bundle).chain(self.fallback.as_ref()) {
            if let Some(pattern) = bundle.get_message(id).and_then(|m| m.value()) {
                let mut errors = Vec::new();
                return bundle
                    .format_pattern(pattern, args, &mut errors)
                    .into_owned();
            }
        }
        id.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Used only by the settings UI (`@fluent/react`), checked here so both
    /// languages always define the same ids.
    const UI_SOURCES: &[(&str, &str, &str)] = &[
        (
            "ar",
            "settings.ftl",
            include_str!("../../../locales/ar/settings.ftl"),
        ),
        (
            "en",
            "settings.ftl",
            include_str!("../../../locales/en/settings.ftl"),
        ),
        // Bulk Rename window (apps/rename-ui).
        (
            "ar",
            "rename.ftl",
            include_str!("../../../locales/ar/rename.ftl"),
        ),
        (
            "en",
            "rename.ftl",
            include_str!("../../../locales/en/rename.ftl"),
        ),
        // Quick Folders window (apps/rename-ui, folders.html).
        (
            "ar",
            "folders.ftl",
            include_str!("../../../locales/ar/folders.ftl"),
        ),
        (
            "en",
            "folders.ftl",
            include_str!("../../../locales/en/folders.ftl"),
        ),
        // Utilities windows (apps/utilities-ui): disk map, ports, timers.
        (
            "ar",
            "utilities.ftl",
            include_str!("../../../locales/ar/utilities.ftl"),
        ),
        (
            "en",
            "utilities.ftl",
            include_str!("../../../locales/en/utilities.ftl"),
        ),
    ];

    fn ids(lang: &str) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for (_, name, src) in SOURCES
            .iter()
            .chain(UI_SOURCES)
            .filter(|(l, _, _)| *l == lang)
        {
            if let Err((_, e)) = FluentResource::try_new((*src).to_owned()) {
                panic!("{lang}/{name} has syntax errors: {e:?}");
            }
            // Message ids start at column 0: `id = value`.
            for line in src.lines() {
                let starts_ok = line.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
                if let (true, Some((id, _))) = (starts_ok, line.split_once('=')) {
                    out.insert(id.trim().to_owned());
                }
            }
        }
        out
    }

    #[test]
    fn all_locales_parse_and_have_same_keys() {
        let en = ids("en");
        let ar = ids("ar");
        assert!(!en.is_empty());
        assert_eq!(en, ar, "ar and en must define the same message ids");
    }

    #[test]
    fn translates_and_falls_back() {
        let ar = Localizer::new("ar-SA");
        assert_eq!(ar.language(), "ar");
        assert_eq!(ar.direction(), Direction::Rtl);
        assert_eq!(ar.t("tray-exit"), "خروج");
        assert_eq!(ar.t("does-not-exist"), "does-not-exist");

        let en = Localizer::new("fr");
        assert_eq!(en.language(), "en");
        assert_eq!(en.direction(), Direction::Ltr);
        assert_eq!(en.t("tray-exit"), "Exit");
        let s = en.t_args("notify-hotkey-conflict-body", &[("hotkey", "Win+Shift+C")]);
        assert!(s.contains("Win+Shift+C"), "{s}");
    }
}
