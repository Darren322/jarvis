//! The words and the Panel of the morning summary, as a function of what was last
//! read, what waits and one "now".
//!
//! As everywhere unasked, no title is said (S3): titles go on the Panel only.

use jiff::{Timestamp, Zoned, civil::Date};
use orb_protocol::{BuiltPanel, MAX_LIST_ITEMS, MAX_PART_TEXT_CHARS, PanelPart};

use crate::clients::google_calendar::{CalendarEvent, EventTime};
use crate::features::event_warnings::{LastRead, SCREEN_TIME, in_words, shown_title, spoken};

/// From these local hours on it is no longer morning, and no longer afternoon.
const AFTERNOON_FROM_HOUR: i8 = 12;
const EVENING_FROM_HOUR: i8 = 18;
const PANEL_TITLE: &str = "Today";
/// `Wednesday 30 December`, over the day's events.
const PANEL_DAY: &str = "%A %-d %B";
/// In place of the time of an all-day event.
const ALL_DAY: &str = "All day";

/// Said only to a question, in place of what could not be read.
const CALENDAR_UNKNOWN: &str = "I cannot tell what is on your calendar.";
const BOARD_UNKNOWN: &str = "I could not read the board.";

/// What brings the summary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Occasion {
    /// The first tap or call of the day: what is not known is left out.
    FirstTouch,
    /// Darren's question: what is not known is said.
    Asked,
}

/// The greeting, then a sentence of the events left today and one of the cards
/// that wait, each only when there is something true to say. `waiting` is `None`
/// when the board could not be read. The Panel lists the events that are counted,
/// and there is none without them.
pub(super) fn summary(
    read: Option<&LastRead>,
    waiting: Option<u32>,
    now: &Zoned,
    occasion: Occasion,
) -> (String, Option<BuiltPanel>) {
    let left = read.and_then(|read| left_today(read, now));
    let mut line = greeting(now).to_owned();
    let is_asked = occasion == Occasion::Asked;
    let events = match &left {
        Some(left) => Some(of_events(left, now)),
        None => is_asked.then(|| CALENDAR_UNKNOWN.to_owned()),
    };
    let cards = match waiting {
        Some(0) => None,
        Some(count) => Some(of_cards(count)),
        None => is_asked.then(|| BOARD_UNKNOWN.to_owned()),
    };
    for sentence in [events, cards].into_iter().flatten() {
        line.push(' ');
        line.push_str(&sentence);
    }
    let panel = left.and_then(|left| panel(&left, now));
    (line, panel)
}

fn greeting(now: &Zoned) -> &'static str {
    match now.hour() {
        ..AFTERNOON_FROM_HOUR => "Good morning, sir.",
        AFTERNOON_FROM_HOUR..EVENING_FROM_HOUR => "Good afternoon, sir.",
        EVENING_FROM_HOUR.. => "Good evening, sir.",
    }
}

/// The events of today that are not over, in order of start. `None` when the
/// read cannot tell: it is of another day, or it was cut short before it passed
/// today, and then the day is not known to be free (P9).
fn left_today<'a>(read: &'a LastRead, now: &Zoned) -> Option<Vec<&'a CalendarEvent>> {
    let today = now.date();
    let date_of = |time: Timestamp| time.to_zoned(now.time_zone().clone()).date();
    if date_of(read.at) != today {
        return None;
    }
    let first_day = |event: &CalendarEvent| match event.when {
        EventTime::Timed { start, .. } => date_of(start),
        EventTime::WholeDays { first, .. } => first,
    };
    let events = &read.calendar.events;
    // The list is in order of start, so one of a later day ends today's.
    if read.calendar.has_more && !events.iter().any(|event| first_day(event) > today) {
        return None;
    }
    let is_left = |event: &&CalendarEvent| {
        first_day(event) <= today
            && match event.when {
                EventTime::Timed { end, .. } => end > now.timestamp(),
                EventTime::WholeDays { last, .. } => last >= today,
            }
    };
    Some(events.iter().filter(is_left).collect())
}

/// How many there are, and when the first of those still to begin does. With one
/// already under way that is the next one, not the first. After noon some may be
/// over, so it speaks of what is left.
fn of_events(left: &[&CalendarEvent], now: &Zoned) -> String {
    let is_morning = now.hour() < AFTERNOON_FROM_HOUR;
    let today = if is_morning { "today" } else { "left today" };
    let things = match left.len() {
        0 if is_morning => return "Nothing is planned today.".to_owned(),
        0 => return "Nothing more is planned today.".to_owned(),
        1 => "one thing".to_owned(),
        count => format!("{} things", in_words(count)),
    };
    let starts = || {
        left.iter().filter_map(|event| match event.when {
            EventTime::Timed { start, .. } => Some(start),
            EventTime::WholeDays { .. } => None,
        })
    };
    let Some(next) = starts().filter(|&start| start > now.timestamp()).min() else {
        return format!("You have {things} {today}.");
    };
    let time = spoken(next.to_zoned(now.time_zone().clone()).time());
    let is_under_way = starts().any(|start| start <= now.timestamp());
    let which = match (left.len(), is_under_way) {
        (_, true) => "the next ",
        (1, false) => "",
        (_, false) => "the first ",
    };
    format!("You have {things} {today}, {which}at {time}.")
}

fn of_cards(waiting: u32) -> String {
    let count = usize::try_from(waiting).unwrap_or(usize::MAX);
    if count == 1 {
        return "One card waits for you.".to_owned();
    }
    let mut words = in_words(count);
    if let Some(first) = words.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    format!("{words} cards wait for you.")
}

/// The events under today's date. `None` with no event, or if a limit is broken,
/// and then the line is still said.
fn panel(left: &[&CalendarEvent], now: &Zoned) -> Option<BuiltPanel> {
    // When they do not all fit, the last row counts the rest.
    let named = if left.len() > MAX_LIST_ITEMS {
        MAX_LIST_ITEMS - 1
    } else {
        left.len()
    };
    let mut items: Vec<String> = left[..named].iter().map(|event| row(event, now)).collect();
    if named < left.len() {
        items.push(format!("and {} more", left.len() - named));
    }
    let day: Date = now.date();
    BuiltPanel::new(
        PANEL_TITLE.to_owned(),
        vec![PanelPart::List {
            title: day.strftime(PANEL_DAY).to_string(),
            items,
        }],
    )
    .ok()
}

/// `2:00 PM, Dentist`, within the Panel's limit.
fn row(event: &CalendarEvent, now: &Zoned) -> String {
    let time = match event.when {
        EventTime::Timed { start, .. } => start
            .to_zoned(now.time_zone().clone())
            .strftime(SCREEN_TIME)
            .to_string(),
        EventTime::WholeDays { .. } => ALL_DAY.to_owned(),
    };
    // Both are ASCII, and two more for the comma and the space.
    let room = MAX_PART_TEXT_CHARS.saturating_sub(time.len() + 2);
    format!("{time}, {}", shown_title(event.title.as_deref(), room))
}

#[cfg(test)]
#[path = "../../../tests/unit/features/morning_summary/wording_tests.rs"]
mod tests;
