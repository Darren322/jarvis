//! Offline 02 through its real parts: the monitor, the producer and the one place
//! that decides, on tokio's paused clock, with a scripted internet and no
//! sockets. Times are seconds after the start.

use std::{future::Future, path::Path};

use jiff::tz::TimeZone;
use tempfile::TempDir;
use tokio::{
    task::JoinHandle,
    time::{sleep_until, timeout_at},
};

use super::super::{Check, InternetHandle, channel};
use super::*;
use crate::clients::internet::Reach;
use crate::features::control::CloudFeatures;
use crate::features::unasked::{self, Alerts, Telling, Unasked};
use crate::storage::{AlertKind, ConversationArchive};

/// Noon in UTC.
const NOON: i64 = 1_799_064_000_000;
const HOUR_MS: i64 = 60 * 60 * 1_000;
/// Where only the screen tells.
const ONE_AT_NIGHT: i64 = NOON - 11 * HOUR_MS;
const SEVEN_IN_THE_MORNING: i64 = NOON - 5 * HOUR_MS;
const FOR_EVER: u64 = u64::MAX;
const WAITS: &str = "The calendar and code questions must wait.";
const GONE_LINE: &str = "I have lost the internet, sir. The calendar and code questions must \
     wait. The rest of me is fine.";

#[derive(Clone, Copy)]
struct PausedClock {
    origin: Instant,
    at_origin: i64,
}

impl WallClock for PausedClock {
    fn now_unix_ms(&self) -> i64 {
        self.at_origin + millis(self.origin.elapsed())
    }
}

/// An internet that does not answer from the first second of each pair until just
/// before the second one.
struct Outages {
    origin: Instant,
    outages: Vec<(u64, u64)>,
}

