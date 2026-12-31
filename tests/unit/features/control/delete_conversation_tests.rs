use std::{future::Future, pin::pin, time::Duration};

use futures_util::FutureExt;
use orb_protocol::{FromOrb, RemovedConversations, ToOrb};
use rusqlite::Connection;
use tempfile::TempDir;
use tokio::time::{sleep, timeout};

use super::*;
use crate::features::control::show_conversations;
use crate::features::panel::{PANEL_TIMEOUT, channel};
use crate::interfaces::orb::OrbHandle;
use crate::storage::{ArchiveOutcome, ConversationArchive, MemoryEligibility};

const WAIT: Duration = Duration::from_secs(5);
/// Long enough for a message that was going to be sent. The storage runs on a
/// thread of its own, so this is real time.
const QUIET: Duration = Duration::from_millis(100);

const NO_MARK: &str = "CREATE TRIGGER no_mark BEFORE UPDATE OF deleted_at_unix_ms ON sessions
     BEGIN SELECT RAISE(ABORT, 'full'); END;";
const NO_ERASE: &str = "CREATE TRIGGER no_erase BEFORE DELETE ON turns
     BEGIN SELECT RAISE(ABORT, 'full'); END;";

/// The page, open on one screen, over a real archive with a conversation for each
/// of `said`. The last one is going on.
struct Page {
    panels: PanelHandle,
    touches: mpsc::Sender<ConversationTouch>,
    queue: Option<mpsc::Receiver<ConversationTouch>>,
    press: mpsc::Sender<ConversationPress>,
    presses: mpsc::Receiver<ConversationPress>,
    delete_all: DeleteAllHandle,
    spoken: Option<mpsc::Receiver<DeleteAll>>,
    sent: mpsc::Receiver<ToOrb>,
    archive: ConversationArchive,
    ids: Vec<SessionId>,
    _events: mpsc::Sender<FromOrb>,
    directory: TempDir,
}

/// The titles listed, and what can be put back: a title, or "all" and how many.
type Listed = (Vec<String>, Option<String>);

fn listed(titles: &[&str], removed: Option<&str>) -> Listed {
    (
        titles.iter().map(|title| (*title).to_owned()).collect(),
        removed.map(str::to_owned),
    )
}

