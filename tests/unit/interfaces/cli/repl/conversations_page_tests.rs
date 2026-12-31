//! "Continue" and the bin of the conversations page (sessions 05), in the loop, with
//! the real page and its service beside it. Registered by `repl_tests.rs`, whose
//! harness it uses.

use orb_protocol::{FromOrb, RemovedConversations, ToOrb};
use rig_core::message::ToolChoice;
use tokio::sync::watch;

use super::continue_conversation::{assert_holds, seed_conversation, sessions_of_turns};
use super::new_conversation::HeardSpeech;
use super::*;
use crate::features::control::{
    ConversationPress, ConversationTouch, NewConversation, delete_all_channel, serve_conversations,
    show_conversations,
};
use crate::features::panel::{PANEL_TIMEOUT, channel};
use crate::interfaces::orb::OrbHandle;
use crate::storage::{ConversationsRepository, SessionId};

const FRESH_START: &str = "A fresh start, sir.";
const BACK: &str = "Back to that conversation, sir.";
const WAIT: Duration = Duration::from_secs(5);
const NO_NEW_ONE: &str = "CREATE TRIGGER full BEFORE INSERT ON sessions
     BEGIN SELECT RAISE(ABORT, 'full'); END;";

/// The screen with the page on it.
pub(super) struct Page {
    tap: mpsc::Sender<Tap>,
    new: mpsc::Sender<NewConversation>,
    /// What reaches the loop.
    press: mpsc::Sender<ConversationPress>,
    /// What the page's service asks of the loop; [`Page::ask_the_loop`] passes it on.
    pub(super) asked: mpsc::Receiver<ConversationPress>,
    pub(super) touches: mpsc::Sender<ConversationTouch>,
    sent: mpsc::Receiver<ToOrb>,
    panels: crate::features::panel::PanelHandle,
    /// How many screens are connected.
    pub(super) connected: watch::Sender<usize>,
    conversations: ConversationsRepository,
    _events: mpsc::Sender<FromOrb>,
}

impl Page {
    /// Serves the page of the harness's archive. It shows once it is opened.
    pub(super) fn of(harness: &mut Harness) -> (Self, ScreenTaps) {
        let (panels, inbox) = channel();
        let (to_orb, sent) = mpsc::channel(64);
        let (events, from_orb) = mpsc::channel(16);
        let (connected, screens) = watch::channel(1);
        let orb = OrbHandle {
            to_orb,
            from_orb,
            screens,
        };
        tokio::spawn(async move { match inbox.run(Some(orb), PANEL_TIMEOUT).await {} });
        harness.panels = panels.clone();
        let conversations = harness.session.conversations_repository().expect("open");
        let memories = harness.session.memory_repository().expect("open");
        let (touches, queue) = mpsc::channel(8);
        let (ask, asked) = mpsc::channel(4);
        let (served_panels, served) = (panels.clone(), conversations.clone());
        let (delete_all, spoken) = delete_all_channel();
        tokio::spawn(async move {
            let (served, memories) = (Some(&served), Some(&memories));
            serve_conversations(queue, spoken, &served_panels, served, memories, ask).await;
        });
        let (tap, taps) = tap_queue();
        let (new, news) = mpsc::channel(1);
        let (press, presses) = mpsc::channel(4);
        let page = Self {
            tap,
            new,
            press,
            asked,
            touches,
            sent,
            panels,
            connected,
            conversations,
            _events: events,
        };
        let taps = ScreenTaps::new(taps, news, presses).with_delete_all(delete_all);
        (page, taps)
    }

    pub(super) async fn open(&mut self) {
        let shown = show_conversations(&self.panels, Some(&self.conversations)).await;
        assert!(shown.is_ok());
        assert!(matches!(self.next().await, ToOrb::ShowConversations(_)));
    }

    pub(super) async fn next(&mut self) -> ToOrb {
        tokio::time::timeout(WAIT, self.sent.recv())
            .await
            .expect("a message in time")
            .expect("the panel task runs")
    }

