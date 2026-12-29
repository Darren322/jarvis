//! The range a question asks about, worked out from the time now, so the model
//! never does date arithmetic.

use jiff::{
    Timestamp, ToSpan, Zoned,
    civil::{Date, Weekday},
    tz::TimeZone,
};
use orb_protocol::CalendarMonth;
use serde::{
    Deserialize, Deserializer,
    de::{
        DeserializeOwned,
        value::{self, StrDeserializer},
    },
};

/// How far `next_event` and a search by name look.
pub(super) const DAYS_AHEAD: i64 = 60;
/// How many days the calendar opened from the menu shows, today included.
const WEEK_DAYS: i64 = 7;
/// How many months before today's can be opened (calendar 08).
const MONTHS_BACK: i32 = 12;
/// How many months after today's can be opened.
const MONTHS_AHEAD: i32 = 24;
/// The end of the morning.
const NOON_HOUR: i8 = 12;
/// The end of the afternoon, and the start of tonight.
const EVENING_HOUR: i8 = 18;
/// A day as it is said: `Friday 1 January`.
pub(super) const DAY_FORMAT: &str = "%A %-d %B";

/// The day or week the model may ask about, in the order the schema lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    Today,
    Tonight,
    Tomorrow,
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
    ThisWeekend,
    /// The one after [`When::ThisWeekend`], not the coming one.
    NextWeekend,
    ThisWeek,
    NextWeek,
    NextEvent,
}

/// A part of one day. A range of several days ignores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DayPart {
    /// To noon.
    Morning,
    /// Noon to 18:00.
    Afternoon,
    /// From 18:00.
    Evening,
}

// A forced call is not held to the schema, so the model may write `yesterday` or
// `night`. That is `None` here and not an error, which would fail the whole run.

/// A `when` that is not on the list is `None`.
pub(super) fn listed_when<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<When>, D::Error> {
    String::deserialize(deserializer).map(|name| listed(&name))
}

/// A `part` that is not on the list counts as not given.
pub(super) fn listed_part<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<DayPart>, D::Error> {
    Option::<String>::deserialize(deserializer).map(|name| name.as_deref().and_then(listed))
}

fn listed<T: DeserializeOwned>(name: &str) -> Option<T> {
    T::deserialize(StrDeserializer::<value::Error>::new(name)).ok()
}

/// From `from` up to `to`, which is always later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Range {
    pub(super) from: Timestamp,
    pub(super) to: Timestamp,
}

