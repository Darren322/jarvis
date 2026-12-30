//! The events as the calendar Panel shows them (calendar 04, 07 and 08). The UI
//! does no date arithmetic, so every word is written here.

use std::ops::RangeInclusive;

use jiff::{
    Timestamp, ToSpan, Zoned,
    civil::{Date, Time},
    tz::TimeZone,
};
use orb_protocol::{
    CalendarDay, CalendarEvent, CalendarMonth, CalendarPanel, CalendarView, MAX_CALENDAR_EVENTS,
    MAX_CALENDAR_TEXT_CHARS, MAX_MONTH_DAY_EVENTS, MAX_RING_EVENTS, MonthDay, MonthPanel,
};

use super::answer::{Found, Scope, ends_on, one_line};
use super::dates::{Asked, DAY_FORMAT, DAYS_AHEAD, MONTH_FORMAT, Range, first_of, neighbour};
use crate::clients::google_calendar::{CalendarEvent as Event, EventTime};

/// With fewer, a question about one event opens no Panel, and a question about
/// a day or a week opens one the model is not told of.
const MIN_EVENTS_ON_SCREEN: usize = 2;
/// An event without a title.
const UNTITLED: &str = "Busy";
/// `2:00 PM`
const CLOCK_FORMAT: &str = "%-I:%M %p";

/// A calendar to open.
pub(super) enum Screen {
    /// Two events or more: the answer says that the list is on the screen.
    Told(CalendarPanel),
    /// Fewer: it opens, and the model reads what it would without it.
    Quiet(CalendarPanel),
    /// The page of a whole month. The answer says it is on the screen, however
    /// few events the month has.
    Month(MonthPanel),
}

impl Screen {
    /// `None` for the page of a month.
    pub(super) fn into_calendar(self) -> Option<CalendarPanel> {
        match self {
            Self::Told(calendar) | Self::Quiet(calendar) => Some(calendar),
            Self::Month(_) => None,
        }
    }
}

/// `None` when there is nothing to open.
pub(super) fn panel(asked: &Asked, found: &Found<'_>, now: &Zoned) -> Option<Screen> {
    let told = found.events.len() >= MIN_EVENTS_ON_SCREEN;
    // Whether the question names a day or a week, and no event.
    let about_a_time = found.scope == Scope::Range && found.about.is_none();
    let opens = if about_a_time {
        // No event is a free time, unless some went unread.
        !found.events.is_empty() || !found.has_more
    } else {
        told
    };
    if !opens {
        return None;
    }
    let calendar = calendar(asked, found, about_a_time, now)?;
    Some(if told {
        Screen::Told(calendar)
    } else {
        Screen::Quiet(calendar)
    })
}

/// Several days asked about are a ring; everything else is a list.
fn calendar(
    asked: &Asked,
    found: &Found<'_>,
    about_a_time: bool,
    now: &Zoned,
) -> Option<CalendarPanel> {
    let zone = now.time_zone();
    let (title, from) = match found.scope {
        Scope::Range | Scope::NextEvent => (asked.title.clone(), asked.range.from),
        Scope::SearchedAhead => (format!("Next {DAYS_AHEAD} days"), now.timestamp()),
    };
    let first_day = from.to_zoned(zone.clone()).date();
    // The first event of one name may not be the one that comes next.
    let next = found
        .about
        .is_none()
        .then(|| coming(&found.events, from, now))
        .flatten();
    let rows = Rows {
        now,
        next,
        show_place: found.about.is_some(),
    };
    let view = if about_a_time && !asked.range.covers_one_day(zone) {
        CalendarView::Ring
    } else {
        CalendarView::List
    };
    let (days, has_more) = match view {
        CalendarView::List => list(&rows, &found.events, first_day, found.has_more),
        CalendarView::Ring => {
            let days = first_day..=last_day(asked.range, zone);
            ring(&rows, &found.events, days, found.has_more)
        }
    };
    // Every text is cut to its limit, and each view keeps to its own.
    CalendarPanel::new(view, title, days, has_more).ok()
}

/// The whole of `month` (calendar 08), from the events read of it, for the menu
/// and for a question about a month. `None` only if a limit is broken.
pub(super) fn month_panel(
    month: CalendarMonth,
    events: &[Event],
    has_more: bool,
    now: &Zoned,
) -> Option<MonthPanel> {
    let zone = now.time_zone();
    let today = now.date();
    let first = first_of(month);
    let events: Vec<&Event> = events.iter().collect();
    let from = first.to_zoned(zone.clone()).ok()?.timestamp();
    let rows = Rows {
        now,
        next: coming(&events, from, now),
        show_place: false,
    };
    let dates: Vec<Date> = first
        .series(1.day())
        .take_while(|date| *date <= first.last_of_month())
        .collect();
    // Events are read in order of start, so one not read starts no earlier than
    // the last one read: only the days before that one's are complete.
    let known_days = match events.last() {
        _ if !has_more => dates.len(),
        Some(last) => {
            let start = *days_of(last.when, zone).start();
            dates.iter().take_while(|date| **date < start).count()
        }
        None => 0,
    };
    let days = dates
        .iter()
        .enumerate()
        .map(|(index, &date)| {
            let mut on_date = if index < known_days {
                rows.on(date, &events)
            } else {
                Vec::new()
            };
            let total = u32::try_from(on_date.len()).unwrap_or(u32::MAX);
            on_date.truncate(MAX_MONTH_DAY_EVENTS);
            MonthDay {
                label: date.strftime(DAY_FORMAT).to_string(),
                today: date == today,
                total,
                events: on_date,
            }
        })
        .collect();
    MonthPanel::new(
        month,
        first.strftime(MONTH_FORMAT).to_string(),
        neighbour(month, -1, today),
        neighbour(month, 1, today),
        u8::try_from(first.weekday().to_monday_zero_offset()).ok()?,
        u8::try_from(known_days).ok()?,
        days,
    )
    .ok()
}

