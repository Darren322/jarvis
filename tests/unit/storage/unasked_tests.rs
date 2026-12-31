use std::path::Path;

use super::*;
use crate::storage::ConversationArchive;

async fn open(path: &Path) -> UnaskedRepository {
    ConversationArchive::open(path)
        .await
        .expect("archive opens")
        .unasked_repository()
}

#[tokio::test]
async fn what_was_told_is_there_after_a_restart_with_its_first_time() {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let path = directory.path().join("jarvis.sqlite3");
    let unasked = open(&path).await;
    assert_eq!(
        unasked.told().await.expect("read"),
        ToldRows::default(),
        "a new database has told nothing"
    );
    for (key, how, at) in [
        ("event:1", ToldHow::Shown, 10),
        ("event:1", ToldHow::Said, 20),
        ("event:1", ToldHow::Said, 30),
        ("event:2", ToldHow::Shown, 40),
    ] {
        unasked
            .record(key.to_owned(), how, at)
            .await
            .expect("recorded");
    }
    drop(unasked);

    let mut told = open(&path).await.told().await.expect("read");
    told.shown.sort();
    assert_eq!(
        told,
        ToldRows {
            said: vec![("event:1".to_owned(), 20)],
            shown: vec![("event:1".to_owned(), 10), ("event:2".to_owned(), 40)],
        }
    );
}
