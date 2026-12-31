use std::{path::PathBuf, time::Duration};

use rusqlite::params;
use tempfile::TempDir;

use super::{MAX_TITLE_FAILURES, MAX_TITLED_BYTES, MAX_TITLED_TURNS, UntitledConversation};
use crate::storage::{
    ArchiveOutcome, CodeRunReport, ConversationArchive, MemoryEligibility, SessionId,
    TitlesRepository, TurnKind, TurnReport,
};

/// An archive on a file of its own. `archive` is the conversation going on.
struct Fixture {
    _directory: TempDir,
    path: PathBuf,
    archive: ConversationArchive,
    titles: TitlesRepository,
}

fn report(kind: TurnKind) -> TurnReport {
    TurnReport {
        kind,
        total: Duration::from_secs(1),
        searched_memory: false,
        tool: None,
        stages: Vec::new(),
    }
}

impl Fixture {
    async fn open() -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let path = directory.path().join("jarvis.sqlite3");
        let archive = ConversationArchive::open(&path)
            .await
            .expect("archive opens");
        let titles = archive.titles_repository();
        Self {
            _directory: directory,
            path,
            archive,
            titles,
        }
    }

    /// Ends the conversation going on and returns its id.
    async fn end(&mut self) -> SessionId {
        let ended = self.archive.session_id();
        self.archive = self.archive.next_session().await.expect("a new session");
        ended
    }

    /// A turn as a conversation archives it today.
    async fn turn(&self, said: &str, kind: TurnKind, eligibility: MemoryEligibility) {
        self.archive
            .append_turn(
                said,
                ArchiveOutcome::Completed("ANSWER-JARVIS-GAVE".to_owned()),
                eligibility,
                &[],
                Some(report(kind)),
            )
            .await
            .expect("turn is archived");
    }

    async fn said(&self, said: &str) {
        self.turn(said, TurnKind::Prompt, MemoryEligibility::Eligible)
            .await;
    }

    /// A turn from before there were reports.
    async fn old_turn(&self, said: &str, eligibility: MemoryEligibility) {
        self.archive
            .append_turn(
                said,
                ArchiveOutcome::Completed("ANSWER-JARVIS-GAVE".to_owned()),
                eligibility,
                &[],
                None,
            )
            .await
            .expect("turn is archived");
    }

    async fn ended_conversation(&mut self, said: &str) -> SessionId {
        self.said(said).await;
        self.end().await
    }

    async fn next(&self) -> Option<UntitledConversation> {
        self.titles
            .next_untitled(self.archive.session_id())
            .await
            .expect("the next conversation is read")
    }

    async fn next_id(&self) -> Option<SessionId> {
        self.next().await.map(|conversation| conversation.id)
    }

    fn sql(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(&self.path).expect("a second connection")
    }

    fn title_and_failures(&self, id: SessionId) -> (Option<String>, i64) {
        self.sql()
            .query_row(
                "SELECT title, title_failures FROM sessions WHERE id = ?1",
                [id.0],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("the session is there")
    }

    fn delete(&self, id: SessionId) {
        self.sql()
            .execute(
                "UPDATE sessions SET deleted_at_unix_ms = 1 WHERE id = ?1",
                [id.0],
            )
            .expect("marked deleted");
    }
}

#[tokio::test]
async fn the_newest_ended_conversation_comes_first_and_the_one_going_on_never() {
    let mut fixture = Fixture::open().await;
    assert_eq!(fixture.next().await, None);
    let older = fixture.ended_conversation("about the older thing").await;
    let newer = fixture.ended_conversation("about the newer thing").await;
    // Every start and reset makes a session: an empty one hides nothing.
    fixture.end().await;
    fixture.said("this one is still going on").await;

    assert_eq!(fixture.next_id().await, Some(newer));
    fixture
        .titles
        .save_title(newer, "Newer thing".to_owned())
        .await
        .expect("saved");
    assert_eq!(fixture.next_id().await, Some(older));
}