impl Page {
    /// Opened, with nothing serving its taps yet.
    async fn unserved(said: &[&str]) -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let mut archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
            .await
            .expect("the archive opens");
        let mut ids = Vec::new();
        for words in said {
            archive = archive.next_session().await.expect("the next starts");
            let outcome = ArchiveOutcome::Completed("Yes, sir.".to_owned());
            archive
                .append_turn(words, outcome, MemoryEligibility::Eligible, &[], None)
                .await
                .expect("the turn is archived");
            ids.push(archive.session_id());
        }
        let (panels, inbox) = channel();
        let (to_orb, sent) = mpsc::channel(64);
        let (events, from_orb) = mpsc::channel(16);
        let orb = OrbHandle {
            to_orb,
            from_orb,
            screens: watch::channel(1).1,
        };
        tokio::spawn(async move { match inbox.run(Some(orb), PANEL_TIMEOUT).await {} });
        let (touches, queue) = mpsc::channel(8);
        let (press, presses) = mpsc::channel(4);
        let (delete_all, spoken) = delete_all_channel();
        let mut page = Self {
            panels,
            touches,
            queue: Some(queue),
            press,
            presses,
            delete_all,
            spoken: Some(spoken),
            sent,
            archive,
            ids,
            _events: events,
            directory,
        };
        page.open().await;
        page
    }

    async fn with(said: &[&str]) -> Self {
        let mut page = Self::unserved(said).await;
        tokio::spawn(page.service());
        page
    }

    fn service(&mut self) -> impl Future<Output = ()> + Send + use<> {
        let queue = self.queue.take().expect("served once");
        let spoken = self.spoken.take().expect("served once");
        let (panels, press) = (self.panels.clone(), self.press.clone());
        let conversations = self.archive.conversations_repository();
        let memories = self.archive.memory_repository();
        async move {
            let (conversations, memories) = (Some(&conversations), Some(&memories));
            serve_conversations(queue, spoken, &panels, conversations, memories, press).await;
        }
    }

    async fn open(&mut self) -> Listed {
        let conversations = self.archive.conversations_repository();
        assert!(
            show_conversations(&self.panels, Some(&conversations))
                .await
                .is_ok()
        );
        self.next_list().await
    }

    async fn close(&mut self) {
        self.panels.close().await.expect("the panel task runs");
        assert_eq!(self.next().await, ToOrb::HidePanel {});
    }

    /// The id of the conversation that began as the `place`th, as the screen has it.
    fn id(&self, place: usize) -> u64 {
        u64::try_from(self.ids[place].0).expect("ids are positive")
    }

    async fn next(&mut self) -> ToOrb {
        timeout(WAIT, self.sent.recv())
            .await
            .expect("a message in time")
            .expect("the panel task runs")
    }

    async fn next_list(&mut self) -> Listed {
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

    async fn nothing_sent(&mut self) {
        sleep(QUIET).await;
        assert!(self.sent.try_recv().is_err(), "something was sent");
    }

    async fn touch(&self, touch: ConversationTouch) {
        self.touches.send(touch).await.expect("the page is served");
    }

    async fn delete(&mut self, place: usize) -> Listed {
        self.touch(ConversationTouch::Delete(self.id(place))).await;
        self.next_list().await
    }

    async fn restore(&mut self, place: usize) -> Listed {
        self.touch(ConversationTouch::Restore(self.id(place))).await;
        self.next_list().await
    }

    /// The list as it is after the refused tap, and why it was refused.
    async fn refused(&mut self, touch: ConversationTouch) -> (Listed, String) {
        self.touch(touch).await;
        let list = self.next_list().await;
        let tapped = match touch {
            ConversationTouch::Delete(id) | ConversationTouch::Restore(id) => Some(id),
            ConversationTouch::DeleteAll | ConversationTouch::RestoreAll => None,
        };
        match self.next().await {
            ToOrb::ConversationRefused { id, reason } => {
                assert_eq!(id, tapped);
                (list, reason)
            }
            other => panic!("not a refusal: {other:?}"),
        }
    }

    async fn asked_to_end(&mut self) -> EndConversation {
        match timeout(WAIT, self.presses.recv()).await {
            Ok(Some(ConversationPress::End(end))) => end,
            other => panic!("the loop is not asked to end it: {other:?}"),
        }
    }

    fn sql(&self, sql: &str) {
        Connection::open(self.directory.path().join("jarvis.sqlite3"))
            .and_then(|file| file.execute_batch(sql))
            .expect("the archive can be changed");
    }

    /// What was said in the conversations not erased.
    fn kept(&self) -> Vec<String> {
        let file = Connection::open(self.directory.path().join("jarvis.sqlite3"))
            .expect("the archive opens");
        let mut turns = file
            .prepare("SELECT user_text FROM turns ORDER BY id")
            .expect("prepared");
        turns
            .query_map([], |row| row.get(0))
            .and_then(Iterator::collect)
            .expect("read")
    }

    async fn wait_until_kept(&self, said: &[&str]) {
        timeout(WAIT, async {
            while self.kept() != said {
                sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("kept {:?}, not {said:?}", self.kept()));
    }
}

#[tokio::test]
async fn the_bin_takes_a_conversation_off_the_list_and_undo_puts_it_back_once() {
    let mut page = Page::with(&["one", "two", "now"]).await;

    assert_eq!(page.delete(0).await, listed(&["now", "two"], Some("one")));
    page.nothing_sent().await;
    assert_eq!(page.kept(), ["one", "two", "now"], "not erased yet");

    assert_eq!(page.restore(0).await, listed(&["now", "two", "one"], None));
    assert_eq!(page.restore(0).await, listed(&["now", "two", "one"], None));
    page.close().await;
    page.nothing_sent().await;
    assert_eq!(page.kept(), ["one", "two", "now"]);
    assert!(page.presses.try_recv().is_err(), "the loop is left alone");
}

#[tokio::test]
async fn an_id_that_names_nothing_is_refused_and_costs_no_undo() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    let one = page.id(0);
    page.delete(0).await;
    let left = listed(&["now", "two"], Some("one"));

    for id in [one, 0, 9_999, u64::MAX] {
        let (list, reason) = page.refused(ConversationTouch::Delete(id)).await;
        assert_eq!((list, reason.as_str()), (left.clone(), GONE), "{id}");
    }
    page.touch(ConversationTouch::Restore(u64::MAX)).await;
    assert_eq!(page.next_list().await, left);
    page.nothing_sent().await;

    assert_eq!(page.restore(0).await, listed(&["now", "two", "one"], None));
}

#[tokio::test]
async fn closing_the_page_erases_what_was_deleted() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    page.delete(0).await;

    page.close().await;

    page.wait_until_kept(&["two", "now"]).await;
    assert_eq!(page.open().await, listed(&["now", "two"], None));
    page.touch(ConversationTouch::Restore(page.id(0))).await;
    assert_eq!(page.next_list().await, listed(&["now", "two"], None));
}

