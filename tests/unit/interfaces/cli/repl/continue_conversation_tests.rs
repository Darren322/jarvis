//! Going back to an earlier conversation (sessions 03), in the loop. Registered by
//! `repl_tests.rs`, whose harness it uses.

use super::new_conversation::HeardSpeech;
use super::*;

const BACK: &str = "Back to our last conversation, sir.";
const NONE_EARLIER: &str = "I have no earlier conversation to go back to, sir.";

fn answers(count: usize) -> Vec<Vec<MockStreamEvent>> {
    (0..count).map(|_| answer()).collect()
}

/// How many requests ended in `prompt`. A warm-up ends in the last prompt of the
/// conversation it warms.
fn requests_ending_in(harness: &Harness, prompt: &str) -> usize {
    harness
        .model
        .requests()
        .iter()
        .filter(|request| request.chat_history.last() == Some(&user_message(prompt)))
        .count()
}

/// Whether the request that asked `prompt` holds the prompts of `present` and
/// none of `absent`.
pub(super) fn assert_holds(harness: &Harness, prompt: &str, present: &[&str], absent: &[&str]) {
    let sent = harness
        .model
        .requests()
        .iter()
        .find(|request| request.chat_history.last() == Some(&user_message(prompt)))
        .map(|request| format!("{:?}", request.chat_history))
        .expect("the model was asked");
    for prompt in present {
        assert!(sent.contains(prompt), "{prompt} is in {sent}");
    }
    for prompt in absent {
        assert!(!sent.contains(prompt), "{prompt} is not in {sent}");
    }
}

/// The session each turn was archived in, oldest first.
pub(super) fn sessions_of_turns(harness: &Harness) -> Vec<i64> {
    let database = harness._archive_dir.path().join("conversation.sqlite3");
    let connection = rusqlite::Connection::open(database).expect("the archive opens");
    let mut statement = connection
        .prepare("SELECT session_id FROM turns ORDER BY id")
        .expect("prepared");
    statement
        .query_map([], |row| row.get(0))
        .expect("queried")
        .collect::<rusqlite::Result<_>>()
        .expect("read")
}

/// An answered conversation other than the one going on, with no model request.
pub(super) async fn seed_conversation(harness: &Harness, words: &str) {
    let database = harness._archive_dir.path().join("conversation.sqlite3");
    ConversationArchive::open(database)
        .await
        .expect("the archive opens")
        .append_turn(
            words,
            crate::storage::ArchiveOutcome::Completed(REPLY.to_owned()),
            crate::storage::MemoryEligibility::Eligible,
            &[],
            None,
        )
        .await
        .expect("archived");
}

async fn back(user: &mut Driver, line: &str, notice: &str) {
    user.type_(format!("{line}\n").as_bytes()).await;
    user.wait_for_notice_containing(notice).await;
    // Lets the warm-up it started run.
    tokio::task::yield_now().await;
}

