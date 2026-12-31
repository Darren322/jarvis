use std::time::Duration;

use tempfile::TempDir;

use crate::storage::{
    ArchiveOutcome, CodeRunReport, ConversationArchive, ConversationsRepository, MemoryEligibility,
    PastConversations, PastExchange, SessionId, TurnId, TurnKind, TurnReport,
};

struct Fixture {
    _directory: TempDir,
    archive: ConversationArchive,
    conversations: ConversationsRepository,
}

impl Fixture {
    /// The repository is taken once, at the start, as the menu's is.
    async fn open() -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
            .await
            .expect("archive opens");
        let conversations = archive.conversations_repository();
        Self {
            _directory: directory,
            archive,
            conversations,
        }
    }

    async fn new_conversation(&mut self) {
        self.archive = self
            .archive
            .next_session()
            .await
            .expect("the next one starts");
    }

    async fn turn(&self, asked: &str, replied: Option<&str>, kind: Option<TurnKind>) -> TurnId {
        let outcome = replied.map_or(ArchiveOutcome::TimedOut, |replied| {
            ArchiveOutcome::Completed(replied.to_owned())
        });
        let report = kind.map(|kind| TurnReport {
            kind,
            total: Duration::from_secs(1),
            searched_memory: false,
            tool: None,
            stages: Vec::new(),
        });
        self.archive
            .append_turn(asked, outcome, MemoryEligibility::Eligible, &[], report)
            .await
            .expect("turn is archived")
            .turn_id
    }

    async fn said(&self, asked: &str) -> TurnId {
        self.turn(asked, Some("Yes, sir."), Some(TurnKind::Prompt))
            .await
    }

    async fn reminder(&self, replied: Option<&str>) -> TurnId {
        self.turn(
            "My timer has just ended.",
            replied,
            Some(TurnKind::Reminder),
        )
        .await
    }

    async fn sql(&self, sql: String) {
        self.conversations
            .connection
            .call(move |connection| connection.execute_batch(&sql))
            .await
            .expect("the rows change");
    }

    async fn forget(&self, turn: TurnId) {
        self.sql(format!(
            "UPDATE sources SET state = 'forgotten' WHERE turn_id = {}",
            turn.0
        ))
        .await;
    }

    async fn newest(&self, limit: usize) -> PastConversations {
        self.conversations
            .newest(limit)
            .await
            .expect("the list is read")
    }

    /// His first words in each conversation, and whether it is the present one.
    async fn listed(&self) -> Vec<(String, bool)> {
        self.newest(50)
            .await
            .newest
            .into_iter()
            .map(|one| (one.title, one.is_present))
            .collect()
    }

    async fn exchanges(&self, id: SessionId, limit: usize) -> Vec<PastExchange> {
        self.conversations
            .exchanges(id, limit)
            .await
            .expect("the conversation is read")
    }

    async fn first_listed(&self) -> SessionId {
        self.newest(1).await.newest[0].id
    }
}

fn row(title: &str, is_present: bool) -> (String, bool) {
    (title.to_owned(), is_present)
}

fn exchange(asked: Option<&str>, replied: Option<&str>) -> PastExchange {
    PastExchange {
        asked: asked.map(str::to_owned),
        replied: replied.map(str::to_owned),
    }
}

#[tokio::test]
async fn conversations_are_listed_newest_first_and_the_present_one_is_marked() {
    let mut fixture = Fixture::open().await;
    fixture.said("what should i pack").await;
    fixture.said("and shoes").await;
    fixture.new_conversation().await;
    fixture.said("tell me a joke").await;

    assert_eq!(
        fixture.listed().await,
        [
            row("tell me a joke", true),
            row("what should i pack", false)
        ]
    );
    // A reset leaves the old one unmarked before anything is said in the next.
    fixture.new_conversation().await;
    assert_eq!(
        fixture.listed().await,
        [
            row("tell me a joke", false),
            row("what should i pack", false)
        ]
    );
}

#[tokio::test]
async fn a_conversation_has_the_time_something_was_last_said_in_it() {
    let fixture = Fixture::open().await;
    let first = fixture.said("one").await;
    let last = fixture.said("two").await;
    fixture
        .sql(format!(
            "UPDATE turns SET created_at_unix_ms = 1000 WHERE id = {};
             UPDATE turns SET created_at_unix_ms = 2000 WHERE id = {};",
            first.0, last.0
        ))
        .await;

    assert_eq!(fixture.newest(1).await.newest[0].at_unix_ms, 2_000);
}

#[tokio::test]
async fn a_conversation_without_a_word_of_his_is_left_out() {
    let mut fixture = Fixture::open().await;
    fixture.new_conversation().await;
    fixture.reminder(Some("Your timer is up, sir.")).await;
    fixture.new_conversation().await;
    let forgotten = fixture.said("my secret").await;
    fixture.forget(forgotten).await;

    let read = fixture.newest(50).await;
    assert_eq!((read.total, read.newest.len()), (0, 0));
}

#[tokio::test]
async fn a_reminder_is_never_his_first_sentence_and_the_rest_are_his() {
    let mut fixture = Fixture::open().await;
    fixture.reminder(Some("Your timer is up, sir.")).await;
    fixture.said("thanks").await;
    fixture.new_conversation().await;
    fixture
        .archive
        .append_code_turn(
            "how do your timers work",
            ArchiveOutcome::Completed("They wait.".to_owned()),
            CodeRunReport {
                model: "deepseek".to_owned(),
                requests: 1,
                tokens: None,
                files: Vec::new(),
                elapsed: Duration::from_secs(1),
            },
        )
        .await
        .expect("turn is archived");
    fixture.new_conversation().await;
    fixture
        .turn("are you there", None, Some(TurnKind::Prompt))
        .await;

    assert_eq!(
        fixture.listed().await,
        [
            row("are you there", true),
            row("how do your timers work", false),
            row("thanks", false),
        ]
    );
}

