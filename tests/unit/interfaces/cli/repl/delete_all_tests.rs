//! "Delete all our conversations" (sessions 08), in the loop, with the real page
//! and its service beside it. Registered by `repl_tests.rs`, whose harness it
//! uses.

use super::continue_conversation::{assert_holds, seed_conversation, sessions_of_turns};
use super::conversations_page::Page;
use super::new_conversation::HeardSpeech;
use super::*;
use crate::features::control::{ConversationTouch, delete_all_channel, serve_conversations};

const ASK_TWO: &str = "Delete all 2 conversations, sir? You can undo it while the page is open.";
const ASK_TWO_FOR_GOOD: &str = "Delete all 2 conversations for good, sir?";
const DONE_ON_THE_SCREEN: &str = "Done, sir. You can undo it on the screen.";
const DONE: &str = "Done, sir.";
const KEPT: &str = "Okay, nothing is deleted, sir.";

fn answers(count: usize) -> Vec<Vec<MockStreamEvent>> {
    (0..count).map(|_| answer()).collect()
}

async fn ask(user: &mut Driver, question: &str) {
    user.type_(b"delete all our conversations\n").await;
    user.wait_for_notice_containing(question).await;
}

/// What is archived, oldest first, in every conversation not erased.
fn kept(database: &Path) -> Vec<String> {
    let connection = rusqlite::Connection::open(database).expect("opens");
    let mut statement = connection
        .prepare("SELECT user_text FROM turns ORDER BY id")
        .expect("prepared");
    statement
        .query_map([], |row| row.get(0))
        .and_then(Iterator::collect)
        .expect("read")
}

fn hidden(harness: &Harness) -> i64 {
    rusqlite::Connection::open(archive_file(harness))
        .expect("opens")
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE deleted_at_unix_ms IS NOT NULL",
            [],
            |row| row.get(0),
        )
        .expect("counted")
}

/// The page's service with no screen and no orb at all, as `App` runs it then.
fn served_without_a_screen(harness: &mut Harness) -> ScreenTaps {
    let conversations = harness.session.conversations_repository().expect("open");
    let memories = harness.session.memory_repository().expect("open");
    let panels = harness.panels.clone();
    let (delete_all, spoken) = delete_all_channel();
    tokio::spawn(async move {
        let touches = mpsc::channel(1).1;
        let presses = mpsc::channel(1).0;
        let (conversations, memories) = (Some(&conversations), Some(&memories));
        serve_conversations(touches, spoken, &panels, conversations, memories, presses).await;
    });
    ScreenTaps::from(Taps::none()).with_delete_all(delete_all)
}

/// The panel state with no screen on it.
fn panels_without_a_screen() -> crate::features::panel::PanelHandle {
    let (panels, inbox) = crate::features::panel::channel();
    tokio::spawn(async move {
        let timeout = crate::features::panel::PANEL_TIMEOUT;
        match inbox.run(None, timeout).await {}
    });
    panels
}

#[tokio::test]
async fn a_yes_deletes_every_one_and_what_is_said_next_is_in_a_new_conversation() {
    let mut harness = harness_answering(answers(4)).await;
    seed_conversation(&harness, "old question").await;
    let (mut page, taps) = Page::of(&mut harness);
    let mut speech = Some(HeardSpeech::default());

    run_speaking(&mut harness, &mut speech, taps, async |user| {
        say(user, "first question").await;
        ask(user, ASK_TWO).await;
        user.type_(b"Yes.\n").await;
        user.wait_for_notice_containing(DONE_ON_THE_SCREEN).await;
        // The page opened with the list, and then without what was deleted.
        assert_eq!(page.list().await.0, ["first question", "old question"]);
        assert_eq!(page.list().await, (Vec::new(), Some("all 2".to_owned())));
        say(user, "second question").await;
    })
    .await;

    assert_holds(&harness, "second question", &[], &["first question"]);
    // Neither the request, the question, the yes nor the lines are archived.
    let turns = ["old question", "first question", "second question"];
    assert_eq!(kept(&archive_file(&harness)), turns);
    assert_eq!(hidden(&harness), 2);
    let sessions = sessions_of_turns(&harness);
    assert_ne!(sessions[1], sessions[2]);
    let said = speech.expect("speech stays owned by the caller").0;
    for line in [ASK_TWO, DONE_ON_THE_SCREEN] {
        assert!(said.iter().any(|said| said == line), "{said:?}");
    }
}

