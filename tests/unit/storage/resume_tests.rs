use std::time::Duration;

use tempfile::TempDir;

use super::SessionId;
use crate::storage::{
    ArchiveOutcome, ConversationArchive, MemoryEligibility, SourceId, ToolOutcome, ToolReport,
    TurnKind, TurnReport,
};

async fn archive() -> (ConversationArchive, TempDir) {
    let directory = tempfile::tempdir().expect("a temporary directory");
    let archive = ConversationArchive::open(directory.path().join("resume.sqlite3"))
        .await
        .expect("the archive opens");
    (archive, directory)
}

fn report(kind: TurnKind, tool: Option<&str>) -> TurnReport {
    TurnReport {
        kind,
        total: Duration::from_secs(1),
        searched_memory: false,
        tool: tool.map(|name| ToolReport {
            name: name.to_owned(),
            outcome: ToolOutcome::Success,
            elapsed: None,
        }),
        stages: Vec::new(),
    }
}

/// One answered turn; `None` back when it is no memory.
async fn say(
    archive: &ConversationArchive,
    words: &str,
    eligibility: MemoryEligibility,
    built_on: &[SourceId],
) -> Option<SourceId> {
    let answer = ArchiveOutcome::Completed(format!("Answer to {words}."));
    let report = report(TurnKind::Prompt, None);
    archive
        .append_turn(words, answer, eligibility, built_on, Some(report))
        .await
        .expect("the turn is archived")
        .source_id
}

async fn remember(archive: &ConversationArchive, words: &str, built_on: &[SourceId]) -> SourceId {
    say(archive, words, MemoryEligibility::Eligible, built_on)
        .await
        .expect("an eligible turn has a source")
}

async fn words_of(archive: &ConversationArchive, session: SessionId) -> Vec<String> {
    archive
        .reopen(session)
        .await
        .expect("readable")
        .expect("the conversation is there")
        .exchanges
        .into_iter()
        .map(|exchange| exchange.words)
        .collect()
}

async fn last(archive: &ConversationArchive) -> Option<SessionId> {
    archive
        .reopen_last(Some(archive.session_id()))
        .await
        .expect("readable")
        .map(|conversation| conversation.id)
}

async fn execute(archive: &ConversationArchive, sql: &'static str, session: SessionId) {
    archive
        .connection
        .call(move |connection| connection.execute(sql, [session.0]))
        .await
        .expect("the row can be changed");
}

#[tokio::test]
async fn the_last_conversation_is_the_one_talked_in_most_recently() {
    let (first, _directory) = archive().await;
    remember(&first, "one", &[]).await;
    let second = first.next_session().await.expect("a session");
    remember(&second, "two", &[]).await;
    let present = second.next_session().await.expect("a session");

    assert_eq!(last(&present).await, Some(second.session_id()));
    // Gone back to the first one and said something there: it is now the latest.
    remember(&first, "three", &[]).await;
    assert_eq!(last(&present).await, Some(first.session_id()));
    assert_eq!(last(&first).await, Some(second.session_id()));
    let anything = present.reopen_last(None).await.expect("readable");
    assert_eq!(anything.map(|found| found.id), Some(first.session_id()));
}

#[tokio::test]
async fn a_conversation_without_an_answered_turn_of_his_is_passed_over() {
    let (first, _directory) = archive().await;
    remember(&first, "one", &[]).await;

    let reminded = first.next_session().await.expect("a session");
    reminded
        .append_turn(
            "My timer has just ended.",
            ArchiveOutcome::Completed("Time, sir.".to_owned()),
            MemoryEligibility::ArchiveOnly,
            &[],
            Some(report(TurnKind::Reminder, None)),
        )
        .await
        .expect("archived");
    let failed = reminded.next_session().await.expect("a session");
    for outcome in [
        ArchiveOutcome::PromptFailed,
        ArchiveOutcome::TimedOut,
        ArchiveOutcome::InvalidResponse,
    ] {
        failed
            .append_turn("lost", outcome, MemoryEligibility::ArchiveOnly, &[], None)
            .await
            .expect("archived");
    }
    let empty = failed.next_session().await.expect("a session");
    let present = empty.next_session().await.expect("a session");

    assert_eq!(last(&present).await, Some(first.session_id()));
    assert!(words_of(&present, reminded.session_id()).await.is_empty());
    assert!(words_of(&present, failed.session_id()).await.is_empty());
}