#[tokio::test]
async fn an_older_session_that_is_going_on_again_is_left_out() {
    let mut fixture = Fixture::open().await;
    let older = fixture.ended_conversation("about the older thing").await;
    let newer = fixture.ended_conversation("about the newer thing").await;

    let next = fixture.titles.next_untitled(newer).await.expect("read");
    assert_eq!(next.map(|conversation| conversation.id), Some(older));
}

#[tokio::test]
async fn only_his_words_are_read_one_turn_to_a_line() {
    let mut fixture = Fixture::open().await;
    fixture.said("plan a trip\n to  Korea").await;
    fixture.said("in April").await;
    fixture.end().await;

    let conversation = fixture.next().await.expect("one is waiting");
    assert_eq!(conversation.said, "plan a trip to Korea\nin April");
}

#[tokio::test]
async fn only_the_first_turns_are_read() {
    let mut fixture = Fixture::open().await;
    for turn in 1..=MAX_TITLED_TURNS + 1 {
        fixture.said(&format!("turn {turn}")).await;
    }
    fixture.end().await;

    let said = fixture.next().await.expect("one is waiting").said;
    assert_eq!(said, "turn 1\nturn 2\nturn 3\nturn 4\nturn 5");
}

#[tokio::test]
async fn what_he_said_is_cut_at_the_byte_limit_and_at_a_character() {
    let limit = MAX_TITLED_BYTES;
    assert_eq!(limit, 1_500);
    for (said, expected) in [
        ("a".repeat(limit), "a".repeat(limit)),
        ("a".repeat(limit + 1), "a".repeat(limit)),
        // "é" is two bytes: the second of them would be the 1,501st.
        (format!("{}é", "a".repeat(limit - 1)), "a".repeat(limit - 1)),
        (
            format!("{}é", "a".repeat(limit - 2)),
            format!("{}é", "a".repeat(limit - 2)),
        ),
    ] {
        let mut fixture = Fixture::open().await;
        fixture.ended_conversation(&said).await;
        assert_eq!(fixture.next().await.expect("one is waiting").said, expected);
    }
}

#[tokio::test]
async fn a_calendar_question_a_code_question_and_an_old_turn_are_his_words() {
    let mut fixture = Fixture::open().await;
    // An answer from the calendar is no memory.
    fixture
        .turn(
            "what is on today",
            TurnKind::Prompt,
            MemoryEligibility::ArchiveOnly,
        )
        .await;
    let calendar = fixture.end().await;
    fixture
        .archive
        .append_code_turn(
            "how does your code keep timers",
            ArchiveOutcome::Completed("In a table.".to_owned()),
            CodeRunReport {
                model: "a-model".to_owned(),
                requests: 1,
                tokens: None,
                files: Vec::new(),
                elapsed: Duration::from_secs(1),
            },
        )
        .await
        .expect("turn is archived");
    let code = fixture.end().await;
    fixture
        .old_turn("my cat is Miso", MemoryEligibility::Eligible)
        .await;
    let old = fixture.end().await;

    for (id, said) in [
        (old, "my cat is Miso"),
        (code, "how does your code keep timers"),
        (calendar, "what is on today"),
    ] {
        let conversation = fixture.next().await.expect("one is waiting");
        assert_eq!((conversation.id, conversation.said.as_str()), (id, said));
        fixture
            .titles
            .save_title(id, "A title".to_owned())
            .await
            .expect("saved");
    }
    assert_eq!(fixture.next().await, None);
}

const REMINDER: &str = "My timer has just ended. Tell me now that it is up, in a sentence or two.";

