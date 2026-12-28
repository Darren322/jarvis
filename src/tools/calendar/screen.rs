//! The events as the calendar Panel shows them (calendar 04). The UI does no
//! date arithmetic, so every word is written here.

use jiff::{
    Zoned,
    civil::{Date, Time},
};
use orb_protocol::{
    CalendarDay, CalendarEvent, CalendarPanel, MAX_CALENDAR_EVENTS, MAX_CALENDAR_TEXT_CHARS,
};

use super::answer::{Found, Scope, ends_on, one_line};
use super::dates::{Asked, DAY_FORMAT, DAYS_AHEAD};
use crate::clients::google_calendar::EventTime;

/// One event is said, not shown.
const MIN_EVENTS_ON_SCREEN: usize = 2;
/// An event without a title.
const UNTITLED: &str = "Busy";
/// `2:00 PM`
const CLOCK_FORMAT: &str = "%-I:%M %p";

/// `None` when there is too little to show.
pub(super) fn panel(asked: &Asked, found: &Found<'_>, now: &Zoned) -> Option<CalendarPanel> {
    if found.events.len() < MIN_EVENTS_ON_SCREEN {
        return None;
    }
    let zone = now.time_zone();
    let (title, from) = match found.scope {
        Scope::Range | Scope::NextEvent => (asked.title.clone(), asked.range.from),
        Scope::SearchedAhead => (format!("Next {DAYS_AHEAD} days"), now.timestamp()),
    };
    let first_day = from.to_zoned(zone.clone()).date();
    let shown = found.events.iter().take(MAX_CALENDAR_EVENTS);
    // The first event of a later range, or of one name, may not be the next one.
    let next = if found.about.is_none() && from <= now.timestamp() {
        shown.clone().position(|event| match event.when {
            EventTime::Timed { start, .. } => start >= now.timestamp(),
            EventTime::WholeDays { .. } => false,
        })
    } else {
        None
    };

    let mut days: Vec<CalendarDay> = Vec::new();
    for (index, event) in shown.enumerate() {
        let start = match event.when {
            EventTime::Timed { start, .. } => start.to_zoned(zone.clone()).date(),
            EventTime::WholeDays { first, .. } => first,
        };
        // One that began before the range is shown on the range's first day.
        let date = start.max(first_day);
        let label = day_label(date, now.date());
        let event = CalendarEvent {
            time: time_on(date, event.when, now),
            title: text(event.title.as_deref()).unwrap_or_else(|| UNTITLED.to_owned()),
            place: found.about.and_then(|_| text(event.place.as_deref())),
            next: next == Some(index),
        };
        match days.last_mut() {
            Some(day) if day.label == label => day.events.push(event),
            _ => days.push(CalendarDay {
                label,
                events: vec![event],
            }),
        }
    }
    let has_more = found.has_more || found.events.len() > MAX_CALENDAR_EVENTS;
    // Every text is cut to its limit above, so this is always within them.
    CalendarPanel::new(title, days, has_more).ok()
}

fn day_label(date: Date, today: Date) -> String {
    if date == today {
        "Today".to_owned()
    } else if today.tomorrow().is_ok_and(|tomorrow| tomorrow == date) {
        "Tomorrow".to_owned()
    } else {
        date.strftime(DAY_FORMAT).to_string()
    }
}

/// When an event is, seen from `date`: the days before and after are left out,
/// because a time has little room on the screen.
fn time_on(date: Date, when: EventTime, now: &Zoned) -> String {
    let clock = |time: Time| time.strftime(CLOCK_FORMAT).to_string();
    match when {
        EventTime::Timed { start, end } => {
            let zone = now.time_zone();
            let start = start.to_zoned(zone.clone()).datetime();
            let end = end.to_zoned(zone.clone()).datetime();
            match (start.date() == date, ends_on(end, date)) {
                (true, true) if start == end => clock(start.time()),
                (true, true) => format!("{} to {}", clock(start.time()), clock(end.time())),
                (true, false) => format!("From {}", clock(start.time())),
                (false, true) => format!("Until {}", clock(end.time())),
                (false, false) => "All day".to_owned(),
            }
        }
        EventTime::WholeDays { last, .. } if last <= date => "All day".to_owned(),
        EventTime::WholeDays { last, .. } => format!("Until {}", last.strftime("%-d %B")),
    }
}

/// A title or a place as one line within the Panel's limit.
fn text(raw: Option<&str>) -> Option<String> {
    raw.map(|raw| one_line(raw, MAX_CALENDAR_TEXT_CHARS))
        .filter(|line| !line.is_empty())
}

#[cfg(test)]
#[path = "../../../tests/unit/tools/calendar/screen_tests.rs"]
mod tests;
