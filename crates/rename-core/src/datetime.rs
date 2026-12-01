//! Local date and time of a file, handed in by the caller (the core never
//! asks the OS), and the `$YYYY`... variables from PowerRename
//! (`lib/Helpers.cpp`, `GetDatedFileName`).

use serde::{Deserialize, Serialize};

use crate::options::DateNames;

/// A civil date-time in the user's time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LocalDateTime {
    pub year: i32,
    /// 1-12
    pub month: u8,
    /// 1-31
    pub day: u8,
    /// 0-23
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub millis: u16,
}

impl LocalDateTime {
    pub const fn new(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> Self {
        Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            millis: 0,
        }
    }

    /// 0 = Sunday ... 6 = Saturday (Sakamoto's method, proleptic Gregorian).
    pub fn weekday(&self) -> usize {
        const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let m = usize::from(self.month.clamp(1, 12)) - 1;
        let y = if self.month < 3 {
            self.year - 1
        } else {
            self.year
        };
        let d = i32::from(self.day);
        let w =
            (y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + T[m] + d).rem_euclid(7);
        // rem_euclid(7) is in 0..7.
        usize::try_from(w).unwrap_or(0)
    }
}

/// Date variables, longest first within each letter so that `$YYYY` wins
/// over `$YY` and `$Y` (same order as PowerRename).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatePart {
    Year4,
    Year2,
    Year1,
    MonthName,
    MonthAbbr,
    Month2,
    Month1,
    DayName,
    DayAbbr,
    Day2,
    Day1,
    Hour12x2,
    Hour12x1,
    AmPmUpper,
    AmPmLower,
    Hour24x2,
    Hour24x1,
    Minute2,
    Minute1,
    Second2,
    Second1,
    Millis3,
    Millis2,
    Millis1,
}

pub(crate) const DATE_TOKENS: &[(&str, DatePart)] = &[
    ("YYYY", DatePart::Year4),
    ("YY", DatePart::Year2),
    ("Y", DatePart::Year1),
    ("MMMM", DatePart::MonthName),
    ("MMM", DatePart::MonthAbbr),
    ("MM", DatePart::Month2),
    ("M", DatePart::Month1),
    ("DDDD", DatePart::DayName),
    ("DDD", DatePart::DayAbbr),
    ("DD", DatePart::Day2),
    ("D", DatePart::Day1),
    ("HH", DatePart::Hour12x2),
    ("H", DatePart::Hour12x1),
    ("TT", DatePart::AmPmUpper),
    ("tt", DatePart::AmPmLower),
    ("hh", DatePart::Hour24x2),
    ("h", DatePart::Hour24x1),
    ("mm", DatePart::Minute2),
    ("m", DatePart::Minute1),
    ("ss", DatePart::Second2),
    ("s", DatePart::Second1),
    ("fff", DatePart::Millis3),
    ("ff", DatePart::Millis2),
    ("f", DatePart::Millis1),
];

const MONTHS_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const MONTHS_AR: [&str; 12] = [
    "يناير",
    "فبراير",
    "مارس",
    "أبريل",
    "مايو",
    "يونيو",
    "يوليو",
    "أغسطس",
    "سبتمبر",
    "أكتوبر",
    "نوفمبر",
    "ديسمبر",
];
const DAYS_EN: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const DAYS_AR: [&str; 7] = [
    "الأحد",
    "الاثنين",
    "الثلاثاء",
    "الأربعاء",
    "الخميس",
    "الجمعة",
    "السبت",
];

fn month_name(t: &LocalDateTime, names: DateNames) -> &'static str {
    let i = usize::from(t.month.clamp(1, 12)) - 1;
    match names {
        DateNames::En => MONTHS_EN[i],
        DateNames::Ar => MONTHS_AR[i],
    }
}

fn day_name(t: &LocalDateTime, names: DateNames) -> &'static str {
    let i = t.weekday();
    match names {
        DateNames::En => DAYS_EN[i],
        DateNames::Ar => DAYS_AR[i],
    }
}

