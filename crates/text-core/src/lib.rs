//! Text tools logic (pure, OS-independent).
//!
//! - [`layout`]: re-typing text that was typed with the wrong keyboard layout
//!   (`dukd` → `يعني`), for any pair of layouts. The platform layer reads the
//!   installed layouts; this crate only maps characters through key positions.
//! - [`arabic`] and [`case`]: character-level transforms shared with the Bulk
//!   Rename engine (`samtix-rename-core` uses them).
//! - [`translit`]: Arabic → Latin transliteration.
//! - [`lines`] and [`dev`]: line tools (sort, join...) and developer tools
//!   (Base64, URL encoding, JSON).
//! - [`transform`]: the text actions offered by the Text Tools menu.
//! - [`snippets`]: saved texts, `{date}` / `{time}` placeholders and how to
//!   insert them.
//! - [`config`]: settings of both modules, parsed so that a hand-edited file
//!   never fails.
#![forbid(unsafe_code)]

pub mod arabic;
pub mod case;
pub mod config;
pub mod dev;
pub mod layout;
pub mod lines;
pub mod snippets;
pub mod transform;
pub mod translit;

/// Escape `&` for a native menu label (`&` marks the keyboard mnemonic) and
/// prefix the 1-based position as the mnemonic for the first nine items.
pub fn menu_label(index: usize, label: &str) -> String {
    let escaped = label.replace('&', "&&");
    match index {
        0..=8 => format!("&{} {escaped}", index + 1),
        _ => escaped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_labels() {
        assert_eq!(menu_label(0, "Tom & Jerry"), "&1 Tom && Jerry");
        assert_eq!(menu_label(8, "x"), "&9 x");
        assert_eq!(menu_label(9, "x"), "x");
    }
}
