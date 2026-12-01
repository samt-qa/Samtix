//! The replacement template: literal text, `$1` captures, `${...}` counters
//! and `$YYYY`... date variables, parsed once and rendered per item.
//!
//! Ported from PowerRename `lib/Enumerating.cpp` (`parseEnumOptions`,
//! `Enumerator`: `${start=N,increment=N,padding=N}`, defaults start 0,
//! increment 1, no padding) and `lib/Helpers.cpp` (`GetDatedFileName`; a `$`
//! escaped as `$$` is not a variable).

use crate::datetime::{DATE_TOKENS, DatePart, LocalDateTime, format_part};
use crate::options::DateNames;

/// Longest padding honoured (PowerRename caps it at `MAX_PATH`).
const MAX_PADDING: usize = 255;

/// One `${...}` counter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counter {
    pub start: i64,
    pub increment: i64,
    pub padding: usize,
}

impl Default for Counter {
    fn default() -> Self {
        Self {
            start: 0,
            increment: 1,
            padding: 0,
        }
    }
}

impl Counter {
    /// Parse the text between `${` and `}`: `start=1,increment=2,padding=3`
    /// in any order, any subset. Unknown keys are ignored like in PowerRename.
    pub fn parse(body: &str) -> Counter {
        let mut c = Counter::default();
        for part in body.split(',') {
            let Some((k, v)) = part.split_once('=') else {
                continue;
            };
            let v = v.trim();
            match k.trim() {
                "start" => {
                    if let Ok(n) = v.parse() {
                        c.start = n;
                    }
                }
                "increment" => {
                    if let Ok(n) = v.parse() {
                        c.increment = n;
                    }
                }
                "padding" => {
                    if let Ok(n) = v.parse::<usize>() {
                        c.padding = n.min(MAX_PADDING);
                    }
                }
                _ => {}
            }
        }
        c
    }

    pub fn value(&self, index: u64) -> i64 {
        let i = i64::try_from(index).unwrap_or(i64::MAX);
        self.start.saturating_add(i.saturating_mul(self.increment))
    }

