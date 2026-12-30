//! Calculates with dates for what is typed in quick search: `days until 24 dec`, `today + 90 days`.
//!
//! Only whole days, so that nobody has to think about time zones.

use super::files::LocalTime;

/// Longer texts are nothing that somebody types.
const LONGEST: usize = 80;
/// Before, other calendars were used, and later years have five digits.
const YEARS: std::ops::RangeInclusive<i32> = 1583..=9999;

const MONTHS: [&str; 12] = [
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
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// A day of the calendar. The months and days count from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Day {
    year: i32,
    month: u8,
    day: u8,
}

impl Day {
    fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let fits = YEARS.contains(&year)
            && (1..=12).contains(&month)
            && (1..=length(year, month)).contains(&day);
        fits.then_some(Self { year, month, day })
    }

    /// Days since a day long ago. A year begins in March here, so that the leap day is the last one.
    fn number(self) -> i64 {
        let (year, month) = match self.month {
            3.. => (i64::from(self.year), i64::from(self.month) - 3),
            _ => (i64::from(self.year) - 1, i64::from(self.month) + 9),
        };
        let leap_days = year / 4 - year / 100 + year / 400;
        year * 365 + leap_days + (month * 153 + 2) / 5 + i64::from(self.day) - 1
    }

    fn from_number(number: i64) -> Option<Self> {
        // The year is about right, and then exactly.
        let guess = i32::try_from(number * 400 / 146_097).ok()?;
        let year = (guess - 1..=guess + 1)
            .rev()
            .find(|year| first(*year).is_some_and(|first| first <= number))?;
        let mut left = u16::try_from(number - first(year)?).ok()?;
        for month in 1..=12 {
            let days = u16::from(length(year, month));
            if left < days {
                return Self::new(year, month, left as u8 + 1);
            }
            left -= days;
        }
        None
    }

    fn weekday(self) -> usize {
        // 1 January 2024 was a Monday.
        const MONDAY: Day = Day {
            year: 2024,
            month: 1,
            day: 1,
        };
        (self.number() - MONDAY.number()).rem_euclid(7) as usize
    }

    fn later(self, step: Step) -> Option<Self> {
        let months = match step.unit {
            Unit::Day => return Self::from_number(self.number() + step.count),
            Unit::Week => return Self::from_number(self.number() + step.count * 7),
            Unit::Month => step.count,
            Unit::Year => step.count * 12,
        };
        let months = i64::from(self.year) * 12 + i64::from(self.month) - 1 + months;
        let year = i32::try_from(months.div_euclid(12)).ok()?;
        let month = months.rem_euclid(12) as u8 + 1;
        // A month after 31 January is the last day of February.
        Self::new(year, month, self.day.min(length(year, month)))
    }

    fn written(self) -> String {
        format!(
            "{}, {} {} {}",
            WEEKDAYS[self.weekday()],
            self.day,
            MONTHS[usize::from(self.month) - 1],
            self.year
        )
    }
}

/// The number of 1 January.
fn first(year: i32) -> Option<i64> {
    YEARS.contains(&year).then(|| {
        let day = Day {
            year,
            month: 1,
            day: 1,
        };
        day.number()
    })
}

/// How many days a month has.
fn length(year: i32, month: u8) -> u8 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

#[derive(Clone, Copy)]
enum Unit {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Copy)]
struct Step {
    count: i64,
    unit: Unit,
}

/// A date as it was typed.
#[derive(Clone, Copy)]
enum When {
    On(Day),
    /// Without a year.
    Yearly(u8, u8),
    Weekly(usize),
}

impl When {
    /// The next one. A date can be the day itself, but `friday` on a Friday is the one in a week.
    fn from(self, day: Day) -> Option<Day> {
        match self {
            Self::On(day) => Some(day),
            // There can be eight years between two leap days.
            Self::Yearly(month, date) => (day.year..=day.year + 8)
                .filter_map(|year| Day::new(year, month, date))
                .find(|found| found.number() >= day.number()),
            Self::Weekly(weekday) => {
                let days = (weekday + 6 - day.weekday()) % 7 + 1;
                Day::from_number(day.number() + days as i64)
            }
        }
    }

