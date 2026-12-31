use rig_core::{
    completion::Usage,
    test_utils::{MockCompletionModel, MockStreamEvent},
};
use tempfile::TempDir;

use super::{ConversationTitler, MAX_TITLE_CHARS, TitlingError, title_from};
use crate::features::assistant::TitleWriter;
use crate::storage::{ArchiveOutcome, ConversationArchive, MemoryEligibility, SessionId};

fn answer(text: &str) -> Vec<MockStreamEvent> {
    vec![
        MockStreamEvent::text(text),
        MockStreamEvent::final_response(Usage::new()),
    ]
}

#[test]
fn quotes_and_a_last_full_stop_are_trimmed() {
    for (answered, title) in [
        ("Trip to Korea", "Trip to Korea"),
        ("  Trip to Korea \n", "Trip to Korea"),
        ("\"Trip to Korea.\"", "Trip to Korea"),
        ("\"Trip to Korea\".", "Trip to Korea"),
        ("\u{201c}Trip to Korea\u{201d}", "Trip to Korea"),
        ("'Trip to Korea'", "Trip to Korea"),
        ("Version 2.5 of the plan", "Version 2.5 of the plan"),
        // An apostrophe at one end is no quote.
        ("The kids'", "The kids'"),
        // Only the last full stop goes.
        ("Wait..", "Wait."),
        ("Nonexistent files", "Nonexistent files"),
    ] {
        assert_eq!(title_from(answered).as_deref(), Some(title), "{answered:?}");
    }
}

#[test]
fn an_answer_that_is_no_title_is_refused() {
    for answered in [
        "",
        "   ",
        "\"\"",
        ".",
        "NONE",
        "None.",
        "\"none\"",
        "Trip to Korea\nIt is about flights",
        "Trip\u{2028}to Korea",
        "Trip\tto Korea",
        "Trip\u{7} to Korea",
    ] {
        assert_eq!(title_from(answered), None, "{answered:?}");
    }
}

#[test]
fn a_title_is_at_most_60_characters_not_bytes() {
    assert_eq!(MAX_TITLE_CHARS, 60);
    for letter in ["a", "é"] {
        let longest = letter.repeat(MAX_TITLE_CHARS);
        assert_eq!(title_from(&longest), Some(longest.clone()));
        // What is trimmed does not count.
        assert_eq!(
            title_from(&format!("\"{longest}.\"")),
            Some(longest.clone())
        );
        assert_eq!(title_from(&letter.repeat(MAX_TITLE_CHARS + 1)), None);
    }
}

#[test]
fn the_label_the_prompt_ends_with_is_no_part_of_the_title() {
    for answered in [
        "Title: Trip to Korea",
        "title: \"Trip to Korea.\"",
        "\"TITLE: Trip to Korea\"",
        "Title:\nTrip to Korea",
    ] {
        assert_eq!(
            title_from(answered).as_deref(),
            Some("Trip to Korea"),
            "{answered:?}"
        );
    }
    for answered in ["Title: NONE", "Title:", "Title: \"\"."] {
        assert_eq!(title_from(answered), None, "{answered:?}");
    }
    let longest = "a".repeat(MAX_TITLE_CHARS);
    assert_eq!(title_from(&format!("Title: {longest}")), Some(longest));
    // Shorter than the label, and cut where a character is: nothing to strip.
    assert_eq!(title_from("Titlé: x").as_deref(), Some("Titlé: x"));
}

/// An archive with one ended conversation.
struct Fixture {
    _directory: TempDir,
    archive: ConversationArchive,
    ended: SessionId,
}

impl Fixture {
    async fn open() -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
            .await
            .expect("archive opens");
        archive
            .append_turn(
                "plan a trip to Korea",
                ArchiveOutcome::Completed("ANSWER-JARVIS-GAVE".to_owned()),
                MemoryEligibility::Eligible,
                &[],
                None,
            )
            .await
            .expect("turn is archived");
        let ended = archive.session_id();
        let archive = archive.next_session().await.expect("a new session");
        Self {
            _directory: directory,
            archive,
            ended,
        }
    }

    fn titler(&self, model: &MockCompletionModel) -> ConversationTitler {
        ConversationTitler::new(
            TitleWriter::new(model.clone()),
            self.archive.titles_repository(),
        )
    }

    /// Writes and commits titles until none is waiting or a run fails.
    async fn title_all(&self, titler: &ConversationTitler) -> Result<(), TitlingError> {
        while let Some(written) = titler.write_next_title(self.archive.session_id()).await? {
            titler.commit(written).await?;
        }
        Ok(())
    }

    async fn waiting(&self) -> Option<SessionId> {
        self.archive
            .titles_repository()
            .next_untitled(self.archive.session_id())
            .await
            .expect("read")
            .map(|conversation| conversation.id)
    }
}

#[tokio::test]
async fn a_title_is_stored_and_the_model_reads_his_words_only() {
    let fixture = Fixture::open().await;
    let model = MockCompletionModel::from_stream_turns([answer("Trip to Korea.")]);

    fixture
        .title_all(&fixture.titler(&model))
        .await
        .expect("titled");

    assert_eq!(fixture.waiting().await, None);
    assert_eq!(model.request_count(), 1);
    let request = format!("{:?}", model.requests()[0].chat_history);
    assert!(request.contains("plan a trip to Korea"));
    assert!(!request.contains("ANSWER-JARVIS-GAVE"));
}

#[tokio::test]
async fn three_answers_with_no_title_are_the_last() {
    let fixture = Fixture::open().await;
    let model = MockCompletionModel::from_stream_turns([
        answer("NONE"),
        answer(""),
        answer("A title\nand a second line"),
        answer("Never asked for"),
    ]);

    fixture
        .title_all(&fixture.titler(&model))
        .await
        .expect("no error");

    assert_eq!(model.request_count(), 3);
    assert_eq!(fixture.waiting().await, None);
    // Kept in the database, so a restart does not ask again.
    fixture
        .title_all(&fixture.titler(&model))
        .await
        .expect("no error");
    assert_eq!(model.request_count(), 3);
}

#[tokio::test]
async fn a_run_that_ends_in_an_error_is_not_held_against_the_conversation() {
    let fixture = Fixture::open().await;
    // More errors than the three runs a conversation has.
    let failure = || vec![MockStreamEvent::error("unreachable SECRET-MODEL-TEXT")];
    let model = MockCompletionModel::from_stream_turns([
        failure(),
        failure(),
        failure(),
        failure(),
        answer("Trip to Korea"),
    ]);
    let titler = fixture.titler(&model);

    for _ in 0..4 {
        let error = fixture.title_all(&titler).await.expect_err("the run fails");
        assert_eq!(error.to_string(), "the model run failed");
        assert_eq!(fixture.waiting().await, Some(fixture.ended));
    }
    fixture.title_all(&titler).await.expect("titled");

    assert_eq!(fixture.waiting().await, None);
    assert_eq!(model.request_count(), 5);
}