impl Check for Outages {
    async fn check(&self) -> Reach {
        let now = self.origin.elapsed().as_secs();
        let is_down = self
            .outages
            .iter()
            .any(|&(from, to)| (from..to).contains(&now));
        if is_down {
            Reach::Unanswered
        } else {
            Reach::Answered
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Did {
    SaysGone,
    SaysBack,
    ShowsGone,
    ShowsBack,
}
use Did::{SaysBack, SaysGone, ShowsBack, ShowsGone};

/// One run of Jarvis, as far as this concerns.
struct Run {
    origin: Instant,
    unasked: Unasked,
    internet: InternetHandle,
    tasks: [JoinHandle<Infallible>; 2],
}

impl Drop for Run {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// Runs `work` with the clock held still: SQLite answers from a thread of its
/// own, and a paused clock would otherwise run on while it is waited for.
async fn still<T>(work: impl Future<Output = T>) -> T {
    let busy = tokio::spawn(async {
        loop {
            tokio::task::yield_now().await;
        }
    });
    let done = work.await;
    busy.abort();
    done
}

/// Starts at the wall time `at`, with `outages` in seconds from then.
async fn start(at: i64, outages: &[(u64, u64)], archive: Option<&Path>) -> Run {
    start_with(at, outages, archive, true).await
}

async fn start_with(at: i64, outages: &[(u64, u64)], archive: Option<&Path>, polls: bool) -> Run {
    let repository = match archive {
        Some(path) => Some(
            still(ConversationArchive::open(path))
                .await
                .expect("archive opens")
                .unasked_repository(),
        ),
        None => None,
    };
    let origin = Instant::now();
    let clock = PausedClock {
        origin,
        at_origin: at,
    };
    let (sayings, published) = unasked::channel();
    let alerts_repository = repository.as_ref().map(|repository| repository.alerts());
    let (unasked, error) = still(Unasked::open(published, repository, clock, TimeZone::UTC)).await;
    assert!(error.is_none(), "{error:?}");
    let (alerts, error) = still(Alerts::open(alerts_repository, clock, TimeZone::UTC)).await;
    assert!(error.is_none(), "{error:?}");
    let unasked = unasked.with_alerts(alerts);

    let (internet, monitor) = channel(Outages {
        origin,
        outages: outages.to_vec(),
    });
    let monitor = if polls {
        monitor
    } else {
        monitor.only_when_asked()
    };
    let producer = tokio::spawn(tell_of_internet(
        WAITS.to_owned(),
        internet.follow(),
        unasked.follow_told(),
        clock,
        sayings,
    ));
    Run {
        origin,
        unasked,
        internet,
        tasks: [tokio::spawn(monitor.run()), producer],
    }
}

impl Run {
    fn at(&self, secs: u64) -> Instant {
        self.origin + Duration::from_secs(secs)
    }

    /// Lets the time pass without listening, as while Jarvis answers.
    async fn busy_until(&self, secs: u64) {
        sleep_until(self.at(secs)).await;
    }

    /// Idle until `secs`: tells what comes, as the REPL does.
    async fn idle_until(&mut self, secs: u64) -> Vec<(u64, Did)> {
        let mut did = Vec::new();
        let deadline = self.at(secs);
        while let Ok(telling) = timeout_at(deadline, self.unasked.next()).await {
            let at = self.origin.elapsed().as_secs();
            did.push((at, what(&telling)));
            still(async {
                let kept = self.unasked.alerts().keep_telling(&telling).await;
                kept.expect("kept");
                self.unasked.record(&telling).await.expect("recorded");
            })
            .await;
        }
        did
    }

    /// What is there to tell at exactly `secs`, after being busy until then.
    async fn at_second(&mut self, secs: u64) -> Vec<Did> {
        self.busy_until(secs).await;
        self.idle_until(secs)
            .await
            .into_iter()
            .map(|(_, did)| did)
            .collect()
    }
}

fn what(telling: &Telling) -> Did {
    let (key, is_said) = match telling {
        Telling::Say(saying) => (&saying.key, true),
        Telling::Show { key, .. } => (key, false),
    };
    match (
        InternetKey::of(key).expect("only the internet publishes"),
        is_said,
    ) {
        (InternetKey::Gone { .. }, true) => SaysGone,
        (InternetKey::Back { .. }, true) => SaysBack,
        (InternetKey::Gone { .. }, false) => ShowsGone,
        (InternetKey::Back { .. }, false) => ShowsBack,
    }
}

fn archive() -> (TempDir, std::path::PathBuf) {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("jarvis.sqlite3");
    (directory, path)
}

#[tokio::test(start_paused = true)]
async fn it_is_told_60_seconds_after_the_first_failed_check() {
    // Down from the start, and from a check that follows answered ones: the
    // first failed check is at 0 and at 30, the second 10 s later.
    for (outage_from, first_failed) in [(0, 0), (5, 30)] {
        let mut run = start(NOON, &[(outage_from, FOR_EVER)], None).await;
        assert_eq!(run.at_second(first_failed + 59).await, []);
        assert_eq!(run.at_second(first_failed + 60).await, [SaysGone]);
        assert_eq!(run.idle_until(3600).await, [], "one outage, one line");
    }
}

#[tokio::test(start_paused = true)]
async fn a_break_of_under_a_minute_says_nothing() {
    let mut run = start(NOON, &[(0, 45)], None).await;
    assert_eq!(run.idle_until(3600).await, []);
}

#[tokio::test(start_paused = true)]
async fn back_is_said_ten_minutes_after_gone_and_no_sooner() {
    // Back at 130, seventy seconds after "gone".
    let mut run = start(NOON, &[(0, 125)], None).await;
    assert_eq!(
        run.idle_until(3600).await,
        [(60, SaysGone), (660, SaysBack)]
    );
}

#[tokio::test(start_paused = true)]
async fn a_return_before_gone_could_be_said_says_neither() {
    let mut run = start(NOON, &[(0, 115)], None).await;
    run.busy_until(200).await;
    assert_eq!(run.idle_until(3600).await, []);
}

#[tokio::test(start_paused = true)]
async fn an_internet_that_goes_again_takes_back_that_it_is_back() {
    let mut run = start(NOON, &[(0, 125), (305, 1205)], None).await;
    // "Back" would be due at 660. He still believes it is gone, which is so.
    assert_eq!(
        run.idle_until(3600).await,
        [(60, SaysGone), (1210, SaysBack)]
    );
}

#[tokio::test(start_paused = true)]
async fn after_one_failed_check_nothing_is_said_of_a_return() {
    let mut run = start(NOON, &[(0, 125), (665, 675)], None).await;
    // Listening from 75 makes "back" due at 675, between the failed check at 670
    // and the one at 680 that answers.
    assert_eq!(run.at_second(75).await, [SaysGone]);
    assert_eq!(run.at_second(675).await, []);
    assert_eq!(run.at_second(681).await, [SaysBack]);
}

#[tokio::test(start_paused = true)]
async fn two_outages_on_one_day_are_both_told() {
    let mut run = start(NOON, &[(0, 125), (3605, 3725)], None).await;
    assert_eq!(
        run.idle_until(7200).await,
        [
            (60, SaysGone),
            (660, SaysBack),
            (3670, SaysGone),
            (4270, SaysBack)
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn at_night_another_outage_is_shown_ten_minutes_after_the_last() {
    // What is only shown does not count for S7, so this is the producer's limit.
    let mut run = start(ONE_AT_NIGHT, &[(0, 125), (155, FOR_EVER)], None).await;
    assert_eq!(
        run.idle_until(200).await,
        [(60, ShowsGone), (130, ShowsBack)]
    );
    assert_eq!(run.at_second(659).await, []);
    assert_eq!(run.at_second(660).await, [ShowsGone]);
}

#[tokio::test(start_paused = true)]
async fn shown_at_night_and_still_gone_at_eight_it_is_said_once_as_one_alert() {
    let (_directory, path) = archive();
    let mut run = start(SEVEN_IN_THE_MORNING, &[(0, FOR_EVER)], Some(&path)).await;
    assert_eq!(
        run.idle_until(7200).await,
        [(60, ShowsGone), (3600, SaysGone)]
    );
    let alerts = still(run.unasked.alerts().newest(10)).await;
    let rows: Vec<_> = alerts
        .expect("there is an archive")
        .expect("read")
        .into_iter()
        .map(|alert| (alert.kind, alert.text, alert.aloud))
        .collect();
    let line = GONE_LINE.to_owned();
    assert_eq!(rows, [(AlertKind::Notice, line.clone(), line)]);
}

#[tokio::test(start_paused = true)]
async fn a_return_shown_in_the_last_half_hour_of_the_night_is_said_at_eight() {
    // Back at 7:50, and at 7:30, a second more than half an hour before eight.
    let at_eight = [
        (
            3005,
            vec![(60, ShowsGone), (3010, ShowsBack), (3600, SaysBack)],
        ),
        (1775, vec![(60, ShowsGone), (1780, ShowsBack)]),
    ];
    for (back_after, expected) in at_eight {
        let mut run = start(SEVEN_IN_THE_MORNING, &[(0, back_after)], None).await;
        assert_eq!(run.idle_until(7200).await, expected, "{back_after}");
    }
}

#[tokio::test(start_paused = true)]
async fn that_it_is_back_is_news_for_30_minutes() {
    // Back at 130.
    for (listens_from, expected) in [(130 + 1799, vec![SaysBack]), (130 + 1800, vec![])] {
        let mut run = start(NOON, &[(0, 125)], None).await;
        assert_eq!(run.idle_until(100).await, [(60, SaysGone)]);
        assert_eq!(run.at_second(listens_from).await, expected);
    }
}

#[tokio::test(start_paused = true)]
async fn a_single_failed_check_does_not_start_the_30_minutes_again() {
    // Back at 130; the check at 1030 fails and the next answers.
    let mut run = start(NOON, &[(0, 125), (1025, 1035)], None).await;
    assert_eq!(run.idle_until(100).await, [(60, SaysGone)]);
    assert_eq!(run.at_second(130 + 1800).await, []);
}

#[tokio::test(start_paused = true)]
async fn after_a_return_that_could_not_be_said_the_next_outage_is_told() {
    let mut run = start(NOON, &[(0, 125), (2005, FOR_EVER)], None).await;
    assert_eq!(run.idle_until(100).await, [(60, SaysGone)]);
    run.busy_until(2400).await;
    assert_eq!(run.idle_until(3600).await, [(2400, SaysGone)]);
}

#[tokio::test(start_paused = true)]
async fn without_checks_of_its_own_nothing_is_said() {
    let mut run = start_with(NOON, &[(0, FOR_EVER)], None, false).await;
    // "Are you online?", twice.
    for _ in 0..2 {
        run.internet.check_now().await.expect("the monitor runs");
    }
    assert_eq!(run.internet.state(), Connectivity::NoInternet);
    assert_eq!(run.idle_until(3600).await, []);
}

/// A run that told at 60 that the internet was gone, and ended.
async fn told_gone_and_stopped(path: &Path) {
    let mut run = start(NOON, &[(0, FOR_EVER)], Some(path)).await;
    assert_eq!(run.idle_until(100).await, [(60, SaysGone)]);
}

#[tokio::test(start_paused = true)]
async fn a_restart_during_an_outage_does_not_say_it_again_and_its_end_is_told() {
    let (_directory, path) = archive();
    told_gone_and_stopped(&path).await;

    let mut run = start(NOON + HOUR_MS, &[(0, 305)], Some(&path)).await;
    assert_eq!(run.idle_until(3600).await, [(310, SaysBack)]);

    // And once that is said, a third run says nothing of it.
    let mut run = start(NOON + 3 * HOUR_MS, &[], Some(&path)).await;
    assert_eq!(run.idle_until(3600).await, []);
}

#[tokio::test(start_paused = true)]
async fn a_restart_with_the_internet_back_says_so() {
    let (_directory, path) = archive();
    told_gone_and_stopped(&path).await;

    let mut run = start(NOON + HOUR_MS, &[], Some(&path)).await;
    assert_eq!(run.idle_until(3600).await, [(0, SaysBack)]);
}

#[tokio::test(start_paused = true)]
async fn an_outage_told_more_than_a_day_before_the_start_is_forgotten() {
    const DAY_MS: i64 = 24 * HOUR_MS;
    // It was told at 60 s after noon.
    let cases = [
        (NOON + 60_000 + DAY_MS, vec![]),
        (NOON + 60_000 + DAY_MS + 1, vec![(60, SaysGone)]),
    ];
    for (restart, expected) in cases {
        let (_directory, path) = archive();
        told_gone_and_stopped(&path).await;
        let mut run = start(restart, &[(0, FOR_EVER)], Some(&path)).await;
        assert_eq!(run.idle_until(100).await, expected, "{restart}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_restart_before_it_was_told_tells_it_a_minute_after_the_start() {
    let (_directory, path) = archive();
    let mut run = start(NOON, &[(0, FOR_EVER)], Some(&path)).await;
    assert_eq!(run.idle_until(50).await, []);
    drop(run);

    let mut run = start(NOON + 50_000, &[(0, FOR_EVER)], Some(&path)).await;
    assert_eq!(run.idle_until(100).await, [(60, SaysGone)]);
}

#[tokio::test(start_paused = true)]
async fn a_return_shown_at_night_is_not_said_after_a_restart_in_the_day() {
    let (_directory, path) = archive();
    let mut run = start(ONE_AT_NIGHT, &[(0, 125)], Some(&path)).await;
    assert_eq!(
        run.idle_until(200).await,
        [(60, ShowsGone), (130, ShowsBack)]
    );
    drop(run);

    let mut run = start(NOON, &[], Some(&path)).await;
    assert_eq!(run.idle_until(3600).await, []);
}

/// What the monitor publishes when an outage is proven, without running one.
fn proven(connectivity: Connectivity, failing_since: Option<Instant>) -> Proven {
    Proven {
        connectivity,
        failing_since,
    }
}

#[tokio::test(start_paused = true)]
async fn the_lines_name_what_is_set_up_and_each_has_its_card() {
    let mut told = Vec::new();
    for bits in 1..8_u8 {
        let waits = CloudFeatures {
            calendar: bits & 1 != 0,
            code_questions: bits & 2 != 0,
            web_search: bits & 4 != 0,
        }
        .must_wait()
        .expect("something is set up");
        let mut notices = Notices::new(&waits, NOON);
        let list = notices.sayings(
            proven(Connectivity::NoNetwork, Some(Instant::now())),
            &Told::default(),
            NOON,
        );
        let [gone] = list.as_slice() else {
            panic!("one line: {list:?}");
        };
        assert!(gone.panel.is_some(), "too long for its card: {}", gone.line);
        assert_eq!(gone.urgency, Urgency::CanWait);
        told.push(gone.line.clone());
    }
    assert_eq!(
        told[0],
        "I have lost the internet, sir. The calendar must wait. The rest of me is fine."
    );
    assert_eq!(
        told[6],
        "I have lost the internet, sir. The calendar, web searches and code questions must \
         wait. The rest of me is fine."
    );
}
