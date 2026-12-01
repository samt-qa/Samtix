//! Arabic → Latin transliteration in a simple, readable scheme (no
//! diacritics, ASCII only), meant for names, file names and chat:
//! `محمد` → `mhmd`, `مُحَمَّد` → `muhammad`, `الحين` → `al-hin`.
//!
//! Short vowels exist only when the text has tashkeel; long vowels come from
//! `ا و ي`. Shadda doubles the consonant, `ال` at the start of a word becomes
//! `al-`. Arabic punctuation and digits become their Latin forms.

use crate::arabic::{DigitStyle, convert_digit};

fn is_arabic_letter(c: char) -> bool {
    matches!(c, '\u{0621}'..='\u{064A}' | '\u{0671}'..='\u{06D3}')
}

fn is_mark(c: char) -> bool {
    matches!(c, '\u{064B}'..='\u{0652}' | '\u{0670}')
}

fn consonant(c: char) -> Option<&'static str> {
    Some(match c {
        'ب' => "b",
        'ت' => "t",
        'ث' => "th",
        'ج' => "j",
        'ح' => "h",
        'خ' => "kh",
        'د' => "d",
        'ذ' => "dh",
        'ر' => "r",
        'ز' => "z",
        'س' => "s",
        'ش' => "sh",
        'ص' => "s",
        'ض' => "d",
        'ط' => "t",
        'ظ' => "z",
        'ع' => "'",
        'غ' => "gh",
        'ف' | 'ڤ' => "f",
        'ق' => "q",
        'ك' | 'ک' => "k",
        'گ' => "g",
        'ل' => "l",
        'م' => "m",
        'ن' => "n",
        'ه' => "h",
        'پ' => "p",
        'چ' => "ch",
        'ژ' => "zh",
        'ء' | 'ؤ' | 'ئ' => "'",
        _ => return None,
    })
}

/// Transliterate `s`. Characters that are not Arabic pass through.
pub fn to_latin(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let next = chars.get(i + 1).copied();
        let word_start = !prev.is_some_and(|p| is_arabic_letter(p) || is_mark(p) || p == 'ـ');
        let word_end = !next.is_some_and(|n| is_arabic_letter(n) || is_mark(n) || n == 'ـ');
        // `ال` + at least one more letter at the start of a word.
        if word_start
            && matches!(c, 'ا' | 'أ' | 'ٱ')
            && next == Some('ل')
            && chars.get(i + 2).is_some_and(|&n| is_arabic_letter(n))
        {
            out.push_str("al-");
            i += 2;
            // Sukun on the lam.
            if chars.get(i) == Some(&'\u{0652}') {
                i += 1;
            }
            continue;
        }
        let followed_by_vowel = next.is_some_and(|n| {
            matches!(
                n,
                'ا' | 'ى' | '\u{064E}' | '\u{064F}' | '\u{0650}' | '\u{064B}'..='\u{064D}'
            )
        });
        match c {
            'ا' | 'ٱ' => out.push('a'),
            'أ' => out.push('a'),
            'إ' => out.push('i'),
            'آ' => out.push_str("aa"),
            'ى' => out.push('a'),
            'ة' => out.push(if word_end { 'a' } else { 't' }),
            'و' => out.push(if word_start || followed_by_vowel {
                'w'
            } else {
                'u'
            }),
            'ي' | 'ی' => out.push(if word_start || followed_by_vowel {
                'y'
            } else {
                'i'
            }),
            // A short vowel before its own long vowel is written once.
            '\u{064E}' if matches!(next, Some('ا' | 'ى')) => {}
            '\u{064F}' if next == Some('و') => {}
            '\u{0650}' if next == Some('ي') => {}
            '\u{064E}' => out.push('a'),
            '\u{064F}' => out.push('u'),
            '\u{0650}' => out.push('i'),
            '\u{064B}' => out.push_str("an"),
            '\u{064C}' => out.push_str("un"),
            '\u{064D}' => out.push_str("in"),
            '\u{0670}' => out.push('a'),
            // Shadda: double the consonant it sits on (other marks may come
            // first: canonical order puts fatha before shadda).
            '\u{0651}' => {
                let base = chars[..i].iter().rev().find(|&&p| !is_mark(p));
                if let Some(p) = base.and_then(|&p| consonant(p)) {
                    // Doubled before the vowel already written: `mma`, not `mam`.
                    let vowel_written = matches!(prev, Some('\u{064E}' | '\u{064F}' | '\u{0650}'));
                    if vowel_written {
                        let vowel = out.pop();
                        out.push_str(p);
                        out.extend(vowel);
                    } else {
                        out.push_str(p);
                    }
                }
            }
            '\u{0652}' | 'ـ' => {}
            '،' => out.push(','),
            '؛' => out.push(';'),
            '؟' => out.push('?'),
            '٪' => out.push('%'),
            '«' => out.push('"'),
            '»' => out.push('"'),
            _ => match consonant(c) {
                Some(l) => out.push_str(l),
                None => out.push(convert_digit(c, DigitStyle::Latin)),
            },
        }
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unvocalized() {
        assert_eq!(to_latin("محمد"), "mhmd");
        assert_eq!(to_latin("يعني الحين انا جالس"), "y'ni al-hin ana jals");
        assert_eq!(to_latin("سلام"), "slam");
        assert_eq!(to_latin("مدرسة"), "mdrsa");
        assert_eq!(to_latin("شكرا، كيف حالك؟"), "shkra, kif halk?");
        assert_eq!(to_latin("وليد"), "wlid");
    }

    #[test]
    fn vocalized() {
        assert_eq!(to_latin("مُحَمَّد"), "muhammad");
        assert_eq!(to_latin("كِتَابٌ"), "kitabun");
        // Shadda before or after the vowel mark.
        let shadda_first = "\u{0645}\u{064F}\u{062D}\u{064E}\u{0645}\u{0651}\u{064E}\u{062F}";
        let fatha_first = "\u{0645}\u{064F}\u{062D}\u{064E}\u{0645}\u{064E}\u{0651}\u{062F}";
        assert_eq!(to_latin(shadda_first), "muhammad");
        assert_eq!(to_latin(fatha_first), "muhammad");
        assert_eq!(to_latin("نُور"), "nur");
    }

    #[test]
    fn digits_and_latin_pass_through() {
        assert_eq!(to_latin("غرفة ١٢ Room"), "ghrfa 12 Room");
        assert_eq!(to_latin("Hello"), "Hello");
    }
}