    /// The last one.
    fn until(self, day: Day) -> Option<Day> {
        match self {
            Self::On(day) => Some(day),
            Self::Yearly(month, date) => (day.year - 8..=day.year)
                .rev()
                .filter_map(|year| Day::new(year, month, date))
                .find(|found| found.number() <= day.number()),
            Self::Weekly(weekday) => {
                let days = (day.weekday() + 6 - weekday) % 7 + 1;
                Day::from_number(day.number() - days as i64)
            }
        }
    }
}

/// What comes out, and what else to say about it, such as the year that was meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub text: String,
    pub note: Option<String>,
}

impl Answer {
    fn day(day: Day) -> Self {
        Self {
            text: day.written(),
            note: None,
        }
    }

    fn span(from: Day, to: Day, in_weeks: bool, named: Day) -> Self {
        let days = to.number() - from.number();
        let sign = if days < 0 { "-" } else { "" };
        let size = days.unsigned_abs();
        let text = match (size / 7, size % 7) {
            (weeks, 0) if in_weeks => many(weeks, "week"),
            (weeks, days) if in_weeks && weeks > 0 => {
                format!("{} and {}", many(weeks, "week"), many(days, "day"))
            }
            _ => many(size, "day"),
        };
        Self {
            text: format!("{sign}{text}"),
            note: Some(named.written()),
        }
    }
}

fn many(count: u64, name: &str) -> String {
    let end = if count == 1 { "" } else { "s" };
    format!("{count} {name}{end}")
}

/// Nothing if this is no question about dates.
pub fn answer(text: &str, now: LocalTime) -> Option<Answer> {
    if text.len() > LONGEST {
        return None;
    }
    let today = Day::new(now.year, now.month, now.day)?;
    let words = split(text);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    match &*words {
        [unit @ ("day" | "days" | "week" | "weeks"), how, rest @ ..] => {
            let in_weeks = unit.starts_with('w');
            match *how {
                "until" | "till" | "to" => {
                    let day = when(rest, today)?.from(today)?;
                    Some(Answer::span(today, day, in_weeks, day))
                }
                "since" => {
                    let day = when(rest, today)?.until(today)?;
                    Some(Answer::span(day, today, in_weeks, day))
                }
                "between" | "from" => {
                    let middle = rest.iter().position(|word| ["and", "to"].contains(word))?;
                    let from = when(&rest[..middle], today)?.from(today)?;
                    let to = when(&rest[middle + 1..], today)?.from(from)?;
                    Some(Answer::span(from, to, in_weeks, to))
                }
                _ => None,
            }
        }
        ["in", rest @ ..] => go(today, &steps(rest)?, 1).map(Answer::day),
        [rest @ .., "ago"] => go(today, &steps(rest)?, -1).map(Answer::day),
        _ => {
            let relation = words
                .iter()
                .position(|word| ["from", "after", "before"].contains(word));
            if let Some(at) = relation {
                let day = when(&words[at + 1..], today)?.from(today)?;
                let sign = if words[at] == "before" { -1 } else { 1 };
                return go(day, &steps(&words[..at])?, sign).map(Answer::day);
            }
            let Some(at) = words.iter().position(|word| ["+", "-"].contains(word)) else {
                return alone(&words, today);
            };
            let from = when(&words[..at], today)?.from(today)?;
            if words[at] == "-"
                && let Some(other) = when(&words[at + 1..], today)
            {
                let other = other.until(from)?;
                return Some(Answer::span(other, from, false, other));
            }
            go(from, &steps(&words[at..])?, 1).map(Answer::day)
        }
    }
}

/// Which weekday a date is. The name of a weekday or a month alone is rather the name of a program.
fn alone(words: &[&str], today: Day) -> Option<Answer> {
    match when(words, today)? {
        When::Weekly(_) => None,
        when => when.from(today).map(Answer::day),
    }
}