#[tokio::test]
async fn a_conversation_without_a_word_of_his_is_never_offered() {
    let mut fixture = Fixture::open().await;
    // A reminder of today: its report says so.
    fixture
        .turn(REMINDER, TurnKind::Reminder, MemoryEligibility::ArchiveOnly)
        .await;
    fixture.end().await;
    // One from before there were reports: no memory.
    fixture
        .old_turn(REMINDER, MemoryEligibility::ArchiveOnly)
        .await;
    fixture.end().await;
    // One from before v8: a source whose memories the v8 migration deleted.
    fixture
        .old_turn(REMINDER, MemoryEligibility::Eligible)
        .await;
    fixture
        .sql()
        .execute(
            "DELETE FROM memories WHERE source_id =
                 (SELECT id FROM sources WHERE turn_id = (SELECT MAX(id) FROM turns))",
            params![],
        )
        .expect("as v8 left it");
    fixture.end().await;
    // A turn that failed.
    fixture
        .archive
        .append_turn(
            "never answered",
            ArchiveOutcome::PromptFailed,
            MemoryEligibility::ArchiveOnly,
            &[],
            Some(report(TurnKind::Prompt)),
        )
        .await
        .expect("turn is archived");
    fixture.end().await;
    // A turn he made Jarvis forget.
    fixture.said("the secret thing").await;
    fixture
        .sql()
        .execute(
            "UPDATE sources SET state = 'forgotten'
             WHERE turn_id = (SELECT MAX(id) FROM turns)",
            params![],
        )
        .expect("as forgetting leaves it");
    fixture.end().await;

    assert_eq!(fixture.next().await, None);
}

#[tokio::test]
async fn a_reminder_and_a_forgotten_turn_are_left_out_of_what_is_read() {
    let mut fixture = Fixture::open().await;
    fixture.said("the secret thing").await;
    fixture
        .sql()
        .execute("UPDATE sources SET state = 'forgotten'", params![])
        .expect("as forgetting leaves it");
    fixture
        .turn(REMINDER, TurnKind::Reminder, MemoryEligibility::ArchiveOnly)
        .await;
    fixture.said("what goes in a carbonara").await;
    fixture.end().await;

    let said = fixture.next().await.expect("one is waiting").said;
    assert_eq!(said, "what goes in a carbonara");
}

#[tokio::test]
async fn a_conversation_is_offered_until_its_third_failure() {
    let mut fixture = Fixture::open().await;
    let id = fixture.ended_conversation("about the thing").await;
    assert_eq!(MAX_TITLE_FAILURES, 3);
    for failures in 1..=2 {
        fixture
            .titles
            .count_title_failure(id)
            .await
            .expect("counted");
        assert_eq!(fixture.title_and_failures(id), (None, failures));
        assert_eq!(fixture.next_id().await, Some(id));
    }
    fixture
        .titles
        .count_title_failure(id)
        .await
        .expect("counted");
    assert_eq!(fixture.title_and_failures(id), (None, 3));
    assert_eq!(fixture.next_id().await, None);
}

#[tokio::test]
async fn a_stored_title_is_announced_and_is_never_replaced() {
    let mut fixture = Fixture::open().await;
    let id = fixture.ended_conversation("about the thing").await;
    // A repository of a later session: the page asks one and the noter another.
    let mut changes = fixture.archive.titles_repository().changes();

    fixture
        .titles
        .save_title(id, "The thing".to_owned())
        .await
        .expect("saved");
    assert!(changes.has_changed().expect("the sender lives"));
    changes.mark_unchanged();
    fixture
        .titles
        .save_title(id, "Another".to_owned())
        .await
        .expect("not an error");

    assert!(!changes.has_changed().expect("the sender lives"));
    assert_eq!(
        fixture.title_and_failures(id),
        (Some("The thing".to_owned()), 0)
    );
    assert_eq!(fixture.next_id().await, None);
}

#[tokio::test]
async fn a_deleted_conversation_is_never_offered_or_titled() {
    let mut fixture = Fixture::open().await;
    let id = fixture.ended_conversation("about the thing").await;
    let changes = fixture.titles.changes();
    // Deleted on the page while the model was running.
    fixture.delete(id);

    assert_eq!(fixture.next().await, None);
    fixture
        .titles
        .save_title(id, "The thing".to_owned())
        .await
        .expect("not an error");
    assert_eq!(fixture.title_and_failures(id), (None, 0));
    assert!(!changes.has_changed().expect("the sender lives"));
}