#[tokio::test]
async fn an_undo_tapped_just_before_the_page_closed_still_puts_it_back() {
    let mut page = Page::unserved(&["one", "now"]).await;
    let mut service = pin!(page.service());
    tokio::select! {
        () = &mut service => panic!("it serves until the screen is gone"),
        list = page.delete(0) => assert_eq!(list, listed(&["now"], Some("one"))),
    }

    // Another tap, whose storage call it waits for while both come: it looks at the
    // page next, and not at the taps.
    page.touch(ConversationTouch::Delete(9_999)).await;
    assert!(service.as_mut().now_or_never().is_none());
    page.touch(ConversationTouch::Restore(page.id(0))).await;
    page.close().await;
    tokio::select! {
        () = &mut service => panic!("it serves until the screen is gone"),
        () = page.nothing_sent() => {}
    }

    assert_eq!(page.kept(), ["one", "now"]);
    assert_eq!(page.open().await, listed(&["now", "one"], None));
}

#[tokio::test]
async fn a_conversation_deleted_as_the_page_closed_is_erased_without_an_undo() {
    let mut page = Page::unserved(&["one", "now"]).await;
    page.touch(ConversationTouch::Delete(page.id(0))).await;
    page.close().await;

    tokio::spawn(page.service());

    page.wait_until_kept(&["now"]).await;
    page.nothing_sent().await;
}

#[tokio::test]
async fn a_second_delete_erases_the_first_and_only_the_second_can_be_put_back() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    page.delete(0).await;

    assert_eq!(page.delete(1).await, listed(&["now"], Some("two")));
    assert_eq!(page.kept(), ["two", "now"]);
    assert_eq!(page.restore(0).await, listed(&["now"], Some("two")));

    assert_eq!(page.restore(1).await, listed(&["now", "two"], None));
    page.close().await;
    page.nothing_sent().await;
    assert_eq!(page.kept(), ["two", "now"]);
}

#[tokio::test]
async fn an_erase_that_failed_costs_nothing_and_is_done_by_the_next_one() {
    let mut page = Page::with(&["one", "two", "three", "now"]).await;
    page.delete(0).await;
    page.sql(NO_ERASE);

    assert_eq!(page.delete(1).await, listed(&["now", "three"], Some("two")));
    assert_eq!(page.kept(), ["one", "two", "three", "now"]);
    let all_but_one = listed(&["now", "three", "two"], None);
    assert_eq!(page.restore(1).await, all_but_one);
    page.delete(1).await;
    page.close().await;
    page.nothing_sent().await;
    assert_eq!(page.open().await, listed(&["now", "three"], None));

    page.sql("DROP TRIGGER no_erase");
    page.delete(2).await;
    page.close().await;
    page.wait_until_kept(&["now"]).await;
}

