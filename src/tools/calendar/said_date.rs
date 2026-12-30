//! The month or the date Darren named, read from his own words.
//!
//! On the real model Gemma writes "January 5th" or only "friday" as `when`, and
//! never a day's number (calendar 09), so code reads the date and it wins over
//! what the model wrote.

use super::{CalendarArgs, dates::When};
use crate::features::control::words;

/// A month, or a date: a day's number with a month or a weekday.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SaidDate {
    when: When,
    day: Option<i8>,
}

/// Before a month alone, these make it one: not in "April's birthday" or "may I".
const BEFORE_A_MONTH: &[&str] = &[
    "in", "of", "this", "next", "for", "during", "until", "does", "whole", "all",
];
/// After "the 20th", these leave it a date: not in "the 20th floor".
const AFTER_A_DATE: &[&str] = &[
    "is",
    "at",
    "in",
    "free",
    "busy",
    "morning",
    "afternoon",
    "evening",
    "night",
    "please",
    "jarvis",
    "then",
    "or",
    "and",
    "look",
];
const ORDINALS: &[&str] = &[
    "first",
    "second",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "eighth",
    "ninth",
    "tenth",
    "eleventh",
    "twelfth",
    "thirteenth",
    "fourteenth",
    "fifteenth",
    "sixteenth",
    "seventeenth",
    "eighteenth",
    "nineteenth",
];

impl SaidDate {
    /// `None` when `prompt` names none, more than one, one with a year (which the
    /// tool takes none of) or one that is over ("last March").
    pub(crate) fn in_prompt(prompt: &str) -> Option<Self> {
        let words = words(prompt);
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        if words.iter().any(|word| is_year(word)) {
            return None;
        }
        let mut free = vec![true; words.len()];
        let mut found = Vec::new();
        // The fullest first, so that "Friday the 8th of January" is one date.
        for read in [month_at, weekday_at, day_at] {
            for at in 0..words.len() {
                if let Some((date, from, to)) = read(&words, at)
                    && free[from..to].iter().all(|free| *free)
                {
                    free[from..to].fill(false);
                    if from > 0 && words[from - 1] == "last" {
                        return None;
                    }
                    found.push(date);
                }
            }
        }
        found.dedup();
        match found[..] {
            [date] => Some(date),
            _ => None,
        }
    }

    pub(super) fn put_in(self, args: &mut CalendarArgs) {
        args.when = Some(self.when);
        args.day = self.day;
    }
}

/// What is named, and the words from and up to which it is.
type Read = Option<(SaidDate, usize, usize)>;

/// A month at `at`, with a day before or after it: "January 5th", "the 5th of
/// January", "the 5th of next month", "in March".
fn month_at(words: &[&str], at: usize) -> Read {
    let (when, end) = match words[at..] {
        ["this", "month", ..] => (When::ThisMonth, at + 2),
        ["next", "month", ..] => (When::NextMonth, at + 2),
        [name, ..] => (month(name)?, at + 1),
        [] => return None,
    };
    let after = end + usize::from(words.get(end) == Some(&"the"));
    if let Some((day, _, to)) = day_number(words, after) {
        return Some((
            SaidDate {
                when,
                day: Some(day),
            },
            at,
            to,
        ));
    }
    let before = at - usize::from(at > 0 && words[at - 1] == "of");
    // The longest first, so "twenty first" is not "first".
    let day_before = [2, 1].into_iter().find_map(|length| {
        let from = before.checked_sub(length)?;
        let (day, _, to) = day_number(words, from)?;
        (to == before).then_some((day, from))
    });
    if let Some((day, from)) = day_before {
        return Some((
            SaidDate {
                when,
                day: Some(day),
            },
            from,
            end,
        ));
    }
    let is_a_month = matches!(when, When::ThisMonth | When::NextMonth)
        || at > 0 && BEFORE_A_MONTH.contains(&words[at - 1]);
    is_a_month.then_some((SaidDate { when, day: None }, at, end))
}

/// "Friday the 8th", "Friday 8th". Not "Friday 8", which may be a clock time.
fn weekday_at(words: &[&str], at: usize) -> Read {
    let when = weekday(words[at])?;
    let after = at + 1 + usize::from(words.get(at + 1) == Some(&"the"));
    let (day, is_ordinal, to) = day_number(words, after)?;
    is_ordinal.then_some((
        SaidDate {
            when,
            day: Some(day),
        },
        at,
        to,
    ))
}

/// "The 20th", with no month: the coming one.
fn day_at(words: &[&str], at: usize) -> Read {
    if words[at] != "the" {
        return None;
    }
    let (day, is_ordinal, to) = day_number(words, at + 1)?;
    let ends = words
        .get(to)
        .is_none_or(|next| AFTER_A_DATE.contains(next) || weekday(next).is_some());
    let when = When::ThisMonth;
    (is_ordinal && ends).then_some((
        SaidDate {
            when,
            day: Some(day),
        },
        at,
        to,
    ))
}

/// The day of a month at `at`, whether it is written as "5th" or "fifth" rather
/// than "5", and the word after it.
fn day_number(words: &[&str], at: usize) -> Option<(i8, bool, usize)> {
    let word = *words.get(at)?;
    let ordinal = |word: &str| {
        let place = ORDINALS.iter().position(|ordinal| *ordinal == word)?;
        i8::try_from(place + 1).ok()
    };
    let tens = match word {
        "twenty" => Some(20),
        "thirty" => Some(30),
        _ => None,
    };
    let (day, is_ordinal, to) = if let Some(tens) = tens {
        let units = ordinal(words.get(at + 1)?).filter(|units| *units < 10)?;
        (tens + units, true, at + 2)
    } else if let Some(day) = ordinal(word) {
        (day, true, at + 1)
    } else if let "twentieth" | "thirtieth" = word {
        (if word == "twentieth" { 20 } else { 30 }, true, at + 1)
    } else {
        let number = word.trim_end_matches(|letter: char| letter.is_ascii_alphabetic());
        let is_ordinal = match &word[number.len()..] {
            "" => false,
            "st" | "nd" | "rd" | "th" => true,
            _ => return None,
        };
        (number.parse().ok()?, is_ordinal, at + 1)
    };
    (1..=31).contains(&day).then_some((day, is_ordinal, to))
}

/// 2027, but not the clock time 2000.
fn is_year(word: &str) -> bool {
    word.parse()
        .is_ok_and(|year: u16| (1900..2000).contains(&year) || (2001..2100).contains(&year))
}

fn month(word: &str) -> Option<When> {
    Some(match word {
        "january" => When::January,
        "february" => When::February,
        "march" => When::March,
        "april" => When::April,
        "may" => When::May,
        "june" => When::June,
        "july" => When::July,
        "august" => When::August,
        "september" => When::September,
        "october" => When::October,
        "november" => When::November,
        "december" => When::December,
        _ => return None,
    })
}

fn weekday(word: &str) -> Option<When> {
    Some(match word {
        "monday" => When::Monday,
        "tuesday" => When::Tuesday,
        "wednesday" => When::Wednesday,
        "thursday" => When::Thursday,
        "friday" => When::Friday,
        "saturday" => When::Saturday,
        "sunday" => When::Sunday,
        _ => return None,
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/tools/calendar/said_date_tests.rs"]
mod tests;
