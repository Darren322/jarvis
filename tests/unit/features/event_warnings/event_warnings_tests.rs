//! The reading loop (speaks-first 02), on tokio's paused clock with a scripted
//! calendar. Each test runs the loop for a while and then drops it.

use std::{cell::RefCell, collections::VecDeque, time::Duration};

use jiff::{SignedDuration, Timestamp, tz, tz::TimeZone};
use tokio::{
    sync::watch,
    time::{Instant, sleep, timeout},
};

use crate::clients::google_calendar::{CalendarError, CalendarEvent, CalendarEvents, EventTime};
use crate::features::timers::WallClock;
use crate::features::unasked::{self, Sayings, Topic};

use super::{EventSource, LastRead, warn_of_events};

fn zone() -> TimeZone {
    TimeZone::fixed(tz::offset(8))
}

fn instant(text: &str) -> Timestamp {
    text.parse().expect("a valid test time")
}

/// A time on 30 December 2026, in [`zone`]. Each test starts at 9:00.
fn at(time: &str) -> Timestamp {
    instant(&format!("2026-12-30T{time}+08:00"))
}

fn dentist(start: &str) -> CalendarEvent {
    let start = at(start);
    CalendarEvent {
        title: Some("Dentist".to_owned()),
        place: None,
        when: EventTime::Timed {
            start,
            end: start + SignedDuration::from_hours(1),
        },
    }
}

/// A wall clock that moves with tokio's paused clock.
struct PausedClock {
    base: Timestamp,
    start: Instant,
}

impl WallClock for PausedClock {
    fn now_unix_ms(&self) -> i64 {
        let elapsed = i64::try_from(self.start.elapsed().as_millis()).expect("tests run briefly");
        self.base.as_millisecond() + elapsed
    }
}

/// What one read of the scripted calendar does.
enum Read {
    Gives(Vec<CalendarEvent>),
    Fails,
}

/// What one read was asked, and when.
struct Asked {
    after: Duration,
    from: Timestamp,
    to: Timestamp,
}

struct Script {
    reads: RefCell<VecDeque<Read>>,
    /// How long each read takes.
    takes: Duration,
    start: Instant,
    asked: RefCell<Vec<Asked>>,
}

impl Script {
    fn new(reads: impl IntoIterator<Item = Read>) -> Self {
        Self {
            reads: RefCell::new(reads.into_iter().collect()),
            takes: Duration::ZERO,
            start: Instant::now(),
            asked: RefCell::default(),
        }
    }

    fn taking(mut self, takes: Duration) -> Self {
        self.takes = takes;
        self
    }

    fn asked_after(&self) -> Vec<Duration> {
        self.asked.borrow().iter().map(|read| read.after).collect()
    }
}

impl EventSource for Script {
    async fn events_between(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<CalendarEvents, CalendarError> {
        self.asked.borrow_mut().push(Asked {
            after: self.start.elapsed(),
            from,
            to,
        });
        sleep(self.takes).await;
        let read = self.reads.borrow_mut().pop_front();
        match read.expect("the script has a read for each one made") {
            Read::Gives(events) => Ok(CalendarEvents {
                events,
                has_more: false,
            }),
            Read::Fails => Err(CalendarError::TooLarge),
        }
    }
}

/// What a run of the loop left behind.
struct Run {
    sayings: watch::Receiver<Sayings>,
    last_read: watch::Receiver<Option<LastRead>>,
    /// Each warning, with how long after the start it was printed.
    warnings: Vec<(Duration, String)>,
}

impl Run {
    /// The keys of what there is to say about events.
    fn keys(&self) -> Vec<String> {
        self.sayings
            .borrow()
            .get(&Topic::Events)
            .into_iter()
            .flatten()
            .map(|saying| saying.key.0.clone())
            .collect()
    }
}

fn key(start: &str) -> String {
    format!("event:{}", at(start).as_millisecond())
}

/// Runs the loop from 9:00 for `duration`, then drops it.
async fn run_for(calendar: &Script, duration: Duration) -> Run {
    let (handle, sayings) = unasked::channel();
    let start = Instant::now();
    let clock = PausedClock {
        base: at("09:00:00"),
        start,
    };
    let warnings = RefCell::new(Vec::new());
    let warn = |line: &str| {
        warnings
            .borrow_mut()
            .push((start.elapsed(), line.to_owned()));
    };
    let (read_sender, last_read) = watch::channel(None);
    let stopped = timeout(
        duration,
        warn_of_events(calendar, zone(), clock, handle, read_sender, warn),
    )
    .await;
    assert!(stopped.is_err(), "the loop never returns");
    Run {
        sayings,
        last_read,
        warnings: warnings.into_inner(),
    }
}

const fn minutes(count: u64) -> Duration {
    Duration::from_secs(count * 60)
}

#[tokio::test(start_paused = true)]
async fn each_read_asks_for_the_whole_of_today_and_tomorrow() {
    let calendar = Script::new([Read::Gives(Vec::new())]);
    run_for(&calendar, minutes(5)).await;
    let asked = calendar.asked.borrow();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].from, instant("2026-12-30T00:00:00+08:00"));
    assert_eq!(asked[0].to, instant("2027-01-01T00:00:00+08:00"));
}