#[tokio::test]
async fn a_mark_that_fails_leaves_the_conversation_and_says_so() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    page.sql(NO_MARK);
    let whole = listed(&["now", "two", "one"], None);
    let delete = ConversationTouch::Delete(page.id(0));
    let refused = (whole.clone(), NOT_SAVED.to_owned());
    assert_eq!(page.refused(delete).await, refused);

    page.sql("DROP TRIGGER no_mark");
    let left = page.delete(0).await;
    page.sql(NO_MARK);
    // An undo that fails can be tapped again.
    let restore = ConversationTouch::Restore(page.id(0));
    assert_eq!(page.refused(restore).await, (left, NOT_SAVED.to_owned()));
    page.sql("DROP TRIGGER no_mark");
    assert_eq!(page.restore(0).await, whole);
}

#[tokio::test]
async fn the_present_conversation_is_ended_by_the_loop_before_it_is_deleted() {
    let mut page = Page::with(&["one", "now"]).await;
    page.touch(ConversationTouch::Delete(page.id(1))).await;

    let end = page.asked_to_end().await;
    assert!(end.is_wanted());
    page.nothing_sent().await;
    let next = page.archive.next_session().await.expect("the next starts");
    assert!(!end.is_wanted());
    end.answer(true);

    assert_eq!(page.next_list().await, listed(&["one"], Some("now")));
    page.archive = next;
    assert_eq!(page.restore(1).await, listed(&["now", "one"], None));
}

#[tokio::test]
async fn the_present_conversation_stays_when_it_could_not_be_ended() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    page.delete(0).await;
    page.touch(ConversationTouch::Delete(page.id(2))).await;

    page.asked_to_end().await.answer(false);

    // Nor does it cost the undo there was.
    let left = listed(&["now", "two"], Some("one"));
    assert_eq!(page.next_list().await, left);
    let refused = page.next().await;
    assert!(
        matches!(&refused, ToOrb::ConversationRefused { reason, .. } if reason == NOT_SAVED),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_conversation_gone_back_to_meanwhile_is_ended_again() {
    let mut page = Page::with(&["one", "now"]).await;
    page.touch(ConversationTouch::Delete(page.id(1))).await;

    // It has ended, and is the present one again before it could be marked.
    page.asked_to_end().await.answer(true);
    let end = page.asked_to_end().await;
    page.archive.next_session().await.expect("the next starts");
    end.answer(true);

    assert_eq!(page.next_list().await, listed(&["one"], Some("now")));
}

#[tokio::test]
async fn the_page_asked_for_again_while_it_shows_still_offers_the_undo() {
    let mut page = Page::with(&["one", "now"]).await;
    page.delete(0).await;

    assert_eq!(page.open().await, listed(&["now"], None));
    assert_eq!(page.next_list().await, listed(&["now"], Some("one")));

    page.nothing_sent().await;
    assert_eq!(page.kept(), ["one", "now"]);
    assert_eq!(page.restore(0).await, listed(&["now", "one"], None));
}

/// Taps "Delete all" with something to end, and ends it as the loop does.
async fn delete_all(page: &mut Page) -> Listed {
    page.touch(ConversationTouch::DeleteAll).await;
    let end = page.asked_to_end().await;
    page.archive = page.archive.next_session().await.expect("the next starts");
    end.answer(true);
    page.next_list().await
}

async fn restore_all(page: &mut Page) -> Listed {
    page.touch(ConversationTouch::RestoreAll).await;
    page.next_list().await
}

/// Says it, to what is listed, after leaving the present one as the loop does.
async fn say_delete_all(page: &mut Page, keeping: Keeping) -> SpokenDelete {
    let conversations = page.archive.conversations_repository();
    let ids = conversations.listed_ids().await.expect("the list is read");
    page.archive = page.archive.next_session().await.expect("the next starts");
    timeout(WAIT, page.delete_all.delete(ids, keeping))
        .await
        .expect("answered in time")
}

fn on_this_opening(page: &Page) -> Keeping {
    Keeping::Undoable {
        opening: page.panels.conversations_opening(),
    }
}

#[tokio::test]
async fn delete_all_takes_every_conversation_once_the_present_one_has_ended() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    page.touch(ConversationTouch::DeleteAll).await;
    let end = page.asked_to_end().await;
    assert!(end.is_wanted());
    page.nothing_sent().await;
    page.archive = page.archive.next_session().await.expect("the next starts");
    end.answer(true);

    assert_eq!(page.next_list().await, listed(&[], Some("all 3")));
    assert_eq!(page.kept(), ["one", "two", "now"], "not erased yet");

    let back = listed(&["now", "two", "one"], None);
    assert_eq!(restore_all(&mut page).await, back);
    assert_eq!(restore_all(&mut page).await, back);
    page.close().await;
    page.nothing_sent().await;
    assert_eq!(page.kept(), ["one", "two", "now"]);
}