/// The words, in small letters, and each `+` and `-` between them.
fn split(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace('−', "-");
    let mut words = vec![String::new()];
    let letters: Vec<char> = text.chars().collect();
    for (at, &letter) in letters.iter().enumerate() {
        let is_digit = |at: usize| letters.get(at).is_some_and(char::is_ascii_digit);
        // In 2026-12-24 it is no minus.
        let is_in_date = letter == '-' && at > 0 && is_digit(at - 1) && is_digit(at + 1);
        match letter {
            '+' | '-' if !is_in_date => words.extend([letter.to_string(), String::new()]),
            // 24. dec, and dec 24, 2027
            ',' | '.' => words.push(String::new()),
            _ if letter.is_whitespace() => words.push(String::new()),
            _ => words.last_mut().expect("never empty").push(letter),
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

fn when(words: &[&str], today: Day) -> Option<When> {
    match *words {
        ["today"] => Some(When::On(today)),
        ["tomorrow"] => Day::from_number(today.number() + 1).map(When::On),
        ["yesterday"] => Day::from_number(today.number() - 1).map(When::On),
        [word] => match named(word, &WEEKDAYS) {
            Some(weekday) => Some(When::Weekly(weekday)),
            None => iso(word).map(When::On),
        },
        [one, other] => {
            let (month, day) = month_and_day(one, other)?;
            // 2024 had a 29 February.
            Day::new(2024, month, day)?;
            Some(When::Yearly(month, day))
        }
        [one, other, year] if year.len() == 4 => {
            let (month, day) = month_and_day(one, other)?;
            Day::new(number(year)?, month, day).map(When::On)
        }
        _ => None,
    }
}

/// `24 dec` or `dec 24`, also as `24th`.
fn month_and_day(one: &str, other: &str) -> Option<(u8, u8)> {
    let both = |month: &str, day: &str| {
        let ends = ["st", "nd", "rd", "th"];
        let day = ends
            .iter()
            .find_map(|end| day.strip_suffix(end))
            .unwrap_or(day);
        Some((named(month, &MONTHS)? as u8 + 1, number(day)?))
    };
    both(one, other).or_else(|| both(other, one))
}

/// The place of a name, which can be short: `dec`, `sept`.
fn named(word: &str, names: &[&str]) -> Option<usize> {
    let fits = |name: &&str| word.len() >= 3 && name.to_lowercase().starts_with(word);
    names.iter().position(fits)
}

fn iso(word: &str) -> Option<Day> {
    let mut parts = word.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || year.len() != 4 {
        return None;
    }
    Day::new(number(year)?, number(month)?, number(day)?)
}

/// Only digits, without a sign.
fn number<T: std::str::FromStr>(word: &str) -> Option<T> {
    let is_number = word.bytes().all(|letter| letter.is_ascii_digit());
    is_number.then(|| word.parse().ok()).flatten()
}

/// `90 days`, `+ 2 weeks - 1 day`, `1 month and 3 days`.
fn steps(words: &[&str]) -> Option<Vec<Step>> {
    let mut steps = Vec::new();
    let mut rest = words;
    while !rest.is_empty() {
        let mut sign = 1;
        match rest {
            ["+", after @ ..] => rest = after,
            ["-", after @ ..] => (sign, rest) = (-1, after),
            ["and", after @ ..] if !steps.is_empty() => rest = after,
            // `today + 1 week 2 days` can only mean one thing, too.
            _ => {}
        }
        let [count, unit, after @ ..] = rest else {
            return None;
        };
        let count: u32 = match *count {
            "a" | "an" | "one" => 1,
            count => number(count)?,
        };
        let unit = match unit.strip_suffix('s').unwrap_or(unit) {
            "day" => Unit::Day,
            "week" => Unit::Week,
            "month" => Unit::Month,
            "year" => Unit::Year,
            _ => return None,
        };
        steps.push(Step {
            count: sign * i64::from(count),
            unit,
        });
        rest = after;
    }
    (!steps.is_empty()).then_some(steps)
}

fn go(from: Day, steps: &[Step], sign: i64) -> Option<Day> {
    steps.iter().try_fold(from, |day, step| {
        day.later(Step {
            count: step.count * sign,
            ..*step
        })
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// On Wednesday, 30 December 2026.
    fn ask(text: &str) -> Option<String> {
        full(text).map(|answer| answer.text)
    }

    fn full(text: &str) -> Option<Answer> {
        let now = LocalTime {
            year: 2026,
            month: 12,
            day: 30,
            hour: 18,
            minute: 0,
            second: 0,
        };
        answer(text, now)
    }

    #[test]
    fn it_counts_days() {
        for (text, result) in [
            ("days until 24 dec", "359 days"),
            ("Days until December 24", "359 days"),
            ("days till 31. Dec", "1 day"),
            ("days until 30 dec", "0 days"),
            ("days to 2027-12-24", "359 days"),
            ("days until dec 24, 2028", "725 days"),
            ("days until 29 feb", "426 days"),
            ("weeks until 24 dec", "51 weeks and 2 days"),
            ("weeks until 13 jan", "2 weeks"),
            ("weeks until friday", "2 days"),
            ("days until friday", "2 days"),
            ("days until wed", "7 days"),
            ("days since wed", "7 days"),
            ("days since 24 dec", "6 days"),
            ("days since 1st January", "363 days"),
            ("days since 2027-01-01", "-2 days"),
            ("days between 1 mar and 1 apr", "31 days"),
            ("days between 1 dec and 1 jan", "31 days"),
            ("days from 2024-02-01 to 2024-03-01", "29 days"),
            ("24 dec - today", "359 days"),
            ("today - 24 dec", "6 days"),
            ("2026-12-24 - 2026-12-01", "23 days"),
            ("2026-12-24-2026-12-01", "-"),
        ] {
            let result = (result != "-").then(|| result.to_owned());
            assert_eq!(ask(text), result, "{text}");
        }
        // The year that is meant is not left to be guessed.
        let note = full("days until 24 dec").unwrap().note;
        assert_eq!(note.as_deref(), Some("Friday, 24 December 2027"));
        let note = full("days since 24 dec").unwrap().note;
        assert_eq!(note.as_deref(), Some("Thursday, 24 December 2026"));
    }

    #[test]
    fn it_goes_to_other_days() {
        for (text, result) in [
            ("today", "Wednesday, 30 December 2026"),
            ("today + 90 days", "Tuesday, 30 March 2027"),
            ("today+90 days", "Tuesday, 30 March 2027"),
            ("today − 1 day", "Tuesday, 29 December 2026"),
            ("tomorrow + 1 week 1 day", "Friday, 8 January 2027"),
            ("today + 1 week - 1 day", "Tuesday, 5 January 2027"),
            ("in 2 weeks and 1 day", "Thursday, 14 January 2027"),
            ("3 months ago", "Wednesday, 30 September 2026"),
            ("a week from tomorrow", "Thursday, 7 January 2027"),
            ("2 weeks before 24 dec", "Friday, 10 December 2027"),
            ("10 days after 2027-02-20", "Tuesday, 2 March 2027"),
            // The last day of a shorter month.
            ("31 jan + 1 month", "Sunday, 28 February 2027"),
            ("2024-02-29 + 1 year", "Friday, 28 February 2025"),
            ("2024-02-29 - 4 years", "Saturday, 29 February 2020"),
            ("24 dec 2027", "Friday, 24 December 2027"),
            ("friday + 1 day", "Saturday, 2 January 2027"),
        ] {
            assert_eq!(ask(text).as_deref(), Some(result), "{text}");
        }
    }

    #[test]
    fn everything_else_is_no_date() {
        for text in [
            "",
            "may",
            "mon",
            "friday",
            "days",
            "days until",
            "days until christmas",
            "days until 30 feb",
            "days until 31 apr 2027",
            // Nobody knows which one is the month.
            "24/12/2027",
            "3/4",
            "24 12",
            "24 dec 27",
            "today + 90",
            "today + 9 hours",
            "today + 99999999999 days",
            "today + 4000000000 years",
            "today - 4000000000 days",
            "2027-13-01",
            "0001-01-01",
            "in",
            "ago",
            "+ 1 day",
            "-",
            "5 km in miles",
            "12 - 3",
            "+24 dec",
        ] {
            assert_eq!(ask(text), None, "{text}");
        }
    }

    #[test]
    fn every_day_has_one_number() {
        let first = Day::new(1583, 1, 1).unwrap();
        let last = Day::new(9999, 12, 31).unwrap();
        // 1 January 1583 was a Saturday, and 31 December 9999 will be a Friday.
        assert_eq!((first.weekday(), last.weekday()), (5, 4));
        let mut before = None;
        for number in first.number()..=last.number() {
            let day = Day::from_number(number).unwrap();
            assert_eq!(day.number(), number);
            let now = (day.year, day.month, day.day);
            assert!(before < Some(now));
            before = Some(now);
        }
        assert_eq!(Day::from_number(first.number() - 1), None);
        assert_eq!(Day::from_number(last.number() + 1), None);
        assert_eq!(Day::from_number(i64::MAX / 1000), None);
    }

    proptest! {
        #[test]
        fn nothing_breaks_it(text in "(days until |in |today|24|dec|-|\\+| |[0-9]{1,12}|\\PC){0,12}") {
            let _ = ask(&text);
        }
    }
}