#[tokio::test]
async fn a_reminder_and_a_failed_turn_are_left_out_of_what_comes_back() {
    let (first, _directory) = archive().await;
    remember(&first, "one", &[]).await;
    first
        .append_turn(
            "My timer has just ended.",
            ArchiveOutcome::Completed("Time, sir.".to_owned()),
            MemoryEligibility::ArchiveOnly,
            &[],
            Some(report(TurnKind::Reminder, None)),
        )
        .await
        .expect("archived");
    first
        .append_turn(
            "lost",
            ArchiveOutcome::TimedOut,
            MemoryEligibility::ArchiveOnly,
            &[],
            None,
        )
        .await
        .expect("archived");
    first
        .append_turn(
            "two",
            ArchiveOutcome::Completed("Looked up.".to_owned()),
            MemoryEligibility::WordsOnly,
            &[],
            Some(report(TurnKind::Prompt, Some("web_search"))),
        )
        .await
        .expect("archived");
    say(&first, "three", MemoryEligibility::ArchiveOnly, &[]).await;

    let found = first
        .reopen(first.session_id())
        .await
        .expect("readable")
        .expect("it is there");
    let seen: Vec<_> = found
        .exchanges
        .iter()
        .map(|exchange| {
            (
                exchange.words.as_str(),
                exchange.answer_is_a_memory,
                exchange.tool_name.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            ("one", true, None),
            ("two", false, Some("web_search")),
            ("three", false, None),
        ]
    );
}

#[tokio::test]
async fn a_deleted_conversation_is_neither_found_nor_read() {
    let (first, _directory) = archive().await;
    remember(&first, "one", &[]).await;
    let second = first.next_session().await.expect("a session");
    remember(&second, "two", &[]).await;
    let present = second.next_session().await.expect("a session");

    execute(
        &present,
        "UPDATE sessions SET deleted_at_unix_ms = 1 WHERE id = ?1",
        second.session_id(),
    )
    .await;

    assert_eq!(last(&present).await, Some(first.session_id()));
    let by_id = present.reopen(second.session_id()).await;
    assert_eq!(by_id.expect("readable"), None);
    let unknown = present.reopen(SessionId(9_999)).await;
    assert_eq!(unknown.expect("readable"), None);
}

#[tokio::test]
async fn the_title_comes_as_stored() {
    let (first, _directory) = archive().await;
    remember(&first, "one", &[]).await;
    execute(
        &first,
        "UPDATE sessions SET title = 'Korea' WHERE id = ?1",
        first.session_id(),
    )
    .await;

    let found = first.reopen(first.session_id()).await;

    let title = found.expect("readable").and_then(|found| found.title);
    assert_eq!(title.as_deref(), Some("Korea"));
}

#[tokio::test]
async fn what_was_forgotten_and_all_built_on_it_stays_gone() {
    let (first, _directory) = archive().await;
    let repository = first.memory_repository();
    say(&first, "before", MemoryEligibility::ArchiveOnly, &[]).await;
    let kept = remember(&first, "kept", &[]).await;
    let secret = remember(&first, "secret", &[kept]).await;
    let repeats = remember(&first, "repeats", &[kept, secret]).await;
    // Built on the repeating turn alone, two steps from what is forgotten.
    remember(&first, "repeats again", &[repeats]).await;
    say(&first, "after", MemoryEligibility::ArchiveOnly, &[]).await;
    remember(&first, "unrelated", &[kept]).await;

    repository
        .forget_source(secret)
        .await
        .expect("it can be forgotten");

    assert_eq!(
        words_of(&first, first.session_id()).await,
        ["before", "kept", "unrelated"]
    );
}

#[tokio::test]
async fn an_exchange_brings_its_own_source_alone() {
    let (first, _directory) = archive().await;
    let elsewhere = remember(&first, "elsewhere", &[]).await;
    let second = first.next_session().await.expect("a session");
    let one = remember(&second, "one", &[elsewhere]).await;
    let two = remember(&second, "two", &[elsewhere, one]).await;
    say(&second, "three", MemoryEligibility::ArchiveOnly, &[]).await;

    let sources: Vec<_> = second
        .reopen(second.session_id())
        .await
        .expect("readable")
        .expect("it is there")
        .exchanges
        .into_iter()
        .map(|exchange| exchange.source)
        .collect();

    assert_eq!(sources, [Some(one), Some(two), None]);
}

#[tokio::test]
async fn reopening_makes_a_conversation_the_present_one_and_finding_none_does_not() {
    let (first, _directory) = archive().await;
    remember(&first, "one", &[]).await;
    let second = first.next_session().await.expect("a session");
    let present = second.conversations_repository().present();
    let going_on = Some(second.session_id());

    let missing = second.reopen(SessionId(9_999)).await.expect("readable");
    assert!(missing.is_none());
    let none = second.reopen_last(Some(first.session_id())).await;
    assert!(none.expect("readable").is_none());
    assert_eq!(*present.borrow(), going_on);

    let by_id = second.reopen(first.session_id()).await.expect("readable");
    assert!(by_id.is_some());
    assert_eq!(*present.borrow(), Some(first.session_id()));

    let third = second.next_session().await.expect("a session");
    assert_eq!(*present.borrow(), Some(third.session_id()));
    let last = third.reopen_last(None).await.expect("readable");
    assert!(last.is_some());
    assert_eq!(*present.borrow(), Some(first.session_id()));
}

#[tokio::test]
async fn the_archive_in_another_session_appends_there() {
    let (first, _directory) = archive().await;
    remember(&first, "one", &[]).await;
    let present = first.next_session().await.expect("a session");

    let back = present.in_session(first.session_id());
    remember(&back, "two", &[]).await;

    assert_eq!(words_of(&present, first.session_id()).await, ["one", "two"]);
}

#[tokio::test]
async fn the_latest_are_read_newest_first_without_becoming_the_present_one() {
    let (first, _directory) = archive().await;
    remember(&first, "one", &[]).await;
    let second = first.next_session().await.expect("a new session");
    remember(&second, "two", &[]).await;
    let third = second.next_session().await.expect("a new session");
    remember(&third, "three", &[]).await;
    let present = third.next_session().await.expect("a new session");
    let is_present = present.present.borrow().to_owned();

    for (limit, expected) in [
        (2, vec![third.session_id(), second.session_id()]),
        (
            3,
            vec![third.session_id(), second.session_id(), first.session_id()],
        ),
    ] {
        let latest = present
            .latest(Some(present.session_id()), limit)
            .await
            .expect("readable");
        let ids: Vec<SessionId> = latest.iter().map(|found| found.id).collect();
        assert_eq!(ids, expected);
    }
    assert_eq!(present.present.borrow().to_owned(), is_present);
}