#[tokio::test]
async fn closing_the_page_erases_all_that_were_deleted_together() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    delete_all(&mut page).await;

    page.close().await;

    page.wait_until_kept(&[]).await;
    assert_eq!(page.open().await, listed(&[], None));
}

#[tokio::test]
async fn delete_all_tapped_again_costs_no_undo() {
    let mut page = Page::with(&["one", "now"]).await;
    delete_all(&mut page).await;
    let left = listed(&[], Some("all 2"));

    let refused = page.refused(ConversationTouch::DeleteAll).await;

    assert_eq!(refused, (left, NONE_TO_DELETE.to_owned()));
    assert_eq!(page.kept(), ["one", "now"]);
    assert_eq!(restore_all(&mut page).await, listed(&["now", "one"], None));
}

#[tokio::test]
async fn delete_all_does_nothing_when_the_present_one_could_not_be_ended() {
    let mut page = Page::with(&["one", "now"]).await;
    page.touch(ConversationTouch::DeleteAll).await;

    page.asked_to_end().await.answer(false);

    assert_eq!(page.next_list().await, listed(&["now", "one"], None));
    assert_eq!(
        page.next().await,
        ToOrb::ConversationRefused {
            id: None,
            reason: NOT_SAVED.to_owned()
        }
    );
}

#[tokio::test]
async fn what_is_said_while_delete_all_ends_the_present_one_is_kept() {
    let mut page = Page::with(&["one", "now"]).await;
    page.touch(ConversationTouch::DeleteAll).await;
    let end = page.asked_to_end().await;
    page.archive = page.archive.next_session().await.expect("the next starts");
    let outcome = ArchiveOutcome::Completed("Yes, sir.".to_owned());
    page.archive
        .append_turn(
            "said since",
            outcome,
            MemoryEligibility::Eligible,
            &[],
            None,
        )
        .await
        .expect("the turn is archived");
    end.answer(true);

    assert_eq!(
        page.next_list().await,
        listed(&["said since"], Some("all 2"))
    );
    page.close().await;
    page.wait_until_kept(&["said since"]).await;
}

#[tokio::test]
async fn one_deleted_singly_before_is_erased_before_all_are_marked() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    page.delete(0).await;

    assert_eq!(delete_all(&mut page).await, listed(&[], Some("all 2")));

    assert_eq!(page.kept(), ["two", "now"]);
    assert_eq!(restore_all(&mut page).await, listed(&["now", "two"], None));
}

#[tokio::test]
async fn undo_all_leaves_one_whose_erase_failed_before_it_deleted() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    page.delete(0).await;
    page.sql(NO_ERASE);
    assert_eq!(delete_all(&mut page).await, listed(&[], Some("all 2")));

    assert_eq!(restore_all(&mut page).await, listed(&["now", "two"], None));

    page.sql("DROP TRIGGER no_erase");
    assert_eq!(page.kept(), ["one", "two", "now"], "hidden, not erased");
}