/// Where the event that comes next is among `events`, which were read from
/// `from`. The first event of a later range may not be the next one.
fn coming(events: &[&Event], from: Timestamp, now: &Zoned) -> Option<usize> {
    if from > now.timestamp() {
        return None;
    }
    events.iter().position(|event| match event.when {
        EventTime::Timed { start, .. } => start >= now.timestamp(),
        EventTime::WholeDays { .. } => false,
    })
}

/// The last date that any of `range` is on. `to` is the first instant outside it.
fn last_day(range: Range, zone: &TimeZone) -> Date {
    let last = range.to.checked_sub(1.nanosecond()).unwrap_or(range.to);
    last.to_zoned(zone.clone()).date()
}

/// The dates an event is on. One that ends at midnight is not on the next day.
fn days_of(when: EventTime, zone: &TimeZone) -> RangeInclusive<Date> {
    match when {
        EventTime::Timed { start, end } => {
            let first = start.to_zoned(zone.clone()).date();
            let end = end.to_zoned(zone.clone()).datetime();
            let last = match end.date().yesterday() {
                // One of no length at midnight is still on its own day.
                Ok(before) if before >= first && ends_on(end, before) => before,
                _ => end.date(),
            };
            first..=last
        }
        EventTime::WholeDays { first, last } => first..=last,
    }
}

/// What every event of one Panel is written with.
struct Rows<'a> {
    now: &'a Zoned,
    /// Where the event that comes next is among those read.
    next: Option<usize>,
    show_place: bool,
}

impl Rows<'_> {
    /// The event at `index` of those read, as `date` shows it.
    fn row(&self, index: usize, event: &Event, date: Date) -> CalendarEvent {
        CalendarEvent {
            time: time_on(date, event.when, self.now),
            title: text(event.title.as_deref()).unwrap_or_else(|| UNTITLED.to_owned()),
            place: self
                .show_place
                .then(|| text(event.place.as_deref()))
                .flatten(),
            // An event over several days is marked once, where it starts.
            next: self.next == Some(index)
                && date == *days_of(event.when, self.now.time_zone()).start(),
        }
    }

    /// Every event of `events` that is on `date`, in the order they were read.
    fn on(&self, date: Date, events: &[&Event]) -> Vec<CalendarEvent> {
        events
            .iter()
            .enumerate()
            .filter(|(_, event)| days_of(event.when, self.now.time_zone()).contains(&date))
            .map(|(index, event)| self.row(index, event, date))
            .collect()
    }

    fn day(&self, date: Date, events: Vec<CalendarEvent>) -> CalendarDay {
        CalendarDay {
            label: day_label(date, self.now.date()),
            events,
        }
    }
}

/// The events under the day each starts, and whether some are not shown. With no
/// event it is the one day, empty.
fn list(
    rows: &Rows<'_>,
    events: &[&Event],
    first_day: Date,
    has_more: bool,
) -> (Vec<CalendarDay>, bool) {
    let mut days: Vec<CalendarDay> = Vec::new();
    for (index, event) in events.iter().take(MAX_CALENDAR_EVENTS).enumerate() {
        // One that began before the range is shown on the range's first day.
        let date = (*days_of(event.when, rows.now.time_zone()).start()).max(first_day);
        let day = rows.day(date, vec![rows.row(index, event, date)]);
        match days.last_mut() {
            Some(last) if last.label == day.label => last.events.extend(day.events),
            _ => days.push(day),
        }
    }
    if days.is_empty() {
        days.push(rows.day(first_day, Vec::new()));
    }
    (days, has_more || events.len() > MAX_CALENDAR_EVENTS)
}

/// Every day of `range` in order, with each event on each day it is on, and
/// whether some events are not shown.
///
/// A day without events reads as free, so the ring ends before a day that is not
/// all known: after the start of the last event read when more were not, and at
/// the row that no longer fits.
fn ring(
    rows: &Rows<'_>,
    events: &[&Event],
    range: RangeInclusive<Date>,
    has_more: bool,
) -> (Vec<CalendarDay>, bool) {
    let zone = rows.now.time_zone();
    let (first, mut last) = range.into_inner();
    // Events are read in order of start: any not read start no earlier.
    if has_more && let Some(event) = events.last() {
        last = last.min((*days_of(event.when, zone).start()).max(first));
    }
    let mut days = Vec::new();
    let mut room = MAX_RING_EVENTS;
    for date in first.series(1.day()).take_while(|date| *date <= last) {
        let mut on_date = rows.on(date, events);
        let cut = on_date.len() > room;
        on_date.truncate(room);
        room -= on_date.len();
        // A day whose every event was dropped is left out, not sent as free.
        if !(cut && on_date.is_empty()) {
            days.push(rows.day(date, on_date));
        }
        if cut {
            return (days, true);
        }
    }
    (days, has_more)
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
