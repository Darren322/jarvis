//! A new conversation, asked for by voice or tapped in the menu (sessions 01), in
//! the loop. Registered by `repl_tests.rs`, whose harness it uses.

use super::*;
use crate::features::control::NewConversation;

const FRESH_START: &str = "A fresh start, sir.";
const FACT: &str = "The user lives in Leeds.";

/// Speech that plays each line at once and stays usable after a cancel, as the real
/// one does.
#[derive(Default)]
pub(super) struct HeardSpeech(pub(super) Vec<String>);

impl SpeechControl for HeardSpeech {
    type Error = std::io::Error;

    fn is_disabled(&self) -> bool {
        false
    }

    async fn speak(
        &mut self,
        mut chunks: mpsc::Receiver<String>,
        _playback_started: oneshot::Sender<()>,
    ) -> Result<(), Self::Error> {
        while let Some(chunk) = chunks.recv().await {
            self.0.push(chunk);
        }
        Ok(())
    }

    async fn cancel(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn shutdown(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// A screen, and the sending ends of its Orb and of the menu's button.
fn screen() -> (mpsc::Sender<Tap>, mpsc::Sender<NewConversation>, ScreenTaps) {
    let (tap, taps) = tap_queue();
    let (button, pressed) = mpsc::channel(1);
    (
        tap,
        button,
        ScreenTaps::new(taps, pressed, mpsc::channel(1).1),
    )
}

/// The conversation the model was sent with its `request`, as text.
fn conversation(harness: &Harness, request: usize) -> String {
    format!("{:?}", harness.model.requests()[request].chat_history)
}

/// Whether the second request knows the fact and nothing of "first question".
fn assert_only_the_facts_are_left(harness: &Harness) {
    assert_eq!(harness.model.requests().len(), 2);
    let second = conversation(harness, 1);
    assert!(second.contains("second question"), "{second}");
    assert!(second.contains(FACT), "{second}");
    assert!(!second.contains("first question"), "{second}");
    assert!(!second.contains(REPLY), "{second}");
}

#[tokio::test]
async fn the_words_end_the_conversation_and_keep_the_facts_and_the_memories() {
    let mut harness = harness_answering(vec![answer(), answer()]).await;
    seed_fact(&harness, FACT).await;
    let mut speech = Some(HeardSpeech::default());

    run_speaking(&mut harness, &mut speech, Taps::none(), async |user| {
        say(user, "first question").await;
        user.type_(b"Hey Jarvis, new conversation.\n").await;
        user.wait_for_notice_containing(FRESH_START).await;
        say(user, "second question").await;
    })
    .await;

    assert_only_the_facts_are_left(&harness);
    let said = speech.expect("speech stays owned by the caller").0;
    assert_eq!(
        said.iter().filter(|line| *line == FRESH_START).count(),
        1,
        "{said:?}"
    );
    assert_eq!(saved_facts(&harness).await, [FACT]);
    assert_eq!(archived_turns(&harness), 2);
    let archive = harness._archive_dir.path().join("conversation.sqlite3");
    let remembered: i64 = rusqlite::Connection::open(archive)
        .expect("the archive opens")
        .query_row(
            "SELECT COUNT(DISTINCT source_id) FROM memories",
            [],
            |row| row.get(0),
        )
        .expect("the memories can be counted");
    assert_eq!(remembered, 2);
}

#[tokio::test]
async fn a_timer_that_waits_for_a_yes_still_waits_after_it() {
    let mut harness = harness().await;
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
            user.type_(b"Let's start over.\n").await;
            user.wait_for_notice_containing(FRESH_START).await;
            user.type_(b"yes\n").await;
            user.wait_for_notice_containing("Set.").await;
        },
    )
    .await;

    // The list on the screen follows the answer a moment later.
    let running = crate::storage::TimerState::Running;
    let mut shown = handle.watch_shown();
    let set = shown.wait_for(|timers| timers.iter().any(|timer| timer.state == running));
    assert!(
        tokio::time::timeout(Duration::from_secs(5), set)
            .await
            .is_ok()
    );
    service.abort();
    assert!(harness.model.requests().is_empty());
}

#[tokio::test]
async fn the_button_ends_the_conversation_while_idle() {
    let mut harness = harness_answering(vec![answer(), answer()]).await;
    seed_fact(&harness, FACT).await;
    let (_tap, button, taps) = screen();

    let shown = run_with_taps(&mut harness, &mut None, taps, async |user| {
        say(user, "first question").await;
        button.send(NewConversation).await.expect("the loop reads");
        user.wait_for_notice_containing(FRESH_START).await;
        say(user, "second question").await;
    })
    .await;

    assert_only_the_facts_are_left(&harness);
    assert_eq!(
        states(&shown),
        [
            AssistantState::Thinking,
            AssistantState::Idle,
            AssistantState::Thinking,
            AssistantState::Idle
        ]
    );
}

#[tokio::test]
async fn the_button_while_thinking_drops_the_answer_and_does_not_listen() {
    let mut harness = harness()
        .await
        .with_voice(AUDIBLE_UNTIL_STOPPED, transcript_reply("never asked"))
        .await;
    let (_tap, button, taps) = screen();

    let shown = run_with_taps(&mut harness, &mut None, taps, async |user| {
        // The typed line is read first; the button is seen while it is answered.
        button
            .try_send(NewConversation)
            .expect("the queue is empty");
        user.type_(b"tell me a long story\n").await;
        user.wait_for_notice_containing(FRESH_START).await;
        user.wait_for(AssistantState::Idle).await;
    })
    .await;

    assert!(shown.contains(&Shown::Answer("Answer dropped.".to_owned())));
    assert_eq!(
        states(&shown),
        [AssistantState::Thinking, AssistantState::Idle]
    );
    assert_eq!(archived_turns(&harness), 0);
}

#[tokio::test]
async fn the_button_while_speaking_stops_the_voice_and_ends_the_conversation() {
    let mut harness = harness_answering(vec![answer(), answer()])
        .await
        .with_voice(AUDIBLE_UNTIL_STOPPED, transcript_reply("never asked"))
        .await;
    seed_fact(&harness, FACT).await;
    let (_release_sender, release) = oneshot::channel();
    let mut speech = Some(speech_that_plays_until_released(release));
    let (_tap, button, taps) = screen();

    let shown = run_with_taps(&mut harness, &mut speech, taps, async |user| {
        user.type_(b"first question\n").await;
        user.wait_for_answer(REPLY).await;
        button.send(NewConversation).await.expect("the loop reads");
        user.wait_for_notice_containing(FRESH_START).await;
        user.wait_for(AssistantState::Idle).await;
        say(user, "second question").await;
    })
    .await;

    assert!(
        speech
            .expect("speech stays owned by the caller")
            .cancel_calls
            >= 1
    );
    assert!(!states(&shown).contains(&AssistantState::Listening));
    assert_only_the_facts_are_left(&harness);
    assert_eq!(archived_turns(&harness), 2, "the finished answer is kept");
}

#[tokio::test]
async fn the_button_drops_what_is_being_recorded_or_transcribed() {
    let slow = transcript_reply("never asked").set_delay(Duration::from_secs(20));
    let cases = [
        (AUDIBLE_UNTIL_STOPPED.to_owned(), AssistantState::Listening),
        (self_ending_script(20_000), AssistantState::Transcribing),
    ];
    for (recorder, during) in cases {
        let mut harness = harness().await.with_voice(&recorder, slow.clone()).await;
        let (tap, button, taps) = screen();

        run_with_taps(&mut harness, &mut None, taps, async |user| {
            tap.send(Tap).await.expect("the loop reads taps");
            user.wait_for(during).await;
            button.send(NewConversation).await.expect("the loop reads");
            user.wait_for_notice_containing(FRESH_START).await;
        })
        .await;

        assert!(harness.model.requests().is_empty(), "{during:?}");
    }
}