    /// The titles listed, and the one that can be put back.
    pub(super) async fn list(&mut self) -> (Vec<String>, Option<String>) {
        match self.next().await {
            ToOrb::ShowConversations(page) => (
                page.conversations()
                    .iter()
                    .map(|row| row.title.clone())
                    .collect(),
                page.removed().map(|removed| match removed {
                    RemovedConversations::One { title, .. } => title.clone(),
                    RemovedConversations::All { count } => format!("all {count}"),
                }),
            ),
            other => panic!("not the list: {other:?}"),
        }
    }

    fn press_continue(&self, id: i64) {
        let press = ConversationPress::Continue(SessionId(id));
        self.press.try_send(press).expect("there is room");
    }

    /// Taps the bin of the present conversation, up to what the loop is asked.
    pub(super) async fn tap_bin_of_the_present(&mut self) -> ConversationPress {
        let present = self.conversations.present().borrow().expect("there is one");
        let id = u64::try_from(present.0).expect("ids are positive");
        self.touches
            .send(ConversationTouch::Delete(id))
            .await
            .expect("the page is served");
        tokio::time::timeout(WAIT, self.asked.recv())
            .await
            .expect("in time")
            .expect("the page is served")
    }

    pub(super) fn ask_the_loop(&self, press: ConversationPress) {
        self.press.try_send(press).expect("there is room");
    }
}

fn answers(count: usize) -> Vec<Vec<MockStreamEvent>> {
    (0..count).map(|_| answer()).collect()
}

fn count(shown: &[Shown], line: &str) -> usize {
    notices(shown)
        .iter()
        .filter(|shown| **shown == line)
        .count()
}

#[tokio::test]
async fn continue_while_idle_closes_the_page_and_the_next_words_land_there() {
    let mut harness = harness_answering(answers(4)).await;
    seed_conversation(&harness, "old question").await;
    let (mut page, taps) = Page::of(&mut harness);
    let mut speech = Some(HeardSpeech::default());

    run_speaking(&mut harness, &mut speech, taps, async |user| {
        say(user, "present question").await;
        page.open().await;
        page.press_continue(2);
        user.wait_for_notice_containing(BACK).await;
        assert_eq!(page.next().await, ToOrb::HidePanel {});
        say(user, "next question").await;
        // Again, with no page: only the line answers.
        page.press_continue(2);
        user.wait_for_notice_containing("We are already in that conversation, sir.")
            .await;
    })
    .await;

    let present = &["present question"];
    assert_holds(&harness, "next question", &["old question"], present);
    assert_eq!(sessions_of_turns(&harness), [2, 1, 2]);
    let said = speech.expect("speech stays owned by the caller").0;
    assert!(said.contains(&BACK.to_owned()), "{said:?}");
}

#[tokio::test]
async fn continue_while_thinking_drops_the_answer() {
    let mut harness = harness_answering(answers(3)).await;
    seed_conversation(&harness, "old question").await;
    let (page, taps) = Page::of(&mut harness);

    let shown = run_with_taps(&mut harness, &mut None, taps, async |user| {
        // The typed line is read first; the press is seen while it is answered.
        page.press_continue(2);
        user.type_(b"tell me a long story\n").await;
        user.wait_for_notice_containing(BACK).await;
        user.wait_for(AssistantState::Idle).await;
    })
    .await;

    assert!(shown.contains(&Shown::Answer("Answer dropped.".to_owned())));
    assert_eq!(sessions_of_turns(&harness), [2], "nothing is added");
}

#[tokio::test]
async fn continue_while_speaking_stops_the_voice() {
    let mut harness = harness_answering(answers(4)).await;
    seed_conversation(&harness, "old question").await;
    let (_release_sender, release) = oneshot::channel();
    let mut speech = Some(speech_that_plays_until_released(release));
    let (page, taps) = Page::of(&mut harness);

    run_with_taps(&mut harness, &mut speech, taps, async |user| {
        user.type_(b"present question\n").await;
        user.wait_for_answer(REPLY).await;
        page.press_continue(2);
        user.wait_for_notice_containing(BACK).await;
        user.wait_for(AssistantState::Idle).await;
        say(user, "next question").await;
    })
    .await;

    assert!(speech.expect("speech stays with the caller").cancel_calls >= 1);
    assert_eq!(sessions_of_turns(&harness), [2, 1, 2]);
}

