//! Localised popup rows and strings.

use std::cell::RefCell;

use samtix_clipboard_core::history::{Content, Entry, Origin};
use samtix_clipboard_core::{Millis, text};
use samtix_core::i18n::{self, Direction, Localizer};
use samtix_platform::clipboard_tool::{PopupRow, PopupText, PopupThumb};

/// Characters of content shown on a row.
const TITLE_CHARS: usize = 120;

thread_local! {
    // Built once per language on the UI thread (Fluent bundles are not Sync).
    static LOC: RefCell<Option<Localizer>> = const { RefCell::new(None) };
}

/// Run `f` with a localizer for `lang` (cached for the UI thread).
pub fn with_loc<R>(lang: &str, f: impl FnOnce(&Localizer) -> R) -> R {
    LOC.with(|cell| {
        let mut slot = cell.borrow_mut();
        let want = i18n::normalize(lang);
        if slot.as_ref().is_none_or(|l| l.language() != want) {
            *slot = Some(Localizer::new(want));
        }
        match slot.as_ref() {
            Some(l) => f(l),
            None => f(&Localizer::new(want)),
        }
    })
}

pub fn is_rtl(lang: &str) -> bool {
    i18n::direction(lang) == Direction::Rtl
}

pub fn popup_text(loc: &Localizer) -> PopupText {
    PopupText {
        placeholder: loc.t("cb-popup-placeholder"),
        empty: loc.t("cb-popup-empty"),
        no_match: loc.t("cb-popup-no-match"),
        hint: loc.t("cb-popup-hint"),
        menu_paste: loc.t("cb-menu-paste"),
        menu_paste_plain: loc.t("cb-menu-paste-plain"),
        menu_pin: loc.t("cb-menu-pin"),
        menu_unpin: loc.t("cb-menu-unpin"),
        menu_delete: loc.t("cb-menu-delete"),
        menu_clear: loc.t("cb-menu-clear"),
    }
}

/// "now", "5 min ago", … for an entry last used at `then`.
pub fn age(loc: &Localizer, now: Millis, then: Millis) -> String {
    let mins = now.saturating_sub(then) / 60_000;
    match mins {
        0 => loc.t("cb-age-now"),
        1..60 => loc.t_count("cb-age-minutes", "n", mins as i64),
        60..1440 => loc.t_count("cb-age-hours", "n", (mins / 60) as i64),
        _ => loc.t_count("cb-age-days", "n", (mins / 1440) as i64),
    }
}

pub fn row(loc: &Localizer, e: &Entry, now: Millis) -> PopupRow {
    let sep = " · ";
    let (title, kind, rtl, thumb) = match &e.content {
        Content::Text(t) => (
            text::preview_line(&t.text, TITLE_CHARS),
            if t.html.is_some() || t.rtf.is_some() {
                loc.t("cb-kind-rich")
            } else {
                loc.t("cb-kind-text")
            },
            text::starts_rtl(&t.text),
            None,
        ),
        Content::Image(i) => (
            loc.t_args(
                "cb-image-title",
                &[
                    ("width", &i.width.to_string()),
                    ("height", &i.height.to_string()),
                ],
            ),
            loc.t("cb-kind-image"),
            false,
            i.thumb.as_ref().map(|t| PopupThumb {
                width: t.width,
                height: t.height,
                pixels: t.pixels.clone(),
            }),
        ),
        Content::Files(f) => {
            let first = f.first().map_or("", |p| text::file_name(p));
            let title = if f.len() > 1 {
                format!("{first} (+{})", f.len() - 1)
            } else {
                first.to_owned()
            };
            let rtl = text::starts_rtl(&title);
            (
                title,
                loc.t_count("cb-kind-files", "n", f.len() as i64),
                rtl,
                None,
            )
        }
    };
    let mut detail = format!("{kind}{sep}{}", age(loc, now, e.used));
    if let Origin::Remote(name) = &e.origin {
        detail.push_str(sep);
        detail.push_str(&loc.t_args("cb-from-device", &[("name", name)]));
    }
    PopupRow {
        id: e.id,
        title,
        detail,
        pinned: e.pinned,
        rtl,
        thumb,
    }
}

/// Indicator text for a paste stack.
pub fn stack_text(loc: &Localizer, left: usize, pasted: usize) -> String {
    if left == 0 && pasted == 0 {
        loc.t("cb-stack-collecting")
    } else {
        loc.t_count("cb-stack-count", "n", left as i64)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use samtix_clipboard_core::formats::Bgra;
    use samtix_clipboard_core::history::ImageContent;

    use super::*;

    const MIN: Millis = 60_000;

    #[test]
    fn ages() {
        with_loc("en", |l| {
            assert_eq!(age(l, 10 * MIN, 10 * MIN), "now");
            assert_eq!(age(l, 10 * MIN, 5 * MIN), "5 min ago");
            assert_eq!(age(l, 300 * MIN, 0), "5 h ago");
            assert_eq!(age(l, 3 * 1440 * MIN, 0), "3 d ago");
        });
        with_loc("ar", |l| {
            assert_eq!(age(l, MIN, 0), "منذ دقيقة");
            assert_eq!(age(l, 2 * MIN, 0), "منذ دقيقتين");
            assert_eq!(age(l, 5 * MIN, 0), "منذ 5 دقائق");
            assert_eq!(age(l, 20 * MIN, 0), "منذ 20 دقيقة");
        });
    }

    #[test]
    fn rows_for_each_kind() {
        with_loc("en", |l| {
            let mut e = Entry::new(
                1,
                Content::text("مرحبا Samtix\nline 2"),
                Origin::Local,
                0,
                0,
            );
            e.pinned = true;
            let r = row(l, &e, 0);
            assert_eq!(r.title, "مرحبا Samtix", "first line");
            assert!(r.rtl && r.pinned);
            assert_eq!(r.detail, "Text · now");

            let img = Content::Image(ImageContent {
                width: 1920,
                height: 1080,
                png: Arc::new(vec![1]),
                thumb: Some(Arc::new(Bgra {
                    width: 1,
                    height: 1,
                    pixels: vec![0, 0, 0, 255],
                })),
            });
            let e = Entry::new(2, img, Origin::Remote("Laptop".into()), 0, 0);
            let r = row(l, &e, 0);
            assert_eq!(r.title, "Image 1920 × 1080");
            assert!(r.thumb.is_some());
            assert_eq!(r.detail, "Image · now · from Laptop");

            let files = Content::Files(vec![r"C:\x\a.txt".into(), r"C:\x\b.txt".into()]);
            let r = row(l, &Entry::new(3, files, Origin::Local, 0, 0), 0);
            assert_eq!(r.title, "a.txt (+1)");
            assert!(r.detail.starts_with("2 files"));
        });
    }

    #[test]
    fn popup_strings_exist_in_both_languages() {
        for lang in ["en", "ar"] {
            with_loc(lang, |l| {
                let t = popup_text(l);
                for s in [&t.placeholder, &t.empty, &t.hint, &t.menu_clear] {
                    assert!(!s.is_empty() && !s.starts_with("cb-"), "{lang}: {s}");
                }
                assert!(!stack_text(l, 0, 0).starts_with("cb-"));
                assert!(stack_text(l, 3, 1).contains('3'));
            });
        }
        assert!(is_rtl("ar") && !is_rtl("en"));
    }
}
