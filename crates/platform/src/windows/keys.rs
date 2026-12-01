//! Portable [`Key`]/[`Modifiers`] → Win32 virtual-key codes.

use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};
use samtix_core::hotkey::{Hotkey, Key, Modifiers};

pub fn vk(key: Key) -> u32 {
    match key {
        Key::Letter(c) => c.to_ascii_uppercase() as u32,
        Key::Digit(d) => 0x30 + u32::from(d),
        Key::F(n) => 0x70 + u32::from(n) - 1,
        Key::Space => 0x20,
        Key::Enter => 0x0D,
        Key::Tab => 0x09,
        Key::Escape => 0x1B,
        Key::Backspace => 0x08,
        Key::Delete => 0x2E,
        Key::Insert => 0x2D,
        Key::Home => 0x24,
        Key::End => 0x23,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::Left => 0x25,
        Key::Up => 0x26,
        Key::Right => 0x27,
        Key::Down => 0x28,
        Key::PrintScreen => 0x2C,
        Key::Pause => 0x13,
        Key::Minus => 0xBD,
        Key::Equal => 0xBB,
        Key::Comma => 0xBC,
        Key::Period => 0xBE,
        Key::Slash => 0xBF,
        Key::Backslash => 0xDC,
        Key::Semicolon => 0xBA,
        Key::Quote => 0xDE,
        Key::BracketLeft => 0xDB,
        Key::BracketRight => 0xDD,
        Key::Backquote => 0xC0,
    }
}

pub fn modifiers(m: Modifiers) -> HOT_KEY_MODIFIERS {
    let mut out = MOD_NOREPEAT;
    for (ours, theirs) in [
        (Modifiers::CTRL, MOD_CONTROL),
        (Modifiers::ALT, MOD_ALT),
        (Modifiers::SHIFT, MOD_SHIFT),
        (Modifiers::META, MOD_WIN),
    ] {
        if m.contains(ours) {
            out |= theirs;
        }
    }
    out
}

pub fn split(hk: &Hotkey) -> (HOT_KEY_MODIFIERS, u32) {
    (modifiers(hk.modifiers), vk(hk.key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping() {
        let hk: Hotkey = "Win+Shift+C".parse().expect("parse");
        let (m, v) = split(&hk);
        assert_eq!(v, 0x43);
        assert_eq!(m, MOD_WIN | MOD_SHIFT | MOD_NOREPEAT);
        assert_eq!(vk(Key::F(12)), 0x7B);
        assert_eq!(vk(Key::Digit(7)), 0x37);
    }
}