impl Range {
    /// Whether naming the day of each event in this range would say nothing.
    pub(super) fn covers_one_day(self, zone: &TimeZone) -> bool {
        // `to` is the first instant outside the range.
        let last = self.to.checked_sub(1.nanosecond()).unwrap_or(self.to);
        self.from.to_zoned(zone.clone()).date() == last.to_zoned(zone.clone()).date()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Asked {
    pub(super) range: Range,
    /// What was asked, as a short heading: `Today, afternoon`.
    pub(super) title: String,
    /// What was asked, in words: `today, Tuesday 29 December, afternoon`.
    pub(super) words: String,
}

/// The range `when` and `part` mean at `now`, in the time zone of `now`.
pub(super) fn asked(when: When, part: Option<DayPart>, now: &Zoned) -> Asked {
    let today = now.date();
    let zone = now.time_zone();
    let weekday = |target| {
        let days = today.weekday().until(target);
        one_day(None, later(today, days.into()), part, now)
    };
    match when {
        When::Today => one_day(Some(("today", "Today")), today, part, now),
        When::Tonight => Asked {
            range: Range {
                from: at(today, EVENING_HOUR, zone),
                to: at(later(today, 1), 0, zone),
            },
            title: "Tonight".to_owned(),
            words: format!("tonight, {}", day(today)),
        },
        When::Tomorrow => one_day(Some(("tomorrow", "Tomorrow")), later(today, 1), part, now),
        When::Monday => weekday(Weekday::Monday),
        When::Tuesday => weekday(Weekday::Tuesday),
        When::Wednesday => weekday(Weekday::Wednesday),
        When::Thursday => weekday(Weekday::Thursday),
        When::Friday => weekday(Weekday::Friday),
        When::Saturday => weekday(Weekday::Saturday),
        When::Sunday => weekday(Weekday::Sunday),
        When::ThisWeekend => this_weekend(now),
        When::NextWeekend => next_weekend(now),
        When::ThisWeek => {
            let sunday = later(today, today.weekday().until(Weekday::Sunday).into());
            Asked {
                range: Range {
                    from: now.timestamp(),
                    to: at(later(sunday, 1), 0, zone),
                },
                title: "This week".to_owned(),
                words: format!("this week, up to {}", day(sunday)),
            }
        }
        When::NextWeek => {
            // On a Monday, next week is the one after this one.
            let days = match today.weekday().until(Weekday::Monday) {
                0 => 7,
                days => days,
            };
            let monday = later(today, days.into());
            Asked {
                range: Range {
                    from: at(monday, 0, zone),
                    to: at(later(monday, 7), 0, zone),
                },
                title: "Next week".to_owned(),
                words: format!("next week, {} to {}", day(monday), day(later(monday, 6))),
            }
        }
        When::NextEvent => Asked {
            range: ahead(now),
            title: "Next event".to_owned(),
            words: "the next event".to_owned(),
        },
    }
}

/// Today and the six days after it, from now on: what the menu opens.
pub(super) fn coming_week(now: &Zoned) -> Asked {
    let title = format!("Next {WEEK_DAYS} days");
    Asked {
        range: Range {
            from: now.timestamp(),
            to: at(later(now.date(), WEEK_DAYS), 0, now.time_zone()),
        },
        words: title.to_lowercase(),
        title,
    }
}

/// From now to the end of the day [`DAYS_AHEAD`] days from today.
pub(super) fn ahead(now: &Zoned) -> Range {
    Range {
        from: now.timestamp(),
        to: at(later(now.date(), DAYS_AHEAD + 1), 0, now.time_zone()),
    }
}

/// The month `date` is in; `None` outside the years a month can be named.
pub(super) fn month_of(date: Date) -> Option<CalendarMonth> {
    let year = u16::try_from(date.year()).ok()?;
    let month = u8::try_from(date.month()).ok()?;
    CalendarMonth::new(year, month).ok()
}

pub(super) fn first_of(month: CalendarMonth) -> Date {
    i16::try_from(month.year())
        .ok()
        .zip(i8::try_from(month.month()).ok())
        .and_then(|(year, month)| Date::new(year, month, 1).ok())
        .expect("a CalendarMonth is a month of the years 1970 to 9999")
}

/// Whether `month` is near enough to `today`'s to be opened.
pub(super) fn is_openable(month: CalendarMonth, today: Date) -> bool {
    let years = i32::from(month.year()) - i32::from(today.year());
    let months = years * 12 + i32::from(month.month()) - i32::from(today.month());
    (-MONTHS_BACK..=MONTHS_AHEAD).contains(&months)
}

/// The month `months` after `month`, when it can be opened.
pub(super) fn neighbour(month: CalendarMonth, months: i32, today: Date) -> Option<CalendarMonth> {
    let first = first_of(month).checked_add(months.months()).ok()?;
    month_of(first).filter(|month| is_openable(*month, today))
}

/// The whole of `month`, from its first moment in `zone` to the next one's.
pub(super) fn month_range(month: CalendarMonth, zone: &TimeZone) -> Range {
    let first = first_of(month);
    Range {
        from: at(first, 0, zone),
        to: at(first.saturating_add(1.month()), 0, zone),
    }
}

/// One day or one part of it. `name` is how it is said and how it is headed.
/// Only today without a part starts at `now`.
fn one_day(name: Option<(&str, &str)>, date: Date, part: Option<DayPart>, now: &Zoned) -> Asked {
    let zone = now.time_zone();
    let hour = |hour| at(date, hour, zone);
    let midnight_after = at(later(date, 1), 0, zone);
    let (from, to, part) = match part {
        None if date == now.date() => (now.timestamp(), midnight_after, ""),
        None => (hour(0), midnight_after, ""),
        Some(DayPart::Morning) => (hour(0), hour(NOON_HOUR), ", morning"),
        Some(DayPart::Afternoon) => (hour(NOON_HOUR), hour(EVENING_HOUR), ", afternoon"),
        Some(DayPart::Evening) => (hour(EVENING_HOUR), midnight_after, ", evening"),
    };
    let (title, words) = match name {
        Some((said, headed)) => (
            format!("{headed}{part}"),
            format!("{said}, {}{part}", day(date)),
        ),
        None => {
            let words = format!("{}{part}", day(date));
            (words.clone(), words)
        }
    };
    Asked {
        range: Range { from, to },
        title,
        words,
    }
}

/// The Saturday of the weekend that is on or comes first.
fn coming_saturday(today: Date) -> Date {
    match today.weekday() {
        Weekday::Sunday => today.saturating_sub(1.day()),
        weekday => later(today, weekday.until(Weekday::Saturday).into()),
    }
}

/// The Saturday and Sunday after this weekend's.
fn next_weekend(now: &Zoned) -> Asked {
    let zone = now.time_zone();
    let saturday = later(coming_saturday(now.date()), 7);
    let sunday = later(saturday, 1);
    Asked {
        range: Range {
            from: at(saturday, 0, zone),
            to: at(later(sunday, 1), 0, zone),
        },
        title: "Next weekend".to_owned(),
        words: format!("next weekend, {} to {}", day(saturday), day(sunday)),
    }
}

/// Saturday and Sunday, or what is left of them.
fn this_weekend(now: &Zoned) -> Asked {
    let today = now.date();
    let zone = now.time_zone();
    let saturday = coming_saturday(today);
    let sunday = later(saturday, 1);
    let words = if today == sunday {
        format!("this weekend, {}", day(sunday))
    } else {
        format!("this weekend, {} to {}", day(saturday), day(sunday))
    };
    Asked {
        range: Range {
            from: at(saturday, 0, zone).max(now.timestamp()),
            to: at(later(sunday, 1), 0, zone),
        },
        title: "This weekend".to_owned(),
        words,
    }
}

fn later(date: Date, days: i64) -> Date {
    date.saturating_add(days.days())
}

fn day(date: Date) -> String {
    date.strftime(DAY_FORMAT).to_string()
}

/// `hour` on `date` in `zone`. A time the clocks skip moves forward.
pub(super) fn at(date: Date, hour: i8, zone: &TimeZone) -> Timestamp {
    // Only a date at the end of jiff's range has no instant.
    date.at(hour, 0, 0, 0)
        .to_zoned(zone.clone())
        .map_or(Timestamp::MAX, |zoned| zoned.timestamp())
}

#[cfg(test)]
#[path = "../../../tests/unit/tools/calendar/dates_tests.rs"]
mod tests;
