use std::{
    path::Path,
    sync::atomic::{AtomicI64, Ordering},
};

use orb_protocol::MAX_PART_TEXT_CHARS;

use super::*;
use crate::features::unasked::{Saying, SayingKey, Urgency};
use crate::storage::ConversationArchive;

/// 2026-12-30 13:30 UTC.
const HALF_PAST_ONE: i64 = 1_798_637_400_000;
const WEEK_MS: i64 = 7 * 24 * 60 * 60 * 1_000;

/// A clock a test moves; clones share it.
#[derive(Clone)]
struct Clock(Arc<AtomicI64>);

impl Clock {
    fn at(now: i64) -> Self {
        Self(Arc::new(AtomicI64::new(now)))
    }

    fn set(&self, now: i64) {
        self.0.store(now, Ordering::SeqCst);
    }
}

impl WallClock for Clock {
    fn now_unix_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
}

async fn open(path: &Path, clock: &Clock) -> Alerts {
    let repository = ConversationArchive::open(path)
        .await
        .expect("archive opens")
        .unasked_repository()
        .alerts();
    let (alerts, error) = Alerts::open(Some(repository), clock.clone(), TimeZone::UTC).await;
    assert!(error.is_none(), "{error:?}");
    alerts
}

async fn listed(alerts: &Alerts) -> Vec<(AlertKind, String, String)> {
    let listed = alerts.newest(100).await.expect("there is an archive");
    listed
        .expect("read")
        .into_iter()
        .map(|alert| (alert.kind, alert.text, alert.aloud))
        .collect()
}

fn row(kind: AlertKind, text: &str, aloud: &str) -> (AlertKind, String, String) {
    (kind, text.to_owned(), aloud.to_owned())
}

fn event_panel(items: &[&str]) -> BuiltPanel {
    BuiltPanel::new(
        "Coming up".to_owned(),
        vec![PanelPart::List {
            title: "2:00 PM".to_owned(),
            items: items.iter().map(|item| (*item).to_owned()).collect(),
        }],
    )
    .expect("within limits")
}

const LINE: &str = "You have something at two, sir.";

fn saying(key: &str, panel: Option<BuiltPanel>) -> Telling {
    Telling::Say(Saying {
        key: SayingKey(key.to_owned()),
        line: LINE.to_owned(),
        panel,
        urgency: Urgency::Near,
        from_unix_ms: 0,
        until_unix_ms: 1,
    })
}

fn shown(key: &str, panel: BuiltPanel) -> Telling {
    Telling::Show {
        key: SayingKey(key.to_owned()),
        line: LINE.to_owned(),
        panel,
        stays: Duration::from_secs(1),
    }
}

#[tokio::test]
async fn an_event_keeps_its_titles_and_time_and_is_said_by_its_time_alone() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("jarvis.sqlite3");
    let clock = Clock::at(HALF_PAST_ONE);
    let alerts = open(&path, &clock).await;

    // Shown in the quiet hours and said after them: one alert.
    for telling in [
        shown("event:1", event_panel(&["Dentist"])),
        saying("event:1", Some(event_panel(&["Dentist"]))),
        saying("event:2", Some(event_panel(&["Lunch", "Call"]))),
        saying("event:3", None),
    ] {
        alerts.keep_telling(&telling).await.expect("kept");
    }
    // Told again after a restart between the save and the record.
    let alerts = open(&path, &clock).await;
    alerts
        .keep_telling(&saying("event:2", Some(event_panel(&["Lunch", "Call"]))))
        .await
        .expect("kept already");

    let time_only = "Something at 2:00 PM.";
    assert_eq!(
        listed(&alerts).await,
        [
            row(AlertKind::Event, LINE, LINE),
            row(AlertKind::Event, "Lunch, Call, 2:00 PM", time_only),
            row(AlertKind::Event, "Dentist, 2:00 PM", time_only),
        ]
    );
}