#[tokio::test]
async fn a_no_or_anything_else_deletes_nothing() {
    let mut harness = harness_answering(answers(5)).await;
    seed_conversation(&harness, "old question").await;
    let (page, taps) = Page::of(&mut harness);

    run_with_taps(&mut harness, &mut None, taps, async |user| {
        say(user, "first question").await;
        ask(user, ASK_TWO).await;
        user.type_(b"no\n").await;
        user.wait_for_notice_containing(KEPT).await;
        // Nothing waits for this one any more.
        say(user, "yes").await;
        ask(user, ASK_TWO).await;
        say(user, "what was that").await;
        say(user, "yeah").await;
    })
    .await;

    assert_eq!(
        kept(&archive_file(&harness)),
        [
            "old question",
            "first question",
            "yes",
            "what was that",
            "yeah"
        ]
    );
    assert_eq!(hidden(&harness), 0);
    assert!(page.asked.is_empty());
}

#[tokio::test]
async fn a_yes_after_the_window_is_an_ordinary_prompt() {
    let mut harness = harness_answering(answers(3)).await;
    seed_conversation(&harness, "old question").await;
    let (_page, taps) = Page::of(&mut harness);

    run_with_taps(&mut harness, &mut None, taps, async |user| {
        say(user, "first question").await;
        ask(user, ASK_TWO).await;
        tokio::time::pause();
        tokio::time::advance(Duration::from_secs(2 * 60)).await;
        tokio::time::resume();
        say(user, "yes").await;
    })
    .await;

    assert_eq!(hidden(&harness), 0);
    assert_eq!(
        kept(&archive_file(&harness)),
        ["old question", "first question", "yes"]
    );
}

#[tokio::test]
async fn without_a_screen_he_asks_for_good_and_the_words_are_gone_after_the_yes() {
    let mut harness = harness_answering(answers(3)).await;
    harness.panels = panels_without_a_screen();
    seed_conversation(&harness, "old question").await;
    let taps = served_without_a_screen(&mut harness);
    let database = archive_file(&harness);

    let shown = run_with_taps(&mut harness, &mut None, taps, async |user| {
        say(user, "first question").await;
        ask(user, ASK_TWO_FOR_GOOD).await;
        user.type_(b"yes please\n").await;
        user.wait_for_notice_containing(DONE).await;
        assert_eq!(kept(&database), Vec::<String>::new());
    })
    .await;

    assert!(!notices(&shown).contains(&DONE_ON_THE_SCREEN));
}

#[tokio::test]
async fn with_one_it_names_the_one_and_with_none_there_is_no_question() {
    let mut harness = harness_answering(answers(3)).await;
    harness.panels = panels_without_a_screen();
    let taps = served_without_a_screen(&mut harness);

    let shown = run_with_taps(&mut harness, &mut None, taps, async |user| {
        ask(user, "There are no conversations to delete, sir.").await;
        say(user, "yes").await;
        ask(user, "Delete the one conversation for good, sir?").await;
        user.type_(b"nope\n").await;
        user.wait_for_notice_containing(KEPT).await;
    })
    .await;

    assert_eq!(kept(&archive_file(&harness)), ["yes"]);
    assert!(!notices(&shown).contains(&DONE));
}

#[tokio::test]
async fn an_archive_that_cannot_be_read_is_said_and_nothing_is_deleted() {
    let mut harness = harness_answering(answers(1)).await;
    let (_page, taps) = Page::of(&mut harness);
    let database = archive_file(&harness);

    run_with_taps(&mut harness, &mut None, taps, async |user| {
        rusqlite::Connection::open(&database)
            .and_then(|file| file.execute_batch("ALTER TABLE turns RENAME TO broken"))
            .expect("the table goes");
        ask(
            user,
            "I cannot read our conversations, sir, so nothing is deleted.",
        )
        .await;
    })
    .await;

    assert!(harness.panels.shown().is_none());
}

