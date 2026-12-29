use std::{path::Path, time::Duration};

use tokio::time::Instant;

use super::*;
use crate::storage::ConversationArchive;

/// Noon in UTC, moving with tokio's paused clock.
const NOON: i64 = 1_799_064_000_000;

struct PausedClock(Instant);

impl WallClock for PausedClock {
    fn now_unix_ms(&self) -> i64 {
        NOON + i64::try_from(self.0.elapsed().as_millis()).expect("tests run briefly")
    }
}

fn saying(key: &str, from_unix_ms: i64) -> Saying {
    Saying {
        key: SayingKey(key.to_owned()),
        line: format!("Line of {key}."),
        panel: None,
        urgency: Urgency::Near,
        from_unix_ms,
        until_unix_ms: NOON + 3_600_000,
    }
}

async fn open(published: watch::Receiver<Sayings>, path: Option<&Path>) -> Unasked {
    let repository = match path {
        Some(path) => Some(
            ConversationArchive::open(path)
                .await
                .expect("archive opens")
                .unasked_repository(),
        ),
        None => None,
    };
    let (unasked, error) = Unasked::open(
        published,
        repository,
        PausedClock(Instant::now()),
        TimeZone::UTC,
    )
    .await;
    assert!(error.is_none());
    unasked
}

/// What is told within a second, if anything.
async fn told_now(unasked: &mut Unasked) -> Option<Telling> {
    tokio::time::timeout(Duration::from_secs(1), unasked.next())
        .await
        .ok()
}

#[tokio::test(start_paused = true)]
async fn a_thing_is_told_once_its_time_comes_and_not_again() {
    let (sayings, published) = channel();
    let mut unasked = open(published, None).await;
    let warning = saying("a", NOON + 60_000);
    sayings.publish(Topic::Events, vec![warning.clone()]);

    let began = Instant::now();
    let telling = unasked.next().await;
    assert_eq!(telling, Telling::Say(warning));
    let waited = began.elapsed();
    assert!(waited >= Duration::from_secs(60) && waited <= Duration::from_secs(60) + RECHECK);

    // Not noted yet, so it is chosen again: a dropped wait loses nothing.
    assert_eq!(told_now(&mut unasked).await, Some(telling.clone()));
    unasked.record(&telling).await.expect("nothing to store");
    assert_eq!(told_now(&mut unasked).await, None);
}

#[tokio::test(start_paused = true)]
async fn a_new_list_wakes_him_and_takes_back_what_it_no_longer_holds() {
    let (sayings, published) = channel();
    let mut unasked = open(published, None).await;
    sayings.publish(Topic::Events, vec![saying("two", NOON)]);
    sayings.publish(Topic::Events, vec![]);
    assert_eq!(told_now(&mut unasked).await, None);

    let waiting = async { told_now(&mut unasked).await };
    let publishing = async { sayings.publish(Topic::Events, vec![saying("three", NOON)]) };
    let (telling, ()) = tokio::join!(waiting, publishing);
    assert_eq!(telling, Some(Telling::Say(saying("three", NOON))));
}

#[tokio::test(start_paused = true)]
async fn without_producers_the_clock_still_runs() {
    let (sayings, published) = channel();
    sayings.publish(Topic::Events, vec![saying("a", NOON + 60_000)]);
    drop(sayings);
    let mut unasked = open(published, None).await;
    assert_eq!(
        unasked.next().await,
        Telling::Say(saying("a", NOON + 60_000))
    );
}

#[tokio::test]
async fn a_said_thing_stays_said_after_a_restart() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("jarvis.sqlite3");
    let list = vec![saying("a", NOON)];

    let (sayings, published) = channel();
    sayings.publish(Topic::Events, list.clone());
    let mut unasked = open(published, Some(&path)).await;
    let telling = unasked.next().await;
    unasked.record(&telling).await.expect("stored");
    drop(unasked);

    let (sayings, published) = channel();
    sayings.publish(Topic::Events, list);
    let mut unasked = open(published, Some(&path)).await;
    let told = tokio::time::timeout(Duration::from_millis(200), unasked.next()).await;
    assert!(told.is_err(), "told again: {told:?}");
}