#[tokio::test]
async fn long_titles_are_cut_and_their_time_is_kept() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let alerts = open(
        &directory.path().join("jarvis.sqlite3"),
        &Clock::at(HALF_PAST_ONE),
    )
    .await;
    // With ", 2:00 PM" these make exactly 200 characters, and one more.
    let fits = "a".repeat(100);
    let last = "b".repeat(MAX_ALERT_TEXT_CHARS - 100 - ", ".len() - ", 2:00 PM".len());
    let over = format!("{last}b");
    assert!(over.chars().count() <= MAX_PART_TEXT_CHARS);
    for (key, second) in [("fits", &last), ("over", &over)] {
        let telling = saying(key, Some(event_panel(&[&fits, second])));
        alerts.keep_telling(&telling).await.expect("kept");
    }

    let texts: Vec<String> = listed(&alerts).await.into_iter().map(|row| row.1).collect();
    assert_eq!(texts[1], format!("{fits}, {last}, 2:00 PM"));
    assert_eq!(texts[1].chars().count(), MAX_ALERT_TEXT_CHARS);
    let cut: String = over.chars().take(last.len() - 1).collect();
    assert_eq!(texts[0], format!("{fits}, {cut}…, 2:00 PM"));
    assert_eq!(texts[0].chars().count(), MAX_ALERT_TEXT_CHARS);
}

#[tokio::test]
async fn a_line_over_200_characters_is_cut_within_the_limit() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let clock = Clock::at(HALF_PAST_ONE);
    let alerts = open(&directory.path().join("jarvis.sqlite3"), &clock).await;
    let fits = "é".repeat(MAX_ALERT_TEXT_CHARS);
    alerts.keep_notice(&fits).await.expect("kept");
    clock.set(HALF_PAST_ONE + 1);
    alerts.keep_notice(&format!("{fits}x")).await.expect("kept");

    let rows = listed(&alerts).await;
    let cut = format!("{}…", "é".repeat(MAX_ALERT_TEXT_CHARS - 1));
    assert_eq!(rows[1], row(AlertKind::Notice, &fits, &fits));
    assert_eq!(rows[0], row(AlertKind::Notice, &cut, &cut));
}

#[tokio::test]
async fn the_summary_is_one_alert_a_day_and_each_announcement_is_its_own() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let clock = Clock::at(HALF_PAST_ONE);
    let alerts = open(&directory.path().join("jarvis.sqlite3"), &clock).await;

    alerts.keep_summary("Good morning.").await.expect("kept");
    clock.set(HALF_PAST_ONE + 60_000);
    alerts.keep_summary("Good morning.").await.expect("kept");
    alerts.keep_notice("No internet.").await.expect("kept");
    clock.set(HALF_PAST_ONE + 24 * 60 * 60 * 1_000);
    alerts.keep_summary("Good morning.").await.expect("kept");
    alerts.keep_notice("No internet.").await.expect("kept");

    let kinds: Vec<AlertKind> = listed(&alerts).await.into_iter().map(|row| row.0).collect();
    assert_eq!(
        kinds,
        [
            AlertKind::Notice,
            AlertKind::Summary,
            AlertKind::Notice,
            AlertKind::Summary,
        ]
    );
}

#[tokio::test]
async fn an_alert_is_kept_for_seven_days_checked_at_start_and_at_each_save() {
    assert_eq!(ALERTS_KEPT, Duration::from_millis(WEEK_MS.unsigned_abs()));
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("jarvis.sqlite3");
    let clock = Clock::at(HALF_PAST_ONE);
    let alerts = open(&path, &clock).await;
    alerts.keep_notice("old").await.expect("kept");
    let texts = async |alerts: &Alerts| -> Vec<String> {
        listed(alerts).await.into_iter().map(|row| row.1).collect()
    };

    clock.set(HALF_PAST_ONE + WEEK_MS);
    let alerts = open(&path, &clock).await;
    assert_eq!(texts(&alerts).await, ["old"], "seven days old stays");

    clock.set(HALF_PAST_ONE + WEEK_MS + 1);
    let alerts = open(&path, &clock).await;
    assert!(
        texts(&alerts).await.is_empty(),
        "a moment older goes at start"
    );

    alerts.keep_notice("next").await.expect("kept");
    clock.set(HALF_PAST_ONE + 2 * WEEK_MS + 1);
    alerts.keep_notice("at seven days").await.expect("kept");
    assert_eq!(texts(&alerts).await, ["at seven days", "next"]);
    clock.set(HALF_PAST_ONE + 2 * WEEK_MS + 2);
    alerts.keep_notice("later").await.expect("kept");
    assert_eq!(texts(&alerts).await, ["later", "at seven days"]);
}

#[tokio::test]
async fn without_the_archive_nothing_is_kept_and_nothing_fails() {
    let alerts = Alerts::default();

    alerts.keep_notice("No internet.").await.expect("ignored");
    alerts.keep_summary("Good morning.").await.expect("ignored");

    assert!(alerts.newest(1).await.is_none());
    assert!(alerts.added().is_none() && alerts.unseen().is_none());
}