#[tokio::test]
async fn continue_and_the_bin_drop_what_is_being_recorded() {
    for by_bin in [false, true] {
        let mut harness = harness_answering(answers(3))
            .await
            .with_voice(AUDIBLE_UNTIL_STOPPED, transcript_reply("never asked"))
            .await;
        seed_conversation(&harness, "old question").await;
        let (mut page, taps) = Page::of(&mut harness);

        run_with_taps(&mut harness, &mut None, taps, async |user| {
            // Only then it is listed.
            say(user, "present question").await;
            page.tap.send(Tap).await.expect("the loop reads taps");
            user.wait_for(AssistantState::Listening).await;
            if by_bin {
                let press = page.tap_bin_of_the_present().await;
                page.ask_the_loop(press);
                user.wait_for_notice_containing(FRESH_START).await;
            } else {
                page.press_continue(2);
                user.wait_for_notice_containing(BACK).await;
            }
        })
        .await;

        let requests = format!("{:?}", harness.model.requests());
        assert!(!requests.contains("never asked"), "{requests}");
    }
}

#[tokio::test]
async fn continue_drops_a_search_that_waits_for_a_yes() {
    let (mut harness, server) = search_question::searching(answers(4)).await;
    seed_conversation(&harness, "old question").await;
    let (page, taps) = Page::of(&mut harness);

    run_with_taps(&mut harness, &mut None, taps, async |user| {
        user.type_(format!("{}\n", search_question::FORCED).as_bytes())
            .await;
        user.wait_for_notice_containing(crate::features::control::SEARCH_QUESTION)
            .await;
        page.press_continue(2);
        user.wait_for_notice_containing(BACK).await;
        say(user, "yes").await;
    })
    .await;

    let searches = server.received_requests().await.expect("recorded");
    assert!(searches.is_empty(), "{searches:?}");
    // The "yes" is an ordinary prompt: it forces no search.
    let requests = harness.model.requests();
    let last = requests.last().expect("the yes runs the model");
    assert_eq!(last.chat_history.last(), Some(&user_message("yes")));
    assert_ne!(last.tool_choice, Some(ToolChoice::Required));
}

#[tokio::test]
async fn continuing_one_that_is_gone_is_answered_on_the_page_and_not_said() {
    let mut harness = harness_answering(answers(3)).await;
    let (mut page, taps) = Page::of(&mut harness);
    let mut speech = Some(HeardSpeech::default());

    run_speaking(&mut harness, &mut speech, taps, async |user| {
        say(user, "present question").await;
        page.open().await;
        page.press_continue(999);
        let ToOrb::ConversationRefused { id, reason } = page.next().await else {
            panic!("the page is told");
        };
        assert_eq!(
            (id, reason.as_str()),
            (Some(999), "That conversation is gone.")
        );
        say(user, "next question").await;
    })
    .await;

    assert!(harness.panels.conversations_opening().is_some());
    let present = &["present question"];
    assert_holds(&harness, "next question", present, &[]);
    let said = speech.expect("speech stays owned by the caller").0;
    assert!(!said.iter().any(|line| line.contains("find")), "{said:?}");
}

#[tokio::test]
async fn the_bin_of_the_present_one_starts_afresh_and_the_next_words_are_not_in_it() {
    let mut harness = harness_answering(answers(3)).await;
    let (mut page, taps) = Page::of(&mut harness);

    let shown = run_with_taps(&mut harness, &mut None, taps, async |user| {
        say(user, "first question").await;
        page.open().await;
        let press = page.tap_bin_of_the_present().await;
        page.ask_the_loop(press);
        user.wait_for_notice_containing(FRESH_START).await;
        let removed = Some("first question".to_owned());
        assert_eq!(page.list().await, (Vec::new(), removed));
        say(user, "second question").await;
    })
    .await;

    assert_eq!(count(&shown, FRESH_START), 1);
    assert_holds(&harness, "second question", &[], &["first question"]);
    let sessions = sessions_of_turns(&harness);
    assert_ne!(sessions[0], sessions[1]);
}