#[tokio::test]
async fn with_the_screen_gone_since_the_question_he_asks_again_for_good() {
    let mut harness = harness_answering(answers(3)).await;
    seed_conversation(&harness, "old question").await;
    let (page, taps) = Page::of(&mut harness);
    let database = archive_file(&harness);

    let mut speech = None;
    let run = run_with_taps(&mut harness, &mut speech, taps, async |user| {
        say(user, "first question").await;
        ask(user, ASK_TWO).await;
        page.connected.send_replace(0);
        user.type_(b"yes\n").await;
        user.wait_for_notice_containing(ASK_TWO_FOR_GOOD).await;
        assert_eq!(kept(&database).len(), 2, "nothing yet");
        user.type_(b"yes\n").await;
        user.wait_for_notice_containing(DONE).await;
    });
    tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .expect("he asks again");

    assert_eq!(kept(&archive_file(&harness)), Vec::<String>::new());
}

#[tokio::test]
async fn the_yes_is_the_deletes_and_a_pending_timer_stays_pending() {
    let mut harness = harness_answering(answers(1)).await;
    seed_conversation(&harness, "old question").await;
    let (_page, taps) = Page::of(&mut harness);
    let (link, service, _timers_directory) = timer_link().await;
    let handle = link.handle.clone();
    let ends_at = jiff::Timestamp::now().as_millisecond() + 10 * 60_000;
    let proposed = handle.propose(None, ends_at).await.expect("proposed");
    handle
        .watch_shown()
        .wait_for(|timers| timers.iter().any(|timer| timer.id == proposed.id))
        .await
        .expect("the service is running");

    run_with_timers(
        &mut harness,
        &mut None::<FailingSpeech>,
        taps,
        no_announcements(),
        None,
        Some(link),
        async |user| {
            ask(user, "Delete the one conversation, sir?").await;
            user.type_(b"yes\n").await;
            user.wait_for_notice_containing(DONE_ON_THE_SCREEN).await;
        },
    )
    .await;
    service.abort();

    assert_eq!(hidden(&harness), 1);
    let timers = handle.shown();
    assert_eq!(timers[0].state, crate::storage::TimerState::Pending);
}

/// The bin's delete of the present conversation waits for the loop to end it, and
/// the loop, after the yes, waits for the same task. Neither may wait for ever.
#[tokio::test]
async fn a_yes_while_the_bin_waits_for_the_present_one_does_not_hang() {
    let mut harness = harness_answering(answers(3)).await;
    seed_conversation(&harness, "old question").await;
    let (mut page, taps) = Page::of(&mut harness);

    let mut speech = None;
    let run = run_with_taps(&mut harness, &mut speech, taps, async |user| {
        say(user, "first question").await;
        ask(user, ASK_TWO).await;
        let press = page.tap_bin_of_the_present().await;
        user.type_(b"yes\n").await;
        user.wait_for_notice_containing(DONE_ON_THE_SCREEN).await;
        // Only now does the loop come to the bin's press: it is stale.
        page.ask_the_loop(press);
        say(user, "second question").await;
    });
    tokio::time::timeout(Duration::from_secs(5), run)
        .await
        .expect("neither waits for the other");

    // The bin's one was deleted singly, so it is erased before the rest are marked.
    assert_eq!(
        kept(&archive_file(&harness)),
        ["old question", "second question"]
    );
}

#[tokio::test]
async fn delete_all_on_the_page_ends_the_present_one_through_the_loop() {
    let mut harness = harness_answering(answers(3)).await;
    seed_conversation(&harness, "old question").await;
    let (mut page, taps) = Page::of(&mut harness);

    run_with_taps(&mut harness, &mut None, taps, async |user| {
        say(user, "first question").await;
        page.open().await;
        page.touches
            .send(ConversationTouch::DeleteAll)
            .await
            .expect("the page is served");
        let press = page.asked.recv().await.expect("the loop is asked");
        page.ask_the_loop(press);
        user.wait_for_notice_containing("A fresh start, sir.").await;
        assert_eq!(page.list().await, (Vec::new(), Some("all 2".to_owned())));
        page.touches
            .send(ConversationTouch::RestoreAll)
            .await
            .expect("the page is served");
        let back = vec!["first question".to_owned(), "old question".to_owned()];
        assert_eq!(page.list().await, (back, None));
        assert!(page.asked.try_recv().is_err());
        say(user, "second question").await;
    })
    .await;

    assert_holds(&harness, "second question", &[], &["first question"]);
    assert_eq!(hidden(&harness), 0);
}
