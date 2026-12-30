use super::*;
use crate::storage::ConversationArchive;

#[tokio::test]
async fn without_a_row_it_is_on_and_the_last_choice_is_read_back_after_reopening() {
    let dir = tempfile::tempdir().expect("temporary directory should open");
    let path = dir.path().join("jarvis.sqlite3");
    let open = async || {
        ConversationArchive::open(path.clone())
            .await
            .expect("the archive opens")
            .wake_word_repository()
    };

    let repository = open().await;
    assert_eq!(repository.stored().await.unwrap(), WakeWordSwitch::On);

    for switch in [WakeWordSwitch::Off, WakeWordSwitch::Off] {
        repository.store(switch).await.expect("it is stored");
    }
    assert_eq!(open().await.stored().await.unwrap(), WakeWordSwitch::Off);

    repository
        .store(WakeWordSwitch::On)
        .await
        .expect("it is stored");
    assert_eq!(open().await.stored().await.unwrap(), WakeWordSwitch::On);
}
