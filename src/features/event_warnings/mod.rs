//! Darren is told of a calendar event shortly before it starts (speaks-first 02).
//!
//! This is the producer of [`Topic::Events`]: it reads today's and tomorrow's
//! events by itself (S2) and publishes what there is to say of them. When that is
//! said is not its business, and it stores nothing. The last list read is shared
//! in memory with the morning summary, so that it needs no request of its own.

mod sayings;

use std::{convert::Infallible, time::Duration};

use jiff::{Timestamp, ToSpan, tz::TimeZone};
use thiserror::Error;
use tokio::{
    sync::watch,
    time::{sleep, timeout},
};

use crate::clients::google_calendar::{CalendarError, CalendarEvents, GoogleCalendar};
use crate::error_chain::error_chain;
use crate::features::timers::WallClock;
use crate::features::unasked::{SayingsHandle, Topic};

pub(crate) use sayings::{SCREEN_TIME, in_words, shown_title, spoken};

/// How long after one read ends the next begins (S2).
const READ_EVERY: Duration = Duration::from_secs(10 * 60);
/// The longest one read is waited for in all. The client's own limits are per
/// request, and one read can make several.
const READ_DEADLINE: Duration = Duration::from_secs(30);

/// Where the events come from: Google, or a test's script.
pub(crate) trait EventSource {
    /// The events that overlap `from` to `to`, in order of start.
    async fn events_between(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<CalendarEvents, CalendarError>;
}

impl EventSource for GoogleCalendar {
    async fn events_between(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<CalendarEvents, CalendarError> {
        // A listing stops at 8, which finished and all-day events would fill.
        self.events_to_search(from, to).await
    }
}

/// The last read that worked. It is kept in memory only.
pub(crate) struct LastRead {
    /// When it was asked for: it holds that day's events and the next day's.
    pub(crate) at: Timestamp,
    pub(crate) calendar: CalendarEvents,
}

impl LastRead {
    /// Whether the list holds every event from `from` to `to`: both are within
    /// the two days that were read, and Google held no more of them.
    pub(crate) fn covers(&self, from: Timestamp, to: Timestamp, zone: &TimeZone) -> bool {
        let (first, end) = days_read(self.at, zone);
        !self.calendar.has_more && from >= first && to <= end
    }
}

/// Why a read gave no list.
#[derive(Debug, Error)]
enum ReadError {
    #[error(transparent)]
    Calendar(#[from] CalendarError),
    #[error("no answer within {} s", READ_DEADLINE.as_secs())]
    TimedOut,
}

/// Reads the calendar at once and then [`READ_EVERY`] after each read ends,
/// publishes the warnings of each list read and puts the list in `last_read`. A
/// read that fails changes neither; `warn` gets one line when reading starts to
/// fail.
///
/// Never returns; safe to drop at any `.await`, as nothing is kept.
pub(crate) async fn warn_of_events(
    calendar: &impl EventSource,
    zone: TimeZone,
    clock: impl WallClock,
    sayings: SayingsHandle,
    last_read: watch::Sender<Option<LastRead>>,
    warn: impl Fn(&str),
) -> Infallible {
    let now = || {
        Timestamp::from_millisecond(clock.now_unix_ms())
            .expect("a wall clock reads a time that jiff holds")
    };
    let mut is_failing = false;
    loop {
        let at = now();
        match read(calendar, &zone, at).await {
            Ok(calendar) => {
                is_failing = false;
                // An event may have begun while it was read.
                let warnings = sayings::event_sayings(&calendar.events, &zone, now());
                sayings.publish(Topic::Events, warnings);
                last_read.send_replace(Some(LastRead { at, calendar }));
            }
            Err(error) => {
                if !is_failing {
                    warn(&format!(
                        "Warning: the calendar could not be read for event warnings: {}",
                        error_chain(&error)
                    ));
                }
                is_failing = true;
            }
        }
        sleep(READ_EVERY).await;
    }
}

/// What a read made at `now` asks for: from the start of that day to the end of
/// the next.
fn days_read(now: Timestamp, zone: &TimeZone) -> (Timestamp, Timestamp) {
    let today = now.to_zoned(zone.clone()).date();
    let start_of = |date: jiff::civil::Date| {
        date.to_zoned(zone.clone())
            .expect("a day next to today is within jiff's range")
            .timestamp()
    };
    (start_of(today), start_of(today.saturating_add(2.days())))
}

/// The events from the start of today to the end of tomorrow.
async fn read(
    calendar: &impl EventSource,
    zone: &TimeZone,
    now: Timestamp,
) -> Result<CalendarEvents, ReadError> {
    let (from, to) = days_read(now, zone);
    let events = calendar.events_between(from, to);
    Ok(timeout(READ_DEADLINE, events)
        .await
        .map_err(|_| ReadError::TimedOut)??)
}

#[cfg(test)]
#[path = "../../../tests/unit/features/event_warnings/event_warnings_tests.rs"]
mod tests;
