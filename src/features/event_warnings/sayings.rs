//! What is said of the events read: one warning for each start time (S8).
//!
//! The line has the time and nothing else (S3). Titles go on the Panel only, and
//! are untrusted: an invitation can come from a stranger (calendar Q5).

use std::collections::BTreeMap;

use jiff::{SignedDuration, Timestamp, civil::Time, tz::TimeZone};
use orb_protocol::{BuiltPanel, MAX_LIST_ITEMS, MAX_PART_TEXT_CHARS, PanelPart};

use crate::clients::google_calendar::{CalendarEvent, EventTime};
use crate::features::unasked::{Saying, SayingKey, Urgency};
use crate::tools::calendar::one_line;

/// How long before its start an event is warned of (S8).
const WARNS_BEFORE: SignedDuration = SignedDuration::from_mins(30);
/// The title of the warning's Panel.
const PANEL_TITLE: &str = "Coming up";
/// An event without a title.
const UNTITLED: &str = "Something without a title";
/// `2:00 PM`, as the screen shows it.
pub(crate) const SCREEN_TIME: &str = "%-I:%M %p";
/// `2:15 pm`, as it is said.
const SPOKEN_TIME: &str = "%-I:%M %P";
/// The numbers that are said as words.
const NUMBERS: [&str; 11] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
];

/// One warning for each time that events still to begin start at, in order of
/// start. An all-day event has no start time and gives none.
pub(super) fn event_sayings(
    events: &[CalendarEvent],
    zone: &TimeZone,
    now: Timestamp,
) -> Vec<Saying> {
    let mut starting: BTreeMap<Timestamp, Vec<&CalendarEvent>> = BTreeMap::new();
    for event in events {
        if let EventTime::Timed { start, .. } = event.when
            && start > now
        {
            starting.entry(start).or_default().push(event);
        }
    }
    starting
        .into_iter()
        .map(|(start, events)| warning(start, &events, zone))
        .collect()
}

fn warning(start: Timestamp, events: &[&CalendarEvent], zone: &TimeZone) -> Saying {
    let local = start.to_zoned(zone.clone()).time();
    Saying {
        // Events that start together are one warning, and a moved event is told
        // again. The key is stored, so it has no title.
        key: SayingKey(format!("event:{}", start.as_millisecond())),
        line: line(local),
        panel: panel(local, events),
        urgency: Urgency::Near,
        from_unix_ms: (start - WARNS_BEFORE).as_millisecond(),
        until_unix_ms: start.as_millisecond(),
    }
}

/// The variant goes by the time of day, so one event always gives one line.
fn line(start: Time) -> String {
    let time = spoken(start);
    match (start.hour() + start.minute()).unsigned_abs() % 3 {
        0 => format!("Something is coming up at {time}, sir."),
        1 => format!("At {time} you have something, sir."),
        _ => format!("You have something at {time}, sir."),
    }
}

/// On the full hour the hour is a word; otherwise the time is digits.
pub(crate) fn spoken(time: Time) -> String {
    if time.minute() != 0 {
        return time.strftime(SPOKEN_TIME).to_string();
    }
    let hour = usize::from(time.hour().unsigned_abs());
    match hour {
        0 => "midnight".to_owned(),
        12 => "noon".to_owned(),
        _ => in_words(hour % 12),
    }
}

/// `number` from one to eleven as a word, and in digits otherwise.
pub(crate) fn in_words(number: usize) -> String {
    match number.checked_sub(1).and_then(|index| NUMBERS.get(index)) {
        Some(word) => (*word).to_owned(),
        None => number.to_string(),
    }
}

/// The titles under their time. `None` only if a limit is broken, and then the
/// line is still said.
fn panel(start: Time, events: &[&CalendarEvent]) -> Option<BuiltPanel> {
    // When they do not all fit, the last row counts the rest.
    let named = if events.len() > MAX_LIST_ITEMS {
        MAX_LIST_ITEMS - 1
    } else {
        events.len()
    };
    let mut items: Vec<String> = events[..named]
        .iter()
        .map(|event| shown_title(event.title.as_deref(), MAX_PART_TEXT_CHARS))
        .collect();
    if named < events.len() {
        items.push(format!("and {} more", events.len() - named));
    }
    BuiltPanel::new(
        PANEL_TITLE.to_owned(),
        vec![PanelPart::List {
            title: start.strftime(SCREEN_TIME).to_string(),
            items,
        }],
    )
    .ok()
}

/// A title as one line of at most `max_chars`, made safe as the calendar tool
/// makes it. Without one, words that say so.
pub(crate) fn shown_title(raw: Option<&str>, max_chars: usize) -> String {
    match one_line(raw.unwrap_or_default(), max_chars) {
        title if title.is_empty() => UNTITLED.to_owned(),
        title => title,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/event_warnings/sayings_tests.rs"]
mod tests;
