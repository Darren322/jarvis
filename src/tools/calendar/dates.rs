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
/// How far an event is looked for before an old chat is told (memory-quality 16).
const DAYS_IN_A_YEAR: i64 = 365;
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
/// A date of another year: `Friday 1 January 2027`.
const DAY_AND_YEAR_FORMAT: &str = "%A %-d %B %Y";
/// `December`
const MONTH_NAME_FORMAT: &str = "%B";
/// `December 2026`
pub(super) const MONTH_FORMAT: &str = "%B %Y";
/// The most years from one 29 February to the next (2096 to 2104).
const LEAP_GAP_YEARS: i16 = 8;
/// The most months from a month to one that has a given day: no two in a row
/// lack the 31st, and only February lacks the 30th.
const MONTHS_TO_A_DAY: i32 = 2;

/// The day, week or month the model may ask about, in the order the schema lists
/// them.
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
    ThisMonth,
    NextMonth,
    /// A month by name is the one that is on, or else the next of that name.
    January,
    February,
    March,
    April,
    May,
    June,
    July,
    August,
    September,
    October,
    November,
    December,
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
    /// The month, when a whole one was asked about.
    pub(super) month: Option<CalendarMonth>,
}

/// The day and the month asked for make no date, such as 30 February.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NoSuchDate;

/// The range `when`, `part` and `number` mean at `now`, in the time zone of `now`.
/// `number` is the date's day of the month. It counts with a month, and with a
/// weekday when the coming date with that number is one.
pub(super) fn asked(
    when: When,
    part: Option<DayPart>,
    number: Option<i8>,
    now: &Zoned,
) -> Result<Asked, NoSuchDate> {
    let today = now.date();
    let zone = now.time_zone();
    let relative = |said, headed, date| one_day(Named::Relative(said, headed), date, part, now);
    let dated = |date: Option<Date>| {
        date.map(|date| one_day(Named::Date, date, part, now))
            .ok_or(NoSuchDate)
    };
    let weekday = |target| match number
        .and_then(|number| coming_date(today, number))
        .filter(|date| date.weekday() == target)
    {
        Some(date) => one_day(Named::Date, date, part, now),
        None => {
            let days = today.weekday().until(target);
            one_day(Named::Weekday, later(today, days.into()), part, now)
        }
    };
    let named_month = |month: i8| match number {
        Some(number) => dated(date_of_year(today, month, number)),
        None => {
            let ahead = (month - today.month()).rem_euclid(12);
            whole_month(now, ahead.into(), "").ok_or(NoSuchDate)
        }
    };
    Ok(match when {
        When::Today => relative("today", "Today", today),
        When::Tonight => Asked {
            range: Range {
                from: at(today, EVENING_HOUR, zone),
                to: at(later(today, 1), 0, zone),
            },
            title: "Tonight".to_owned(),
            words: format!("tonight, {}", day(today)),
            month: None,
        },
        When::Tomorrow => relative("tomorrow", "Tomorrow", later(today, 1)),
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
                month: None,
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
                month: None,
            }
        }
        When::ThisMonth => match number {
            Some(number) => dated(coming_date(today, number))?,
            None => whole_month(now, 0, "").ok_or(NoSuchDate)?,
        },
        When::NextMonth => match number {
            Some(number) => dated(month_ahead(today, 1).and_then(|month| date_in(month, number)))?,
            None => whole_month(now, 1, "next month, ").ok_or(NoSuchDate)?,
        },
        When::January => named_month(1)?,
        When::February => named_month(2)?,
        When::March => named_month(3)?,
        When::April => named_month(4)?,
        When::May => named_month(5)?,
        When::June => named_month(6)?,
        When::July => named_month(7)?,
        When::August => named_month(8)?,
        When::September => named_month(9)?,
        When::October => named_month(10)?,
        When::November => named_month(11)?,
        When::December => named_month(12)?,
        When::NextEvent => Asked {
            range: ahead(now),
            title: "Next event".to_owned(),
            words: "the next event".to_owned(),
            month: None,
        },
    })
}

/// The month `ahead` months after `today`'s, from `now` when it is the one that
/// is on. `lead` goes before the name of a later one.
fn whole_month(now: &Zoned, ahead: i32, lead: &str) -> Option<Asked> {
    let today = now.date();
    let month = month_ahead(today, ahead)?;
    let first = first_of(month);
    let format = if first.year() == today.year() {
        MONTH_NAME_FORMAT
    } else {
        MONTH_FORMAT
    };
    let title = first.strftime(format).to_string();
    let words = if ahead == 0 {
        format!("the rest of {title}")
    } else {
        format!("{lead}{title}")
    };
    let whole = month_range(month, now.time_zone());
    Some(Asked {
        range: Range {
            from: whole.from.max(now.timestamp()),
            to: whole.to,
        },
        title,
        words,
        month: Some(month),
    })
}

/// The month `ahead` months after `today`'s.
fn month_ahead(today: Date, ahead: i32) -> Option<CalendarMonth> {
    neighbour(month_of(today)?, ahead, today)
}

/// Day `day` of `month`, when the month has it.
fn date_in(month: CalendarMonth, day: i8) -> Option<Date> {
    first_of(month).with().day(day).build().ok()
}

/// The next date numbered `day`, today included.
fn coming_date(today: Date, day: i8) -> Option<Date> {
    (0..=MONTHS_TO_A_DAY)
        .filter_map(|ahead| date_in(month_ahead(today, ahead)?, day))
        .find(|date| *date >= today)
}

/// The next `day` of month `month`, today included.
fn date_of_year(today: Date, month: i8, day: i8) -> Option<Date> {
    (0..=LEAP_GAP_YEARS)
        .filter_map(|years| Date::new(today.year().saturating_add(years), month, day).ok())
        .find(|date| *date >= today)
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
        month: None,
    }
}

/// From now to the end of the day [`DAYS_AHEAD`] days from today.
pub(super) fn ahead(now: &Zoned) -> Range {
    days_ahead(now, DAYS_AHEAD)
}

/// The coming year, by the same count as [`ahead`].
pub(super) fn year_ahead(now: &Zoned) -> Asked {
    Asked {
        range: days_ahead(now, DAYS_IN_A_YEAR),
        title: "Next year".to_owned(),
        words: "the next year".to_owned(),
        month: None,
    }
}

fn days_ahead(now: &Zoned, days: i64) -> Range {
    Range {
        from: now.timestamp(),
        to: at(later(now.date(), days + 1), 0, now.time_zone()),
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

/// How one day is said and headed.
enum Named<'a> {
    /// `today` or `tomorrow`: as it is said, and as it is headed.
    Relative(&'a str, &'a str),
    /// By its date.
    Weekday,
    /// By its date, with the year when it is not this one.
    Date,
}

/// One day or one part of it. Only today without a part starts at `now`.
fn one_day(name: Named<'_>, date: Date, part: Option<DayPart>, now: &Zoned) -> Asked {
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
    let by_date = |date: String| {
        let words = format!("{date}{part}");
        (words.clone(), words)
    };
    let (title, words) = match name {
        Named::Relative(said, headed) => (
            format!("{headed}{part}"),
            format!("{said}, {}{part}", day(date)),
        ),
        Named::Weekday => by_date(day(date)),
        Named::Date if date.year() == now.date().year() => by_date(day(date)),
        Named::Date => by_date(date.strftime(DAY_AND_YEAR_FORMAT).to_string()),
    };
    Asked {
        range: Range { from, to },
        title,
        words,
        month: None,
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
        month: None,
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
        month: None,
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