#[tokio::test]
async fn the_bin_of_the_present_one_while_thinking_drops_the_answer() {
    let mut harness = harness_answering(answers(3)).await;
    let (mut page, taps) = Page::of(&mut harness);

    let shown = run_with_taps(&mut harness, &mut None, taps, async |user| {
        say(user, "first question").await;
        page.open().await;
        let press = page.tap_bin_of_the_present().await;
        // The typed line is read first; the press is seen while it is answered.
        page.ask_the_loop(press);
        user.type_(b"tell me a long story\n").await;
        user.wait_for_notice_containing(FRESH_START).await;
        assert_eq!(page.list().await.1, Some("first question".to_owned()));
        user.wait_for(AssistantState::Idle).await;
    })
    .await;

    assert!(shown.contains(&Shown::Answer("Answer dropped.".to_owned())));
    assert_eq!(sessions_of_turns(&harness), [1]);
}

#[tokio::test]
async fn the_bin_of_another_one_does_not_interrupt_an_answer() {
    let mut harness = harness_answering(answers(2)).await;
    seed_conversation(&harness, "old question").await;
    let (release_sender, release) = oneshot::channel();
    let mut speech = Some(speech_that_plays_until_released(release));
    let (mut page, taps) = Page::of(&mut harness);

    run_with_taps(&mut harness, &mut speech, taps, async |user| {
        page.open().await;
        user.type_(b"present question\n").await;
        user.wait_for_answer(REPLY).await;
        page.touches
            .send(ConversationTouch::Delete(2))
            .await
            .expect("the page is served");
        assert_eq!(page.list().await.1, Some("old question".to_owned()));
        assert!(page.asked.try_recv().is_err());
        release_sender.send(()).expect("still speaking");
        user.wait_for(AssistantState::Idle).await;
    })
    .await;

    let speech = speech.expect("speech stays owned by the caller");
    assert_eq!(speech.cancel_calls, 0);
}

#[tokio::test]
async fn a_present_one_that_ended_by_itself_is_not_ended_twice() {
    let mut harness = harness_answering(answers(3)).await;
    let (mut page, taps) = Page::of(&mut harness);

    let shown = run_with_taps(&mut harness, &mut None, taps, async |user| {
        say(user, "first question").await;
        page.open().await;
        let press = page.tap_bin_of_the_present().await;
        page.new.try_send(NewConversation).expect("there is room");
        page.ask_the_loop(press);
        assert_eq!(page.list().await.1, Some("first question".to_owned()));
        say(user, "second question").await;
    })
    .await;

    assert_eq!(count(&shown, FRESH_START), 1);
}

#[tokio::test]
async fn when_no_new_one_can_be_started_he_stays_in_the_present_one_and_the_page_says_so() {
    let mut harness = harness_answering(answers(3)).await;
    let (mut page, taps) = Page::of(&mut harness);
    let database = archive_file(&harness);

    let shown = run_with_taps(&mut harness, &mut None, taps, async |user| {
        say(user, "first question").await;
        page.open().await;
        rusqlite::Connection::open(&database)
            .and_then(|file| file.execute_batch(NO_NEW_ONE))
            .expect("the trigger is made");
        let press = page.tap_bin_of_the_present().await;
        page.ask_the_loop(press);
        assert_eq!(page.list().await, (vec!["first question".to_owned()], None));
        let refused = page.next().await;
        assert!(
            matches!(&refused, ToOrb::ConversationRefused { id: Some(1), reason }
                if reason == "I cannot save that right now."),
            "{refused:?}"
        );
        say(user, "second question").await;
    })
    .await;

    assert_eq!(count(&shown, FRESH_START), 0);
    assert_holds(&harness, "second question", &["first question"], &[]);
    assert_eq!(sessions_of_turns(&harness), [1, 1]);
}