#[tokio::test]
async fn a_forgotten_exchange_is_neither_a_title_nor_read_back() {
    let fixture = Fixture::open().await;
    let forgotten = fixture.said("my secret").await;
    fixture.said("what is for dinner").await;
    fixture.forget(forgotten).await;

    assert_eq!(fixture.listed().await, [row("what is for dinner", true)]);
    let id = fixture.first_listed().await;
    assert_eq!(
        fixture.exchanges(id, 30).await,
        [exchange(Some("what is for dinner"), Some("Yes, sir."))]
    );
}

#[tokio::test]
async fn the_newest_are_listed_up_to_the_limit_and_all_are_counted() {
    let mut fixture = Fixture::open().await;
    for words in ["one", "two", "three"] {
        fixture.said(words).await;
        fixture.new_conversation().await;
    }

    for (limit, listed) in [(2, 2), (3, 3), (4, 3)] {
        let read = fixture.newest(limit).await;
        assert_eq!((read.total, read.newest.len()), (3, listed), "{limit}");
        assert_eq!(read.newest[0].title, "three");
    }
}

#[tokio::test]
async fn a_conversation_is_read_in_the_order_it_was_said() {
    let mut fixture = Fixture::open().await;
    fixture.said("from another conversation").await;
    fixture.new_conversation().await;
    fixture.said("one").await;
    fixture.reminder(Some("Your timer is up, sir.")).await;
    fixture.reminder(None).await;
    fixture.turn("two", None, None).await;
    let id = fixture.first_listed().await;

    let all = [
        exchange(Some("one"), Some("Yes, sir.")),
        exchange(None, Some("Your timer is up, sir.")),
        exchange(Some("two"), None),
    ];
    assert_eq!(fixture.exchanges(id, 4).await, all);
    assert_eq!(fixture.exchanges(id, 3).await, all);
    assert_eq!(fixture.exchanges(id, 2).await, all[1..]);
}

#[tokio::test]
async fn a_conversation_that_is_not_there_has_no_exchanges() {
    let fixture = Fixture::open().await;
    fixture.said("one").await;

    for id in [SessionId(i64::MAX), SessionId(0)] {
        assert_eq!(fixture.exchanges(id, 30).await, []);
    }
}

#[tokio::test]
async fn a_next_conversation_that_fails_leaves_the_one_there_is_present_until_it_is_abandoned() {
    let fixture = Fixture::open().await;
    fixture.said("one").await;
    fixture
        .sql(
            "CREATE TRIGGER full BEFORE INSERT ON sessions
             BEGIN SELECT RAISE(ABORT, 'full'); END;"
                .to_owned(),
        )
        .await;

    assert!(fixture.archive.next_session().await.is_err());
    assert_eq!(fixture.listed().await, [row("one", true)]);

    fixture.archive.clone().abandon();
    assert_eq!(fixture.listed().await, [row("one", false)]);
}

#[tokio::test]
async fn a_conversation_shows_its_title_and_a_deleted_one_is_not_there() {
    let mut fixture = Fixture::open().await;
    fixture.said("what should i pack for korea").await;
    let titled = fixture.first_listed().await;
    fixture.new_conversation().await;
    fixture.said("set a timer").await;
    let deleted = fixture.first_listed().await;
    fixture.new_conversation().await;
    fixture.said("tell me a joke").await;
    fixture
        .sql(format!(
            "UPDATE sessions SET title = 'Packing for Korea' WHERE id = {};
             UPDATE sessions SET deleted_at_unix_ms = 1 WHERE id = {};",
            titled.0, deleted.0
        ))
        .await;

    assert_eq!(
        fixture.listed().await,
        [row("tell me a joke", true), row("Packing for Korea", false)]
    );
    assert_eq!(fixture.newest(50).await.total, 2);
    assert!(fixture.exchanges(deleted, 30).await.is_empty());
}

#[tokio::test]
async fn an_old_reminder_without_a_report_is_not_his_sentence() {
    let fixture = Fixture::open().await;
    let reminder = fixture
        .turn("My timer has just ended.", Some("The tea, sir."), None)
        .await;
    // As v8 left the reminders from before there were reports: without a memory.
    fixture
        .sql(format!(
            "DELETE FROM memories WHERE source_id IN
             (SELECT id FROM sources WHERE turn_id = {})",
            reminder.0
        ))
        .await;
    fixture
        .turn("what is for tea", Some("Rice, sir."), None)
        .await;

    assert_eq!(fixture.listed().await, [row("what is for tea", true)]);
    assert_eq!(
        fixture.exchanges(fixture.first_listed().await, 30).await,
        [
            exchange(None, Some("The tea, sir.")),
            exchange(Some("what is for tea"), Some("Rice, sir."))
        ]
    );
}

#[tokio::test]
async fn one_gone_back_to_is_marked_and_comes_first_once_something_is_said_in_it() {
    let mut fixture = Fixture::open().await;
    fixture.said("what should i pack").await;
    let packing = fixture.first_listed().await;
    fixture.new_conversation().await;
    fixture.said("set a timer").await;

    let found = fixture.archive.reopen(packing).await.expect("readable");
    assert!(found.is_some());
    fixture.archive = fixture.archive.in_session(packing);
    assert_eq!(
        fixture.listed().await,
        [row("set a timer", false), row("what should i pack", true)]
    );
    fixture.said("and an umbrella").await;
    assert_eq!(
        fixture.listed().await,
        [row("what should i pack", true), row("set a timer", false)]
    );
}