#[tokio::test]
async fn the_words_go_back_and_the_turn_lands_there_and_again_returns() {
    let mut harness = harness_answering(answers(8)).await;
    let mut speech = Some(HeardSpeech::default());

    run_speaking(&mut harness, &mut speech, Taps::none(), async |user| {
        say(user, "first question").await;
        back(user, "new conversation", "A fresh start, sir.").await;
        say(user, "second question").await;
        back(user, "Hey Jarvis, go back to our last conversation.", BACK).await;
        say(user, "third question").await;
        back(user, "continue our last conversation", BACK).await;
        say(user, "fourth question").await;
    })
    .await;

    // The first time it was asked, and the warm-up sent on going back to it.
    assert_eq!(requests_ending_in(&harness, "first question"), 2);
    assert_holds(
        &harness,
        "third question",
        &["first question"],
        &["second question"],
    );
    assert_holds(
        &harness,
        "fourth question",
        &["second question"],
        &["first question", "third question"],
    );
    let sessions = sessions_of_turns(&harness);
    assert_eq!(sessions[2], sessions[0]);
    assert_eq!(sessions[3], sessions[1]);
    assert_ne!(sessions[0], sessions[1]);
    let said = speech.expect("speech stays owned by the caller").0;
    assert_eq!(
        said.iter().filter(|line| *line == BACK).count(),
        2,
        "{said:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn after_thirty_quiet_minutes_the_last_one_is_the_one_just_had() {
    let mut harness = harness_answering(answers(6)).await;

    run_script(&mut harness, async |user| {
        say(user, "old question").await;
        back(user, "/reset", "A fresh start, sir.").await;
        say(user, "recent question").await;
        tokio::time::advance(QUIET_BEFORE_NEW_CONVERSATION).await;
        back(user, "/continue", BACK).await;
        // The quiet count starts again with going back.
        tokio::time::advance(QUIET_BEFORE_NEW_CONVERSATION - ONE_MS).await;
        say(user, "follow-up").await;
    })
    .await;

    assert_holds(
        &harness,
        "follow-up",
        &["recent question"],
        &["old question"],
    );
    let sessions = sessions_of_turns(&harness);
    assert_eq!(sessions[2], sessions[1]);
}

#[tokio::test]
async fn with_none_to_go_back_to_the_conversation_stays() {
    let mut harness = harness_answering(answers(4)).await;

    let shown = run_script(&mut harness, async |user| {
        say(user, "first question").await;
        back(user, "go back to our last conversation", NONE_EARLIER).await;
        back(
            user,
            "/continue 999",
            "I can't find that conversation, sir.",
        )
        .await;
        say(user, "second question").await;
    })
    .await;

    assert!(!notices(&shown).contains(&BACK));
    assert_holds(&harness, "second question", &["first question"], &[]);
}

#[tokio::test]
async fn a_conversation_is_gone_back_to_by_its_number_and_named_by_its_title() {
    let mut harness = harness_answering(answers(6)).await;
    let database = harness._archive_dir.path().join("conversation.sqlite3");
    let title = |sql: &str| {
        rusqlite::Connection::open(&database)
            .expect("the archive opens")
            .execute(sql, [])
            .expect("the session can be changed")
    };

    run_script(&mut harness, async |user| {
        say(user, "first question").await;
        title("UPDATE sessions SET title = 'Korea' WHERE id = 1");
        back(user, "/reset", "A fresh start, sir.").await;
        back(user, "/continue 1", "Back to Korea, sir.").await;
        back(
            user,
            "/continue 1",
            "We are already in that conversation, sir.",
        )
        .await;
        say(user, "second question").await;
    })
    .await;

    assert_holds(&harness, "second question", &["first question"], &[]);
    assert_eq!(sessions_of_turns(&harness), [1, 1]);
}

#[tokio::test]
async fn a_timer_that_waits_for_a_yes_still_waits_after_going_back() {
    let mut harness = harness().await;
    seed_conversation(&harness, "old question").await;
    let (link, service, _timers_directory) = timer_link().await;
    let handle = link.handle.clone();
    let proposed = handle
        .propose(None, jiff::Timestamp::now().as_millisecond() + 10 * 60_000)
        .await
        .expect("proposed");
    handle
        .watch_shown()
        .wait_for(|timers| timers.iter().any(|timer| timer.id == proposed.id))
        .await
        .expect("the service is running");

    run_with_timers(
        &mut harness,
        &mut None::<FailingSpeech>,
        Taps::none(),
        no_announcements(),
        None,
        Some(link),
        async |user| {
            back(user, "go back to our last conversation", BACK).await;
            back(user, "yes", "Set.").await;
        },
    )
    .await;

    service.abort();
    // Only the warm-up: "yes" was the timer's answer.
    assert_eq!(harness.model.requests().len(), 1);
    assert_eq!(requests_ending_in(&harness, "old question"), 1);
}
