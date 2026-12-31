//! The answer when Google cannot be reached, from the last list that was read
//! (offline 01, N5). The list is old, so the answer opens with when it was read.

use jiff::{Timestamp, Zoned, tz::TimeZone};

use super::answer::{self, About, Found, Scope};
use super::dates::{self, Asked, Range};
use crate::clients::google_calendar::{CalendarEvent, CalendarEvents};
use crate::features::event_warnings::{LastRead, spoken};

/// `9:12`, as it is said.
const READ_CLOCK_FORMAT: &str = "%-I:%M";
/// The first hour that is no longer morning.
const AFTERNOON_HOUR: i8 = 12;
/// The first hour of the evening.
const EVENING_HOUR: i8 = 18;

/// What the model reads about `asked`, from `read`. `None` when `read` does not
/// hold all of the time asked about, or is older than yesterday: it cannot
/// answer then. `about` is the name of one event, as the model wrote it.
pub(super) fn answer(
    read: &LastRead,
    about: Option<&str>,
    asked: &Asked,
    now: &Zoned,
) -> Option<String> {
    let zone = now.time_zone();
    let read_time = read_time(read.at, now)?;
    if !read.covers(asked.range.from, asked.range.to, zone) {
        return None;
    }
    let held = within(&read.calendar.events, asked.range, zone);
    let about = about.and_then(About::new);
    let events = match &about {
        Some(about) => answer::named(&held.events, about),
        None => held.events.iter().collect(),
    };
    // Only two days were read, so a name that is not there was not looked for
    // further on: the other events of the time are told instead.
    let others = (about.is_some() && events.is_empty()).then_some(&held);
    let found = Found {
        scope: Scope::Range,
        about: about.as_ref(),
        events,
        has_more: false,
    };
    Some(as_of(
        &read_time,
        &answer::answer(asked, &found, others, zone),
    ))
}

/// What the model reads about the next event that `about` names, of those in
/// `read` that are not over at `now`. `None` when it holds none, which says
/// nothing of the days it does not hold, or is older than yesterday.
pub(super) fn next_named(read: &LastRead, about: &About, now: &Zoned) -> Option<String> {
    let zone = now.time_zone();
    let read_time = read_time(read.at, now)?;
    let asked = dates::year_ahead(now);
    let held = within(&read.calendar.events, asked.range, zone);
    let next = answer::named_in_part(&held.events, about)
        .into_iter()
        .next()?;
    let found = Found {
        scope: Scope::NextEvent,
        about: Some(about),
        events: vec![next],
        has_more: false,
    };
    Some(as_of(
        &read_time,
        &answer::answer(&asked, &found, None, zone),
    ))
}

fn as_of(read_time: &str, answer: &str) -> String {
    format!(
        "This list is as of {read_time}; the calendar cannot be reached now. Start your answer \
         with \"As of {read_time}\" and say that you can't reach the calendar now.\n{answer}"
    )
}

/// The events of `events` that are in `range`, as Google would list them.
fn within(events: &[CalendarEvent], range: Range, zone: &TimeZone) -> CalendarEvents {
    let events = events
        .iter()
        .filter(|event| answer::overlaps(event.when, range, zone))
        .map(|event| CalendarEvent {
            title: event.title.clone(),
            place: event.place.clone(),
            when: event.when,
        })
        .collect();
    CalendarEvents {
        events,
        has_more: false,
    }
}

/// When the list was read, such as "nine this morning". `None` for a day that is
/// neither today nor yesterday.
fn read_time(read_at: Timestamp, now: &Zoned) -> Option<String> {
    let read_at = read_at.to_zoned(now.time_zone().clone());
    let is_today = read_at.date() == now.date();
    if !is_today && now.date().yesterday().ok() != Some(read_at.date()) {
        return None;
    }
    let time = read_at.time();
    let is_on_the_hour = time.minute() == 0;
    // "noon" and "midnight" name their own part of the day.
    if is_on_the_hour && matches!(time.hour(), 0 | AFTERNOON_HOUR) {
        let day = if is_today { "today" } else { "yesterday" };
        return Some(format!("{} {day}", spoken(time)));
    }
    let clock = if is_on_the_hour {
        spoken(time)
    } else {
        time.strftime(READ_CLOCK_FORMAT).to_string()
    };
    let day = if is_today { "this" } else { "yesterday" };
    let part = match time.hour() {
        ..AFTERNOON_HOUR => "morning",
        AFTERNOON_HOUR..EVENING_HOUR => "afternoon",
        _ => "evening",
    };
    Some(format!("{clock} {day} {part}"))
}

#[cfg(test)]
#[path = "../../../tests/unit/tools/calendar/last_read_tests.rs"]
mod tests;