#[tokio::test(start_paused = true)]
async fn the_next_read_comes_10_minutes_after_the_last_ended() {
    let reads = [(); 3].map(|()| Read::Gives(Vec::new()));
    let calendar = Script::new(reads).taking(Duration::from_secs(3));
    run_for(&calendar, minutes(25)).await;
    assert_eq!(
        calendar.asked_after(),
        [0, 603, 1206].map(Duration::from_secs)
    );
}

#[tokio::test(start_paused = true)]
async fn a_moved_event_replaces_its_warning() {
    let calendar = Script::new([
        Read::Gives(vec![dentist("14:00:00")]),
        Read::Gives(vec![dentist("15:00:00")]),
    ]);
    let run = run_for(&calendar, minutes(15)).await;
    assert_eq!(run.keys(), [key("15:00:00")]);
}

#[tokio::test(start_paused = true)]
async fn a_cancelled_event_takes_its_warning_with_it() {
    let calendar = Script::new([
        Read::Gives(vec![dentist("14:00:00")]),
        Read::Gives(Vec::new()),
    ]);
    let run = run_for(&calendar, minutes(15)).await;
    assert_eq!(run.keys(), Vec::<String>::new());
}

#[tokio::test(start_paused = true)]
async fn a_failed_read_keeps_the_last_list() {
    let calendar = Script::new([
        Read::Gives(vec![dentist("14:00:00")]),
        Read::Fails,
        Read::Fails,
    ]);
    let run = run_for(&calendar, minutes(25)).await;
    assert_eq!(run.keys(), [key("14:00:00")]);
}

#[tokio::test(start_paused = true)]
async fn the_last_read_that_worked_is_shared_with_when_it_was_asked_for() {
    let calendar = Script::new([
        Read::Gives(vec![dentist("14:00:00")]),
        Read::Gives(vec![dentist("15:00:00")]),
        Read::Fails,
    ])
    .taking(Duration::from_secs(3));
    let run = run_for(&calendar, minutes(25)).await;
    let last = run.last_read.borrow();
    let last = last.as_ref().expect("two reads worked");
    assert_eq!(last.calendar.events.len(), 1);
    assert_eq!(last.calendar.events[0].when, dentist("15:00:00").when);
    assert_eq!(last.at, at("09:10:03"));
}

#[tokio::test(start_paused = true)]
async fn nothing_is_shared_while_no_read_has_worked() {
    let calendar = Script::new([Read::Fails]);
    let run = run_for(&calendar, minutes(5)).await;
    assert!(run.last_read.borrow().is_none());
}

#[tokio::test(start_paused = true)]
async fn one_warning_is_printed_until_a_read_works_again() {
    let calendar = Script::new([
        Read::Fails,
        Read::Fails,
        Read::Gives(Vec::new()),
        Read::Fails,
        Read::Fails,
    ]);
    let run = run_for(&calendar, minutes(45)).await;
    let line = "Warning: the calendar could not be read for event warnings: \
                Google Calendar reply was too large"
        .to_owned();
    assert_eq!(
        run.warnings,
        [(Duration::ZERO, line.clone()), (minutes(30), line)]
    );
}

#[tokio::test(start_paused = true)]
async fn an_event_that_begins_while_it_is_read_gives_nothing() {
    let calendar =
        Script::new([Read::Gives(vec![dentist("09:00:02")])]).taking(Duration::from_secs(3));
    let run = run_for(&calendar, minutes(5)).await;
    assert_eq!(run.keys(), Vec::<String>::new());
}

#[tokio::test(start_paused = true)]
async fn a_read_is_given_up_after_30_seconds() {
    for (takes_ms, keys, warnings) in [(29_999, 1, 0), (30_001, 0, 1)] {
        let calendar = Script::new([Read::Gives(vec![dentist("14:00:00")])])
            .taking(Duration::from_millis(takes_ms));
        let run = run_for(&calendar, minutes(5)).await;
        assert_eq!(run.keys().len(), keys, "{takes_ms} ms");
        assert_eq!(run.warnings.len(), warnings, "{takes_ms} ms");
    }
}

#[tokio::test(start_paused = true)]
async fn a_read_that_never_ends_does_not_stop_the_next_one() {
    let calendar = Script::new([]).taking(minutes(60));
    let run = run_for(&calendar, minutes(15)).await;
    assert_eq!(
        calendar.asked_after(),
        [Duration::ZERO, Duration::from_secs(30) + minutes(10)]
    );
    assert_eq!(run.warnings.len(), 1);
    assert!(run.warnings[0].1.ends_with("no answer within 30 s"));
}

#[test]
fn a_read_covers_its_own_day_and_the_next_to_the_second() {
    let read = LastRead {
        at: at("09:00:00"),
        calendar: CalendarEvents {
            events: Vec::new(),
            has_more: false,
        },
    };
    let from = instant("2026-12-30T00:00:00+08:00");
    let to = instant("2027-01-01T00:00:00+08:00");
    let second = SignedDuration::from_secs(1);
    let cases = [
        (from, to, true),
        (from - second, to, false),
        (from, to + second, false),
    ];
    for (asked_from, asked_to, covered) in cases {
        assert_eq!(
            read.covers(asked_from, asked_to, &zone()),
            covered,
            "{asked_from} to {asked_to}"
        );
    }
}
