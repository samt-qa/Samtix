//! Fixing text typed with the wrong keyboard layout.
//!
//! A [`Layout`] maps physical keys (scan code + shift state) to the text they
//! produce. Converting walks the text in the source layout, finds the key
//! that produced each piece (longest match first, since one key can produce
//! several characters: Arabic `b` → `لا`) and replaces it with what the same
//! key produces in the target layout.
//!
//! The tables of the installed layouts come from the OS (the platform layer
//! asks Windows what every key produces). [`Layout::us`] and
//! [`Layout::arabic_101`] are built in, for tests and as a fallback.

use std::collections::HashMap;

/// Modifier state of a key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Shift {
    None,
    Shift,
    /// `AltGr` (`Ctrl+Alt`).
    AltGr,
    ShiftAltGr,
}

impl Shift {
    pub const ALL: [Shift; 4] = [Shift::None, Shift::Shift, Shift::AltGr, Shift::ShiftAltGr];
}

/// One physical key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyStroke {
    /// Set-1 scan code, the physical position of the key.
    pub scan: u16,
    pub shift: Shift,
}

impl KeyStroke {
    pub const fn new(scan: u16, shift: Shift) -> Self {
        Self { scan, shift }
    }
}

/// What every key of one keyboard layout produces.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    /// OS identifier (the `HKL` on Windows), used to switch to it.
    pub id: u64,
    output: HashMap<KeyStroke, String>,
    /// Text → the key that produces it (the simplest one when several do).
    keys: HashMap<String, KeyStroke>,
    /// Longest output, in characters.
    longest: usize,
}

impl PartialEq for Layout {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.output == other.output
    }
}

/// A piece of text in one layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Piece {
    /// Produced by this key; `len` characters.
    Key(KeyStroke, usize),
    /// Not on this layout.
    Other(char),
}

impl Layout {
    /// Build a layout from `(key, text)` pairs. Empty texts and control
    /// characters are ignored.
    pub fn new(id: u64, entries: impl IntoIterator<Item = (KeyStroke, String)>) -> Self {
        let mut entries: Vec<(KeyStroke, String)> = entries
            .into_iter()
            .filter(|(_, t)| !t.is_empty() && !t.chars().any(char::is_control))
            .collect();
        // Plain keys before Shift before AltGr, so the reverse map prefers
        // the simplest key when several produce the same text.
        entries.sort_by_key(|(k, _)| (k.shift, k.scan));
        let mut layout = Layout {
            id,
            ..Layout::default()
        };
        for (key, text) in entries {
            layout.longest = layout.longest.max(text.chars().count());
            layout.keys.entry(text.clone()).or_insert(key);
            layout.output.entry(key).or_insert(text);
        }
        layout
    }

    /// What `key` produces, if anything.
    pub fn output(&self, key: KeyStroke) -> Option<&str> {
        self.output.get(&key).map(String::as_str)
    }

    /// The key that produces `text`.
    pub fn key_for(&self, text: &str) -> Option<KeyStroke> {
        self.keys.get(text).copied()
    }

    pub fn is_empty(&self) -> bool {
        self.output.is_empty()
    }

    /// Split `chars` into key presses, longest match first.
    fn pieces(&self, chars: &[char]) -> Vec<Piece> {
        let mut out = Vec::with_capacity(chars.len());
        let mut i = 0;
        let mut buf = String::new();
        while i < chars.len() {
            let max = self.longest.min(chars.len() - i);
            let mut found = None;
            for len in (1..=max).rev() {
                buf.clear();
                buf.extend(&chars[i..i + len]);
                if let Some(k) = self.keys.get(&buf) {
                    found = Some((*k, len));
                    break;
                }
            }
            match found {
                Some((k, len)) => {
                    out.push(Piece::Key(k, len));
                    i += len;
                }
                None => {
                    out.push(Piece::Other(chars[i]));
                    i += 1;
                }
            }
        }
        out
    }

    /// How many non-space characters of `text` this layout can type.
    pub fn coverage(&self, text: &str) -> usize {
        let chars: Vec<char> = text.chars().collect();
        let mut pos = 0;
        let mut covered = 0;
        for piece in self.pieces(&chars) {
            match piece {
                Piece::Key(_, len) => {
                    covered += chars[pos..pos + len]
                        .iter()
                        .filter(|c| !c.is_whitespace())
                        .count();
                    pos += len;
                }
                Piece::Other(_) => pos += 1,
            }
        }
        covered
    }
}

