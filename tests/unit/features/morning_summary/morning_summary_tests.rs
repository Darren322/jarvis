//! When a tap brings the summary, and what of the board it takes. The words are
//! tested in `wording_tests`.

use std::{
    future,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

use jiff::{Timestamp, tz, tz::TimeZone};
use tempfile::TempDir;
use tokio::{sync::watch, time::Instant};

use crate::clients::google_calendar::{CalendarEvent, CalendarEvents, EventTime};
use crate::features::board::Board;
use crate::features::event_warnings::LastRead;
use crate::features::timers::WallClock;
use crate::features::unasked::{self, Saying, SayingKey, Telling, Topic, Unasked, Urgency};
use crate::storage::ConversationArchive;

use super::{Unprompted, waiting_cards};

fn zone() -> TimeZone {
    TimeZone::fixed(tz::offset(8))
}

fn instant(day: u8, time: &str) -> Timestamp {
    format!("2026-12-{day}T{time}+08:00")
        .parse()
        .expect("a valid test time")
}

/// A wall clock the test sets.
#[derive(Clone)]
struct SetClock(Arc<AtomicI64>);

impl SetClock {
    fn at(day: u8, time: &str) -> Self {
        let clock = Self(Arc::default());
        clock.set(day, time);
        clock
    }

    fn set(&self, day: u8, time: &str) {
        self.0
            .store(instant(day, time).as_millisecond(), Ordering::SeqCst);
    }
}

impl WallClock for SetClock {
    fn now_unix_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// A read of `day` at 7:00 with one event at 10:00.
fn read_of(day: u8) -> LastRead {
    let start = instant(day, "10:00:00");
    LastRead {
        at: instant(day, "07:00:00"),
        calendar: CalendarEvents {
            events: vec![CalendarEvent {
                title: Some("Dentist".to_owned()),
                place: None,
                when: EventTime::Timed {
                    start,
                    end: instant(day, "11:00:00"),
                },
            }],
            has_more: false,
        },
    }
}

async fn open_unasked(
    published: watch::Receiver<unasked::Sayings>,
    clock: &SetClock,
    archive: Option<&Path>,
) -> Unasked {
    let repository = match archive {
        Some(path) => Some(
            ConversationArchive::open(path)
                .await
                .expect("archive opens")
                .unasked_repository(),
        ),
        None => None,
    };
    let (unasked, error) = Unasked::open(published, repository, clock.clone(), zone()).await;
    assert!(error.is_none());
    unasked
}

async fn open(clock: &SetClock, archive: Option<&Path>, read: Option<LastRead>) -> Unprompted {
    Unprompted {
        unasked: open_unasked(unasked::channel().1, clock, archive).await,
        calendar: watch::channel(read).1,
    }
}

fn no_board() -> Board {
    Board::new(PathBuf::from("no/board/here"), None)
}

/// A board directory with `count` tickets that wait for Darren.
fn waiting_board(count: usize) -> (TempDir, Board) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let issues = dir.path().join("epic/issues");
    std::fs::create_dir_all(&issues).expect("directories");
    for number in 1..=count {
        std::fs::write(
            issues.join(format!("{number:02}-a.md")),
            "# 01: A\n\nStatus: ready-for-human\n",
        )
        .expect("writes");
    }
    let board = Board::new(dir.path().to_owned(), None);
    (dir, board)
}

#[tokio::test]
async fn a_tap_brings_the_summary_at_any_hour_of_the_day_which_begins_at_4() {
    for (time, is_due) in [
        ("00:00:00", false),
        ("03:59:59", false),
        ("04:00:00", true),
        ("12:20:00", true),
        ("23:59:59", true),
    ] {
        let clock = SetClock::at(30, time);
        let mut unprompted = open(&clock, None, None).await;
        let summary = unprompted.morning_summary(&no_board()).await;
        assert_eq!(summary.is_some(), is_due, "{time}");
    }
}

#[tokio::test]
async fn it_holds_the_events_read_and_the_cards_that_wait() {
    let clock = SetClock::at(30, "08:40:00");
    let mut unprompted = open(&clock, None, Some(read_of(30))).await;
    let (_dir, board) = waiting_board(3);

    let summary = unprompted
        .morning_summary(&board)
        .await
        .expect("the first of the day");

    assert_eq!(
        summary.line,
        "Good morning, sir. You have one thing today, at ten. Three cards wait for you."
    );
    assert!(summary.panel.is_some());
    assert_eq!(summary.warnings, Vec::<String>::new());
}

#[tokio::test]
async fn a_second_tap_gets_none_and_the_next_day_does() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("jarvis.sqlite3");
    let clock = SetClock::at(30, "08:40:00");
    let mut unprompted = open(&clock, Some(&path), None).await;
    assert!(unprompted.morning_summary(&no_board()).await.is_some());
    clock.set(30, "09:00:00");
    assert!(unprompted.morning_summary(&no_board()).await.is_none());
    drop(unprompted);

    let mut unprompted = open(&clock, Some(&path), None).await;
    assert!(
        unprompted.morning_summary(&no_board()).await.is_none(),
        "after a restart"
    );
    clock.set(31, "08:00:00");
    assert!(
        unprompted.morning_summary(&no_board()).await.is_some(),
        "the next day"
    );
}

