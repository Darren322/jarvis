use std::path::Path;

use super::*;
use crate::storage::ConversationArchive;

async fn open(path: &Path) -> AlertsRepository {
    ConversationArchive::open(path)
        .await
        .expect("archive opens")
        .unasked_repository()
        .alerts()
}

fn alert(key: &str) -> NewAlert {
    NewAlert {
        kind: AlertKind::Event,
        key: key.to_owned(),
        text: format!("text of {key}"),
        aloud: format!("aloud of {key}"),
    }
}

async fn texts(alerts: &AlertsRepository) -> Vec<String> {
    let listed = alerts.newest(100).await.expect("read");
    listed.into_iter().map(|alert| alert.text).collect()
}

#[tokio::test]
async fn an_alert_is_kept_once_newest_first_and_across_a_restart() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("jarvis.sqlite3");
    let alerts = open(&path).await;
    let mut added = alerts.added();
    alerts.add(alert("a"), 10, 0).await.expect("kept");
    alerts.add(alert("b"), 20, 0).await.expect("kept");
    assert!(added.has_changed().expect("the sender lives"));
    added.mark_unchanged();

    // Told again after a restart: the first one stands.
    drop(alerts);
    let alerts = open(&path).await;
    let mut added = alerts.added();
    alerts.add(alert("a"), 30, 0).await.expect("kept already");

    assert!(!added.has_changed().expect("the sender lives"));
    added.mark_unchanged();
    let listed = alerts.newest(100).await.expect("read");
    let ids: Vec<i64> = listed.iter().map(|alert| alert.id.0).collect();
    assert_eq!(ids, [2, 1]);
    assert_eq!(
        listed[1],
        Alert {
            id: AlertId(1),
            kind: AlertKind::Event,
            text: "text of a".to_owned(),
            aloud: "aloud of a".to_owned(),
            at_unix_ms: 10,
            is_seen: false,
        }
    );
    assert_eq!(alerts.newest(1).await.expect("read").len(), 1);
}

#[tokio::test]
async fn every_kind_reads_back_as_it_was_kept() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let alerts = open(&directory.path().join("jarvis.sqlite3")).await;
    let kinds = [
        AlertKind::Event,
        AlertKind::Summary,
        AlertKind::Timer,
        AlertKind::Notice,
    ];
    for (at, kind) in (0..).zip(kinds) {
        let alert = NewAlert {
            kind,
            ..alert(kind.as_sql())
        };
        alerts.add(alert, at, 0).await.expect("kept");
    }

    let listed = alerts.newest(4).await.expect("read");
    let read: Vec<AlertKind> = listed.iter().rev().map(|alert| alert.kind).collect();
    assert_eq!(read, kinds);
}

#[tokio::test]
async fn what_was_told_before_the_cut_goes_and_what_was_told_at_it_stays() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let alerts = open(&directory.path().join("jarvis.sqlite3")).await;
    alerts.add(alert("before"), 999, 0).await.expect("kept");
    alerts.add(alert("at"), 1_000, 0).await.expect("kept");

    alerts.drop_older(1_000).await.expect("dropped");
    assert_eq!(texts(&alerts).await, ["text of at"]);

    // Adding one drops the old ones too.
    alerts.add(alert("new"), 5_000, 1_001).await.expect("kept");
    assert_eq!(texts(&alerts).await, ["text of new"]);
}

#[tokio::test]
async fn only_the_rows_named_are_seen_and_that_survives_a_restart() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("jarvis.sqlite3");
    let alerts = open(&path).await;
    let unseen = alerts.unseen();
    for (at, key) in (1..).zip(["a", "b", "c"]) {
        alerts.add(alert(key), at, 0).await.expect("kept");
    }
    assert_eq!(*unseen.borrow(), 3);

    alerts
        .mark_seen(vec![AlertId(1), AlertId(3), AlertId(99)])
        .await
        .expect("marked");
    assert_eq!(*unseen.borrow(), 1);

    drop(alerts);
    let alerts = open(&path).await;
    let unseen = alerts.unseen();
    alerts.drop_older(0).await.expect("counted");
    assert_eq!(*unseen.borrow(), 1);
    let seen: Vec<bool> = alerts
        .newest(3)
        .await
        .expect("read")
        .iter()
        .map(|alert| alert.is_seen)
        .collect();
    assert_eq!(seen, [true, false, true]);
}