/// English abbreviations are the first three letters ("Jan", "Sun"); Arabic
/// has no customary abbreviations, so the full name is used.
fn abbr(name: &'static str, names: DateNames) -> &'static str {
    match names {
        DateNames::En => name.get(..3).unwrap_or(name),
        DateNames::Ar => name,
    }
}

pub(crate) fn format_part(part: DatePart, t: &LocalDateTime, names: DateNames, out: &mut String) {
    use std::fmt::Write;
    let hour12 = match t.hour % 12 {
        0 => 12,
        h => h,
    };
    // Writing to a String cannot fail.
    let _ = match part {
        DatePart::Year4 => write!(out, "{:04}", t.year),
        DatePart::Year2 => write!(out, "{:02}", t.year.rem_euclid(100)),
        DatePart::Year1 => write!(out, "{}", t.year.rem_euclid(10)),
        DatePart::MonthName => write!(out, "{}", month_name(t, names)),
        DatePart::MonthAbbr => write!(out, "{}", abbr(month_name(t, names), names)),
        DatePart::Month2 => write!(out, "{:02}", t.month),
        DatePart::Month1 => write!(out, "{}", t.month),
        DatePart::DayName => write!(out, "{}", day_name(t, names)),
        DatePart::DayAbbr => write!(out, "{}", abbr(day_name(t, names), names)),
        DatePart::Day2 => write!(out, "{:02}", t.day),
        DatePart::Day1 => write!(out, "{}", t.day),
        DatePart::Hour12x2 => write!(out, "{hour12:02}"),
        DatePart::Hour12x1 => write!(out, "{hour12}"),
        DatePart::AmPmUpper => out.write_str(if t.hour < 12 { "AM" } else { "PM" }),
        DatePart::AmPmLower => out.write_str(if t.hour < 12 { "am" } else { "pm" }),
        DatePart::Hour24x2 => write!(out, "{:02}", t.hour),
        DatePart::Hour24x1 => write!(out, "{}", t.hour),
        DatePart::Minute2 => write!(out, "{:02}", t.minute),
        DatePart::Minute1 => write!(out, "{}", t.minute),
        DatePart::Second2 => write!(out, "{:02}", t.second),
        DatePart::Second1 => write!(out, "{}", t.second),
        DatePart::Millis3 => write!(out, "{:03}", t.millis),
        DatePart::Millis2 => write!(out, "{:02}", t.millis / 10),
        DatePart::Millis1 => write!(out, "{}", t.millis / 100),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weekdays() {
        // 2026-12-01 is a Tuesday, 2000-01-01 a Saturday, 2024-02-29 a Thursday.
        assert_eq!(LocalDateTime::new(2026, 12, 1, 0, 0, 0).weekday(), 2);
        assert_eq!(LocalDateTime::new(2000, 1, 1, 0, 0, 0).weekday(), 6);
        assert_eq!(LocalDateTime::new(2024, 2, 29, 0, 0, 0).weekday(), 4);
        assert_eq!(LocalDateTime::new(1970, 1, 1, 0, 0, 0).weekday(), 4);
    }

    #[test]
    fn parts() {
        let t = LocalDateTime {
            year: 2026,
            month: 3,
            day: 7,
            hour: 0,
            minute: 5,
            second: 9,
            millis: 42,
        };
        let f = |p, n| {
            let mut s = String::new();
            format_part(p, &t, n, &mut s);
            s
        };
        assert_eq!(f(DatePart::Year4, DateNames::En), "2026");
        assert_eq!(f(DatePart::Year2, DateNames::En), "26");
        assert_eq!(f(DatePart::Year1, DateNames::En), "6");
        assert_eq!(f(DatePart::MonthName, DateNames::En), "March");
        assert_eq!(f(DatePart::MonthAbbr, DateNames::En), "Mar");
        assert_eq!(f(DatePart::MonthName, DateNames::Ar), "مارس");
        assert_eq!(f(DatePart::Month2, DateNames::En), "03");
        assert_eq!(f(DatePart::Month1, DateNames::En), "3");
        assert_eq!(f(DatePart::DayName, DateNames::En), "Saturday");
        assert_eq!(f(DatePart::DayAbbr, DateNames::En), "Sat");
        assert_eq!(f(DatePart::DayName, DateNames::Ar), "السبت");
        assert_eq!(f(DatePart::Day2, DateNames::En), "07");
        assert_eq!(f(DatePart::Hour12x2, DateNames::En), "12");
        assert_eq!(f(DatePart::AmPmUpper, DateNames::En), "AM");
        assert_eq!(f(DatePart::Hour24x2, DateNames::En), "00");
        assert_eq!(f(DatePart::Minute2, DateNames::En), "05");
        assert_eq!(f(DatePart::Second1, DateNames::En), "9");
        assert_eq!(f(DatePart::Millis3, DateNames::En), "042");
        assert_eq!(f(DatePart::Millis2, DateNames::En), "04");
        assert_eq!(f(DatePart::Millis1, DateNames::En), "0");
    }
}