/// Up late, he still hears it in the morning.
#[tokio::test]
async fn a_tap_after_midnight_does_not_take_the_next_mornings_summary() {
    let clock = SetClock::at(30, "20:00:00");
    let mut unprompted = open(&clock, None, None).await;
    assert!(unprompted.morning_summary(&no_board()).await.is_some());
    clock.set(31, "00:30:00");
    assert!(unprompted.morning_summary(&no_board()).await.is_none());
    clock.set(31, "09:00:00");
    assert!(unprompted.morning_summary(&no_board()).await.is_some());
}

#[tokio::test]
async fn without_the_archive_it_is_still_once_until_a_restart() {
    let clock = SetClock::at(30, "08:40:00");
    let mut unprompted = open(&clock, None, None).await;
    assert!(unprompted.morning_summary(&no_board()).await.is_some());
    assert!(unprompted.morning_summary(&no_board()).await.is_none());
}

/// It does not wait for the ten minutes, and it counts for them.
#[tokio::test(start_paused = true)]
async fn the_summary_counts_for_the_ten_minutes_and_does_not_wait_for_them() {
    let clock = SetClock::at(30, "08:40:00");
    let (sayings, published) = unasked::channel();
    let mut unprompted = Unprompted {
        unasked: open_unasked(published, &clock, None).await,
        calendar: watch::channel(None).1,
    };
    let saying = |key: &str, urgency| Saying {
        key: SayingKey(key.to_owned()),
        line: format!("Line of {key}."),
        panel: None,
        urgency,
        from_unix_ms: instant(30, "08:00:00").as_millisecond(),
        until_unix_ms: instant(30, "12:00:00").as_millisecond(),
    };
    // Something said a moment ago does not hold the summary back.
    let before = Telling::Say(saying("before", Urgency::Near));
    unprompted
        .unasked
        .record(&before)
        .await
        .expect("nothing to store");
    assert!(unprompted.morning_summary(&no_board()).await.is_some());

    clock.set(30, "08:49:59");
    sayings.publish(Topic::Events, vec![saying("waits", Urgency::CanWait)]);
    let told = tokio::time::timeout(Duration::from_secs(1), unprompted.unasked.next()).await;
    assert!(told.is_err(), "within ten minutes: {told:?}");
    clock.set(30, "08:50:00");
    let told = tokio::time::timeout(Duration::from_secs(11), unprompted.unasked.next()).await;
    assert_eq!(
        told.expect("ten minutes later"),
        Telling::Say(saying("waits", Urgency::CanWait))
    );
}

#[tokio::test(start_paused = true)]
async fn a_board_that_is_not_read_in_500_ms_is_left_out() {
    let started = Instant::now();
    let error = waiting_cards(future::pending())
        .await
        .expect_err("it never answers");
    assert_eq!(started.elapsed(), Duration::from_millis(500));
    assert_eq!(error.to_string(), "it was not read within 500 ms");

    for (takes_ms, is_read) in [(499, true), (501, false)] {
        let read = async {
            tokio::time::sleep(Duration::from_millis(takes_ms)).await;
            Ok(crate::features::board::BoardRead {
                panel: None,
                unread: Vec::new(),
                unkept: None,
            })
        };
        assert_eq!(waiting_cards(read).await.is_ok(), is_read, "{takes_ms} ms");
    }
}

#[tokio::test]
async fn a_board_that_cannot_be_read_is_left_out_with_one_warning() {
    let dir = tempfile::tempdir().expect("a temporary directory");
    // A file where the directory of the tickets should be.
    let not_a_directory = dir.path().join("specs");
    std::fs::write(&not_a_directory, "").expect("writes");
    let clock = SetClock::at(30, "08:40:00");
    let mut unprompted = open(&clock, None, Some(read_of(30))).await;

    let summary = unprompted
        .morning_summary(&Board::new(not_a_directory.clone(), None))
        .await
        .expect("said without the board");

    assert_eq!(
        summary.line,
        "Good morning, sir. You have one thing today, at ten."
    );
    assert_eq!(summary.warnings.len(), 1);
    let warning = &summary.warnings[0];
    assert!(
        warning.starts_with("the board was left out of the summary: "),
        "{warning}"
    );
}

/// A board that is not there holds no card, and that is nothing to warn of.
#[tokio::test]
async fn no_board_is_no_warning() {
    let clock = SetClock::at(30, "08:40:00");
    let mut unprompted = open(&clock, None, None).await;
    let summary = unprompted
        .morning_summary(&no_board())
        .await
        .expect("the first of the day");
    assert_eq!(summary.line, "Good morning, sir.");
    assert_eq!(summary.warnings, Vec::<String>::new());
}

/// Speaks-first 08.
#[tokio::test]
async fn asking_brings_it_each_time_and_leaves_the_first_tap_its_own() {
    let clock = SetClock::at(30, "01:00:00");
    let mut unprompted = open(&clock, None, None).await;
    for time in ["01:00:00", "08:40:00", "08:41:00"] {
        clock.set(30, time);
        let summary = unprompted
            .summary_on_request(&no_board())
            .await
            .expect("at any hour");
        assert_eq!(
            summary.line, "Good morning, sir. I cannot tell what is on your calendar.",
            "{time}"
        );
    }
    assert!(unprompted.morning_summary(&no_board()).await.is_some());
    assert!(unprompted.summary_on_request(&no_board()).await.is_some());
}
