use std::time::Duration;

use crate::storage::{ConversationArchive, FactOrigin, LimitNote};

fn note(avoid: &[&str], remind: &[&str]) -> LimitNote {
    let list = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    LimitNote {
        avoid: list(avoid),
        remind: list(remind),
    }
}

#[tokio::test]
async fn a_note_is_kept_with_its_fact_and_goes_with_it() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let facts = archive.facts_repository();
    let eggs = facts
        .insert("I'm allergic to eggs", FactOrigin::Stated)
        .await
        .expect("added")
        .id;
    let bike = facts
        .insert("my bike is green", FactOrigin::Stated)
        .await
        .expect("added")
        .id;
    assert_eq!(facts.without_limit_note().await.expect("read").len(), 2);

    let kept = note(&["mayonnaise", "kaya"], &["eat"]);
    facts.save_limit_note(eggs, &kept).await.expect("saved");
    facts
        .save_limit_note(bike, &LimitNote::default())
        .await
        .expect("saved");
    assert!(facts.without_limit_note().await.expect("read").is_empty());
    assert_eq!(
        facts.limits().await.expect("read"),
        [("I'm allergic to eggs".to_owned(), kept.clone())],
        "a fact that limits nothing has none"
    );

    facts.remove(eggs).await.expect("removed");
    assert!(facts.limits().await.expect("read").is_empty());
    // One that was deleted while the models were asked.
    facts.save_limit_note(eggs, &kept).await.expect("no error");
    assert!(facts.limits().await.expect("read").is_empty());
}

#[tokio::test]
async fn only_a_new_fact_without_a_note_counts_as_waiting() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let facts = archive.facts_repository();
    let waits = async |age| facts.has_new_without_limit_note(age).await.expect("read");
    const LONG: Duration = Duration::from_secs(60);
    assert!(!waits(LONG).await, "no fact");
    let eggs = facts
        .insert("I'm allergic to eggs", FactOrigin::Stated)
        .await
        .expect("added")
        .id;
    assert!(waits(LONG).await);
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert!(!waits(Duration::from_millis(5)).await, "too old");
    facts
        .save_limit_note(eggs, &LimitNote::default())
        .await
        .expect("saved");
    assert!(!waits(LONG).await, "looked at");
}