/// Re-type `text`, written in layout `from`, with the same keys in layout
/// `to`. Characters `from` cannot type, and keys `to` has nothing for, are
/// kept as they are.
pub fn convert(text: &str, from: &Layout, to: &Layout) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    for piece in from.pieces(&chars) {
        match piece {
            Piece::Key(key, len) => {
                match to.output(key) {
                    Some(t) => out.push_str(t),
                    None => out.extend(&chars[pos..pos + len]),
                }
                pos += len;
            }
            Piece::Other(c) => {
                out.push(c);
                pos += 1;
            }
        }
    }
    out
}

/// Result of [`fix`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fixed {
    pub text: String,
    /// Layout the text was typed in.
    pub from: u64,
    /// Layout the text was meant for (switch to it afterwards).
    pub to: u64,
}

/// Fix `text` typed in the wrong layout.
///
/// The source is the layout that can type most of the text (ties go to
/// `current`, the layout of the focused window, then to list order). The
/// target is the layout after it in `layouts`, wrapping around: with two
/// layouts simply "the other one". `None` when fewer than two layouts are
/// given or no layout can type any of the text.
pub fn fix(text: &str, layouts: &[Layout], current: Option<u64>) -> Option<Fixed> {
    if layouts.len() < 2 {
        return None;
    }
    let mut best: Option<(usize, usize)> = None;
    for (i, l) in layouts.iter().enumerate() {
        let score = l.coverage(text);
        let better = match best {
            None => true,
            Some((_, s)) if score > s => true,
            Some((b, s)) => score == s && Some(l.id) == current && Some(layouts[b].id) != current,
        };
        if better {
            best = Some((i, score));
        }
    }
    let (src, score) = best?;
    if score == 0 {
        return None;
    }
    let dst = (src + 1) % layouts.len();
    let (from, to) = (&layouts[src], &layouts[dst]);
    Some(Fixed {
        text: convert(text, from, to),
        from: from.id,
        to: to.id,
    })
}

// ---------------------------------------------------------------------------
// Built-in tables

/// Scan codes of the main block, in the order of the rows below.
const ROWS: [&[u16]; 4] = [
    &[
        0x29, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D,
    ],
    &[
        0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x2B,
    ],
    &[
        0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28,
    ],
    &[0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35],
];
const SPACE: u16 = 0x39;

/// Build a layout from rows of per-key texts (plain and shifted).
fn from_rows(id: u64, plain: [&[&str]; 4], shifted: [&[&str]; 4]) -> Layout {
    let mut entries = vec![
        (KeyStroke::new(SPACE, Shift::None), " ".to_owned()),
        (KeyStroke::new(SPACE, Shift::Shift), " ".to_owned()),
    ];
    for (shift, rows) in [(Shift::None, plain), (Shift::Shift, shifted)] {
        for (scans, texts) in ROWS.iter().zip(rows) {
            for (&scan, &text) in scans.iter().zip(texts.iter()) {
                entries.push((KeyStroke::new(scan, shift), text.to_owned()));
            }
        }
    }
    Layout::new(id, entries)
}

fn split(s: &str) -> Vec<&str> {
    s.split(' ').collect()
}

impl Layout {
    /// `HKL` of US English (`00000409`).
    pub const US_ID: u64 = 0x0409_0409;
    /// `HKL` of Arabic (101) on Saudi Arabia (`00000401`).
    pub const ARABIC_ID: u64 = 0x0401_0401;

    /// US English (QWERTY).
    pub fn us() -> Self {
        let plain = [
            split("` 1 2 3 4 5 6 7 8 9 0 - ="),
            split("q w e r t y u i o p [ ] \\"),
            split("a s d f g h j k l ; '"),
            split("z x c v b n m , . /"),
        ];
        let shifted = [
            split("~ ! @ # $ % ^ & * ( ) _ +"),
            split("Q W E R T Y U I O P { } |"),
            split("A S D F G H J K L : \""),
            split("Z X C V B N M < > ?"),
        ];
        from_rows(
            Self::US_ID,
            [&plain[0], &plain[1], &plain[2], &plain[3]],
            [&shifted[0], &shifted[1], &shifted[2], &shifted[3]],
        )
    }