#[tokio::test]
async fn each_undo_puts_back_only_its_own_kind_of_delete() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    let one = page.delete(0).await;
    assert_eq!(restore_all(&mut page).await, one);
    delete_all(&mut page).await;

    let all = listed(&[], Some("all 2"));
    assert_eq!(page.restore(1).await, all);
}

#[tokio::test]
async fn a_delete_of_all_that_fails_leaves_every_one_and_says_so() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    page.sql(NO_MARK);
    page.touch(ConversationTouch::DeleteAll).await;
    let end = page.asked_to_end().await;
    page.archive = page.archive.next_session().await.expect("the next starts");
    end.answer(true);

    let whole = listed(&["now", "two", "one"], None);
    assert_eq!(page.next_list().await, whole);
    assert_eq!(
        page.next().await,
        ToOrb::ConversationRefused {
            id: None,
            reason: NOT_SAVED.to_owned()
        }
    );
}

/// The loop leaves the present one and then only waits: it takes no press.
#[tokio::test]
async fn a_spoken_delete_is_answered_while_the_bin_waits_for_the_present_one_to_end() {
    let mut page = Page::with(&["one", "two", "now"]).await;
    page.touch(ConversationTouch::Delete(page.id(2))).await;
    let end = page.asked_to_end().await;

    let keeping = on_this_opening(&page);
    assert_eq!(say_delete_all(&mut page, keeping).await, SpokenDelete::Done);

    assert!(!end.is_wanted());
    // The bin's delete, which the spoken one then erased, and the spoken one.
    assert_eq!(page.next_list().await, listed(&["two", "one"], Some("now")));
    assert_eq!(page.next_list().await, listed(&[], Some("all 2")));
    assert_eq!(page.kept(), ["one", "two"]);
}

#[tokio::test]
async fn a_spoken_delete_on_the_open_page_can_be_undone_until_it_closes() {
    let mut page = Page::with(&["one", "now"]).await;
    let keeping = on_this_opening(&page);

    assert_eq!(say_delete_all(&mut page, keeping).await, SpokenDelete::Done);

    assert_eq!(page.next_list().await, listed(&[], Some("all 2")));
    assert_eq!(page.kept(), ["one", "now"]);
    page.close().await;
    page.wait_until_kept(&[]).await;
}

#[tokio::test]
async fn a_spoken_delete_for_good_is_erased_by_the_time_it_is_answered() {
    let mut page = Page::with(&["one", "now"]).await;
    page.close().await;

    let done = say_delete_all(&mut page, Keeping::ForGood).await;

    assert_eq!(done, SpokenDelete::Done);
    assert_eq!(page.kept(), Vec::<String>::new());
    page.nothing_sent().await;
}

#[tokio::test]
async fn a_spoken_delete_whose_page_closed_again_is_erased() {
    let mut page = Page::with(&["one", "now"]).await;
    let keeping = on_this_opening(&page);
    page.close().await;

    assert_eq!(say_delete_all(&mut page, keeping).await, SpokenDelete::Done);

    page.wait_until_kept(&[]).await;
}

#[tokio::test]
async fn a_spoken_delete_of_what_is_already_deleted_costs_no_undo() {
    let mut page = Page::with(&["one", "now"]).await;
    let keeping = on_this_opening(&page);
    let conversations = page.archive.conversations_repository();
    let ids = conversations.listed_ids().await.expect("the list is read");
    delete_all(&mut page).await;

    let done = page.delete_all.delete(ids, keeping).await;

    assert_eq!(done, SpokenDelete::Nothing);
    assert_eq!(page.next_list().await, listed(&[], Some("all 2")));
    assert_eq!(page.kept(), ["one", "now"]);
}