    pub fn format(&self, index: u64) -> String {
        format!("{:0width$}", self.value(index), width = self.padding)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    Text(String),
    /// `$1`, `${2}`, `${name}`: a regex capture (regex mode only). Holds the
    /// original spelling for literal mode.
    Group {
        name: String,
        raw: String,
    },
    Counter(Counter),
    Date {
        part: DatePart,
        raw: &'static str,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Template {
    tokens: Vec<Token>,
}

fn push_text(tokens: &mut Vec<Token>, s: &str) {
    if let Some(Token::Text(t)) = tokens.last_mut() {
        t.push_str(s);
    } else {
        tokens.push(Token::Text(s.to_owned()));
    }
}

fn is_group_name(s: &str) -> bool {
    !s.is_empty()
        && (s.chars().all(|c| c.is_ascii_digit())
            || (s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')))
}

impl Template {
    pub fn parse(src: &str, regex_mode: bool) -> Template {
        let mut tokens = Vec::new();
        let mut rest = src;
        while let Some(pos) = rest.find('$') {
            push_text(&mut tokens, &rest[..pos]);
            let after = &rest[pos + 1..];
            // `$$` → a literal `$`.
            if let Some(tail) = after.strip_prefix('$') {
                push_text(&mut tokens, "$");
                rest = tail;
                continue;
            }
            // `${...}`: counter (empty or `key=value`), else a named capture.
            if let Some(inner) = after.strip_prefix('{')
                && let Some(end) = inner.find('}')
            {
                let body = &inner[..end];
                let raw = &rest[pos..pos + 3 + end];
                if body.trim().is_empty() || body.contains('=') {
                    tokens.push(Token::Counter(Counter::parse(body)));
                    rest = &inner[end + 1..];
                    continue;
                }
                if regex_mode && is_group_name(body) {
                    tokens.push(Token::Group {
                        name: body.to_owned(),
                        raw: raw.to_owned(),
                    });
                    rest = &inner[end + 1..];
                    continue;
                }
            }
            // `$0`..`$9`: one digit, as in PowerRename.
            if let Some(d) = after.chars().next().filter(char::is_ascii_digit) {
                if regex_mode {
                    tokens.push(Token::Group {
                        name: d.to_string(),
                        raw: format!("${d}"),
                    });
                } else {
                    push_text(&mut tokens, &rest[pos..pos + 2]);
                }
                rest = &after[1..];
                continue;
            }
            // Date variables.
            if let Some((raw, part)) = DATE_TOKENS.iter().find(|(t, _)| after.starts_with(t)) {
                tokens.push(Token::Date { part: *part, raw });
                rest = &after[raw.len()..];
                continue;
            }
            push_text(&mut tokens, "$");
            rest = after;
        }
        push_text(&mut tokens, rest);
        Template { tokens }
    }

    /// Render for one item. In `regex_syntax` mode the result is a `regex`
    /// replacement string (`$` escaped, captures as `${n}`); otherwise it is
    /// the final literal text.
    pub fn render(
        &self,
        index: u64,
        time: Option<&LocalDateTime>,
        names: DateNames,
        regex_syntax: bool,
    ) -> String {
        let mut out = String::new();
        let text = |out: &mut String, s: &str| {
            if regex_syntax {
                out.push_str(&s.replace('$', "$$"));
            } else {
                out.push_str(s);
            }
        };
        for t in &self.tokens {
            match t {
                Token::Text(s) => text(&mut out, s),
                Token::Group { name, raw } => {
                    if regex_syntax {
                        out.push_str("${");
                        out.push_str(name);
                        out.push('}');
                    } else {
                        out.push_str(raw);
                    }
                }
                Token::Counter(c) => out.push_str(&c.format(index)),
                Token::Date { part, raw } => match time {
                    Some(t) => {
                        let mut s = String::new();
                        format_part(*part, t, names, &mut s);
                        text(&mut out, &s);
                    }
                    None => {
                        text(&mut out, "$");
                        out.push_str(raw);
                    }
                },
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(src: &str, index: u64) -> String {
        Template::parse(src, false).render(index, None, DateNames::En, false)
    }

    #[test]
    fn counter_defaults_match_powerrename() {
        assert_eq!(Counter::parse(""), Counter::default());
        assert_eq!(lit("img_${}", 0), "img_0");
        assert_eq!(lit("img_${}", 4), "img_4");
    }

    #[test]
    fn counter_options() {
        let c = Counter::parse("start=1,increment=1,padding=3");
        assert_eq!(c.format(0), "001");
        assert_eq!(c.format(41), "042");
        let c = Counter::parse("padding=2, increment=5 ,start=10");
        assert_eq!(c.format(2), "20");
        let c = Counter::parse("start=-3,increment=2");
        assert_eq!(c.format(0), "-3");
        assert_eq!(c.format(3), "3");
        let c = Counter::parse("increment=-1,start=3,padding=2");
        assert_eq!(c.format(4), "-1");
        // Garbage is ignored, padding is capped.
        let c = Counter::parse("start=x,foo=1,padding=99999");
        assert_eq!(c.start, 0);
        assert_eq!(c.padding, MAX_PADDING);
    }

    #[test]
    fn several_counters_share_the_index() {
        assert_eq!(
            lit("${start=1}-${start=100,increment=10,padding=4}", 2),
            "3-0120"
        );
    }

    #[test]
    fn dollar_escapes_and_literals() {
        assert_eq!(lit("a$$b", 0), "a$b");
        assert_eq!(lit("$$YYYY", 0), "$YYYY");
        assert_eq!(lit("price $", 0), "price $");
        assert_eq!(lit("$x", 0), "$x");
        // Unclosed brace is just text.
        assert_eq!(lit("${start=1", 0), "${start=1");
        // In literal mode captures are plain text.
        assert_eq!(lit("$1", 0), "$1");
    }

    #[test]
    fn regex_rendering() {
        let t = Template::parse("$2-$1 ${name} $$ ${start=7}", true);
        assert_eq!(
            t.render(0, None, DateNames::En, true),
            "${2}-${1} ${name} $$ 7"
        );
    }

    #[test]
    fn dates_render_or_stay() {
        let t = LocalDateTime {
            year: 2024,
            month: 12,
            day: 31,
            hour: 23,
            minute: 59,
            second: 58,
            millis: 999,
        };
        let tpl = Template::parse("$YYYY-$MM-$DD_$hh.$mm.$ss.$fff $HH$TT $tt $DDDD", false);
        assert_eq!(
            tpl.render(0, Some(&t), DateNames::En, false),
            "2024-12-31_23.59.58.999 11PM pm Tuesday"
        );
        // Without a time the variables are kept as typed.
        assert_eq!(
            Template::parse("$YYYY", false).render(0, None, DateNames::En, false),
            "$YYYY"
        );
        // Longest token wins: $MMMM before $MM.
        assert_eq!(
            Template::parse("$MMMM $MMM $M", false).render(0, Some(&t), DateNames::Ar, false),
            "ديسمبر ديسمبر 12"
        );
    }
}