    /// Arabic (101), the default Arabic layout of Windows.
    pub fn arabic_101() -> Self {
        let plain = [
            split("ذ 1 2 3 4 5 6 7 8 9 0 - ="),
            split("ض ص ث ق ف غ ع ه خ ح ج د \\"),
            split("ش س ي ب ل ا ت ن م ك ط"),
            split("ئ ء ؤ ر لا ى ة و ز ظ"),
        ];
        let shifted = [
            split("\u{0651} ! @ # $ % ^ & * ) ( _ +"),
            split("\u{064E} \u{064B} \u{064F} \u{064C} لإ إ ‘ ÷ × ؛ < > |"),
            split("\u{0650} \u{064D} ] [ لأ أ ـ ، / : \""),
            split("~ \u{0652} } { لآ آ ’ , . ؟"),
        ];
        from_rows(
            Self::ARABIC_ID,
            [&plain[0], &plain[1], &plain[2], &plain[3]],
            [&shifted[0], &shifted[1], &shifted[2], &shifted[3]],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> Vec<Layout> {
        vec![Layout::us(), Layout::arabic_101()]
    }

    #[test]
    fn the_example_from_the_issue() {
        let fixed = fix("dukd hgpdk hkh [hgs h;jf fhguvfd", &pair(), None).expect("fixed");
        assert_eq!(fixed.text, "يعني الحين انا جالس اكتب بالعربي");
        assert_eq!((fixed.from, fixed.to), (Layout::US_ID, Layout::ARABIC_ID));
    }

    #[test]
    fn arabic_back_to_english() {
        let fixed = fix("سفشقف", &pair(), None).expect("fixed");
        assert_eq!(fixed.text, "start");
        assert_eq!((fixed.from, fixed.to), (Layout::ARABIC_ID, Layout::US_ID));
        // Shift+S is kasratan in Arabic (101): the same keys type "Start".
        assert_eq!(fix("ٍفشقف", &pair(), None).expect("fixed").text, "Start");
        assert_eq!(
            fix("اثممخ صخقمي", &pair(), None).expect("fixed").text,
            "hello world"
        );
    }

    #[test]
    fn multi_character_keys() {
        let (us, ar) = (Layout::us(), Layout::arabic_101());
        assert_eq!(convert("b", &us, &ar), "لا");
        assert_eq!(convert("TGB", &us, &ar), "لإلألآ");
        // Reverse direction takes the longest match first.
        assert_eq!(convert("لا", &ar, &us), "b");
        assert_eq!(convert("لإلألآ", &ar, &us), "TGB");
        assert_eq!(convert("سلام", &ar, &us), "sbl");
        assert_eq!(convert("ل", &ar, &us), "g");
    }

    #[test]
    fn keeps_what_cannot_be_mapped() {
        let (us, ar) = (Layout::us(), Layout::arabic_101());
        assert_eq!(
            convert("hello\r\n\tworld 123", &us, &ar),
            "اثممخ\r\n\tصخقمي 123"
        );
        assert_eq!(convert("€", &us, &ar), "€");
    }

    #[test]
    fn source_is_the_best_covering_layout() {
        let layouts = pair();
        // Mixed text: tie on letters, the current layout wins.
        let t = "abc ابت";
        assert_eq!(
            fix(t, &layouts, Some(Layout::ARABIC_ID)).map(|f| f.from),
            Some(Layout::ARABIC_ID)
        );
        assert_eq!(
            fix(t, &layouts, Some(Layout::US_ID)).map(|f| f.from),
            Some(Layout::US_ID)
        );
        // Nothing typeable, or only one layout.
        assert_eq!(fix("€€", &layouts, None), None);
        assert_eq!(fix("abc", &layouts[..1], None), None);
    }

    #[test]
    fn three_layouts_rotate() {
        // A toy "Russian-like" layout on the same keys.
        let ru = Layout::new(
            0x0419_0419,
            [
                (KeyStroke::new(0x10, Shift::None), "й".to_owned()),
                (KeyStroke::new(0x11, Shift::None), "ц".to_owned()),
            ],
        );
        let layouts = vec![Layout::us(), Layout::arabic_101(), ru];
        // US → next is Arabic.
        assert_eq!(fix("qw", &layouts, None).map(|f| f.text), Some("ضص".into()));
        // Arabic → next is the third layout.
        assert_eq!(fix("ضص", &layouts, None).map(|f| f.text), Some("йц".into()));
        // Last → wraps to the first.
        assert_eq!(fix("йц", &layouts, None).map(|f| f.text), Some("qw".into()));
    }

    #[test]
    fn prefers_plain_keys_for_reverse_lookup() {
        let l = Layout::new(
            1,
            [
                (KeyStroke::new(0x02, Shift::Shift), "x".to_owned()),
                (KeyStroke::new(0x03, Shift::None), "x".to_owned()),
                (KeyStroke::new(0x04, Shift::None), "\u{1b}".to_owned()),
            ],
        );
        assert_eq!(l.key_for("x"), Some(KeyStroke::new(0x03, Shift::None)));
        assert_eq!(l.key_for("\u{1b}"), None, "control characters are ignored");
    }
}
