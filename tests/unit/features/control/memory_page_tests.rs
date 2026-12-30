use std::time::Duration;

use orb_protocol::{FromOrb, MemoryOrigin, MemoryPanel, ToOrb};
use tempfile::TempDir;
use tokio::{
    sync::{mpsc, watch},
    time::{sleep, timeout},
};

use super::*;
use crate::features::control::MemoryControl;
use crate::features::conversation::ConversationSession;
use crate::features::panel::{PANEL_TIMEOUT, channel};
use crate::interfaces::orb::OrbHandle;

const WAIT: Duration = Duration::from_secs(5);
/// Long enough for a message that was going to be sent. The storage runs on a
/// thread of its own, so this is real time.
const QUIET: Duration = Duration::from_millis(100);

/// The page with one screen connected, over a real archive.
struct Page {
    panels: PanelHandle,
    touches: mpsc::Sender<MemoryTouch>,
    sent: mpsc::Receiver<ToOrb>,
    session: ConversationSession,
    facts: FactsRepository,
    _events: mpsc::Sender<FromOrb>,
    directory: TempDir,
}

/// What a `show_memory` message lists: the facts' texts, and the removed one.
type Listed = (Vec<String>, Option<String>);

fn listed(page: &MemoryPanel) -> Listed {
    (
        page.facts().iter().map(|fact| fact.text.clone()).collect(),
        page.removed().map(|removed| removed.text.clone()),
    )
}

fn texts(expected: &[&str], removed: Option<&str>) -> Listed {
    (
        expected.iter().map(|text| (*text).to_owned()).collect(),
        removed.map(str::to_owned),
    )
}

impl Page {
    async fn start() -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let mut session = ConversationSession::new(directory.path().join("jarvis.sqlite3"));
        session.reset().await.expect("the archive opens");
        let facts = session.facts_repository().expect("the archive is open");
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
        let (page_panels, page_facts) = (panels.clone(), facts.clone());
        tokio::spawn(async move {
            serve_memory(queue, &page_panels, Some(&page_facts)).await;
        });
        Self {
            panels,
            touches,
            sent,
            session,
            facts,
            _events: events,
            directory,
        }
    }

    /// A page over `facts`, told one after the other, and opened.
    async fn open_with(facts: &[&str]) -> Self {
        let mut page = Self::start().await;
        for text in facts {
            page.add(text).await;
        }
        page.open().await;
        page
    }

    async fn add(&self, text: &str) -> FactId {
        self.facts
            .insert(text, FactOrigin::Stated)
            .await
            .expect("the fact fits")
            .id
    }

    /// Opens the page and takes what that sends.
    async fn open(&mut self) -> Listed {
        show_memory(&self.panels, Some(&self.facts))
            .await
            .expect("it opens");
        self.next_list().await
    }

    async fn next(&mut self) -> ToOrb {
        timeout(WAIT, self.sent.recv())
            .await
            .expect("a message in time")
            .expect("the panel task runs")
    }

    async fn next_list(&mut self) -> Listed {
        match self.next().await {
            ToOrb::ShowMemory(page) => listed(&page),
            other => panic!("not the list: {other:?}"),
        }
    }

    async fn nothing_sent(&mut self) {
        sleep(QUIET).await;
        assert!(self.sent.try_recv().is_err(), "something was sent");
    }

    /// The id of the fact with `text`, as the screen has it.
    async fn id(&self, text: &str) -> u64 {
        let facts = self.facts.list().await.expect("facts list");
        let fact = facts.iter().find(|fact| fact.text == text);
        u64::try_from(fact.expect("the fact is listed").id.0).expect("ids are positive")
    }

    async fn stored(&self) -> Vec<String> {
        let facts = self.facts.list().await.expect("facts list");
        facts.into_iter().map(|fact| fact.text).collect()
    }

    async fn tap(&mut self, touch: MemoryTouch) -> Listed {
        self.touches.send(touch).await.expect("the page is served");
        self.next_list().await
    }

    async fn refused(&mut self, touch: MemoryTouch) -> String {
        self.touches.send(touch).await.expect("the page is served");
        match self.next().await {
            ToOrb::MemoryRefused { reason } => reason,
            other => panic!("not a refusal: {other:?}"),
        }
    }

    async fn close(&mut self) {
        self.panels.close().await.expect("the panel task runs");
        assert_eq!(self.next().await, ToOrb::HidePanel {});
    }
}

/// Noon of a day, in UTC.
fn at(year: i16, month: i8, day: i8) -> i64 {
    jiff::civil::date(year, month, day)
        .at(12, 0, 0, 0)
        .to_zoned(TimeZone::UTC)
        .expect("a date that exists")
        .timestamp()
        .as_millisecond()
}

#[test]
fn the_list_is_newest_first_with_the_origin_and_the_day_in_words() {
    let fact = |id, text: &str, origin, created_at_unix_ms| Fact {
        id: FactId(id),
        text: text.to_owned(),
        origin,
        created_at_unix_ms,
    };
    let listed = [
        fact(3, "I wake at six.", FactOrigin::Stated, at(2027, 1, 5)),
        fact(
            13,
            "The user has a job.",
            FactOrigin::Noted,
            at(2026, 12, 29),
        ),
    ];
    let weak = fact(16, "The user is weak.", FactOrigin::Noted, 0);

    let page = memory_panel(&listed, Some(&weak), &TimeZone::UTC);

    assert_eq!(
        ToOrb::ShowMemory(page).encode().expect("encodes"),
        concat!(
            r#"{"type":"show_memory","facts":["#,
            r#"{"id":13,"text":"The user has a job.","origin":"noted","day":"29 December"},"#,
            r#"{"id":3,"text":"I wake at six.","origin":"told","day":"5 January"}],"#,
            r#""removed":{"id":16,"text":"The user is weak."}}"#,
            "\n"
        )
    );
}

#[test]
fn the_count_is_said_in_words_up_to_twelve() {
    for (facts, said) in [
        (0, "Nothing yet, sir."),
        (1, "One thing, sir. It is on the screen."),
        (2, "Two things, sir. They are on the screen."),
        (8, "Eight things, sir. They are on the screen."),
        (12, "Twelve things, sir. They are on the screen."),
        (13, "13 things, sir. They are on the screen."),
    ] {
        assert_eq!(said_of(facts), said);
    }
}

#[tokio::test]
async fn opening_says_how_many_and_sends_the_list() {
    let mut page = Page::start().await;

    let said = show_memory(&page.panels, Some(&page.facts)).await;
    assert_eq!(said, Ok(Some(Notice::Info("Nothing yet, sir.".to_owned()))));
    assert_eq!(page.next_list().await, texts(&[], None));
    page.close().await;

    page.add("I wake at six.").await;
    page.add("I like oolong tea.").await;
    let said = show_memory(&page.panels, Some(&page.facts)).await;
    let two = "Two things, sir. They are on the screen.";
    assert_eq!(said, Ok(Some(Notice::Info(two.to_owned()))));
    let ToOrb::ShowMemory(sent) = page.next().await else {
        panic!("the list is sent");
    };
    assert_eq!(
        listed(&sent),
        texts(&["I like oolong tea.", "I wake at six."], None)
    );
    assert_eq!(sent.facts()[0].origin, MemoryOrigin::Told);
    page.nothing_sent().await;
}

#[tokio::test]
async fn without_a_screen_or_an_archive_nothing_opens() {
    let page = Page::start().await;
    let (panels, inbox) = channel();
    tokio::spawn(async move { match inbox.run(None, PANEL_TIMEOUT).await {} });

    assert_eq!(show_memory(&panels, Some(&page.facts)).await, Ok(None));
    assert_eq!(panels.memory_opening(), None);
    assert!(show_memory(&page.panels, None).await.is_err());
}

#[tokio::test]
async fn a_tap_deletes_a_fact_and_undo_puts_it_back_once() {
    let mut page = Page::open_with(&["one", "two", "three"]).await;
    let before = page.facts.list().await.expect("facts list");
    let two = page.id("two").await;

    let deleted = page.tap(MemoryTouch::Forget(two)).await;
    assert_eq!(deleted, texts(&["three", "one"], Some("two")));
    assert_eq!(page.stored().await, ["one", "three"]);
    page.nothing_sent().await;

    let restored = page.tap(MemoryTouch::Restore(two)).await;
    assert_eq!(restored, texts(&["three", "two", "one"], None));
    assert_eq!(page.facts.list().await.expect("facts list"), before);

    // A second undo is answered with the list as it is.
    assert_eq!(page.tap(MemoryTouch::Restore(two)).await, restored);
    assert_eq!(page.facts.list().await.expect("facts list"), before);
    page.nothing_sent().await;
}

#[tokio::test]
async fn of_two_quick_deletes_only_the_last_can_be_put_back() {
    let mut page = Page::open_with(&["one", "two", "three"]).await;
    let (one, two) = (page.id("one").await, page.id("two").await);

    // Both are queued before either is answered.
    for touch in [MemoryTouch::Forget(one), MemoryTouch::Forget(two)] {
        page.touches.send(touch).await.expect("served");
    }
    page.next_list().await;
    assert_eq!(page.next_list().await, texts(&["three"], Some("two")));

    let first = page.tap(MemoryTouch::Restore(one)).await;
    assert_eq!(first, texts(&["three"], Some("two")));
    let second = page.tap(MemoryTouch::Restore(two)).await;
    assert_eq!(second, texts(&["three", "two"], None));
}

#[tokio::test]
async fn an_id_that_names_nothing_changes_nothing_and_keeps_the_undo() {
    let mut page = Page::open_with(&["one", "two"]).await;
    let one = page.id("one").await;
    let expected = texts(&["two"], Some("one"));
    assert_eq!(page.tap(MemoryTouch::Forget(one)).await, expected);

    // The same row tapped twice, an id never given out, and one too large to store.
    for touch in [
        MemoryTouch::Forget(one),
        MemoryTouch::Forget(999),
        MemoryTouch::Forget(u64::MAX),
        MemoryTouch::Restore(999),
        MemoryTouch::Restore(u64::MAX),
    ] {
        assert_eq!(page.tap(touch).await, expected, "{touch:?}");
    }
    assert_eq!(page.stored().await, ["two"]);
}

#[tokio::test]
async fn an_undo_after_the_page_has_closed_changes_nothing() {
    let mut page = Page::open_with(&["one", "two"]).await;
    let one = page.id("one").await;
    page.tap(MemoryTouch::Forget(one)).await;
    page.close().await;

    page.touches
        .send(MemoryTouch::Restore(one))
        .await
        .expect("served");
    page.nothing_sent().await;
    assert_eq!(page.stored().await, ["two"]);

    assert_eq!(page.open().await, texts(&["two"], None));
    let after = page.tap(MemoryTouch::Restore(one)).await;
    assert_eq!(after, texts(&["two"], None));
    assert_eq!(page.stored().await, ["two"]);
}

/// The tap and the close travel apart, so a delete tapped just before the page
/// was closed may be heard after it. The fact must still go.
#[tokio::test]
async fn a_delete_heard_after_the_page_has_closed_still_deletes() {
    let mut page = Page::open_with(&["one", "two"]).await;
    let one = page.id("one").await;
    page.close().await;

    page.touches
        .send(MemoryTouch::Forget(one))
        .await
        .expect("served");

    page.nothing_sent().await;
    assert_eq!(page.stored().await, ["two"]);
    assert_eq!(page.panels.shown(), None);
    // It was deleted on no opening of the page, so none can put it back.
    assert_eq!(page.open().await, texts(&["two"], None));
    let after = page.tap(MemoryTouch::Restore(one)).await;
    assert_eq!(after, texts(&["two"], None));
}

#[tokio::test]
async fn closed_and_opened_again_at_once_it_has_nothing_to_undo() {
    let mut page = Page::open_with(&["one", "two"]).await;
    let one = page.id("one").await;
    page.tap(MemoryTouch::Forget(one)).await;

    // No time for anything to hear of the close by itself.
    page.panels.close().await.expect("the panel task runs");
    show_memory(&page.panels, Some(&page.facts))
        .await
        .expect("it opens");
    assert_eq!(page.next().await, ToOrb::HidePanel {});
    assert_eq!(page.next_list().await, texts(&["two"], None));
    page.nothing_sent().await;

    let after = page.tap(MemoryTouch::Restore(one)).await;
    assert_eq!(after, texts(&["two"], None));
}

#[tokio::test]
async fn asked_for_again_while_it_shows_the_undo_is_still_there() {
    let mut page = Page::open_with(&["one", "two"]).await;
    let one = page.id("one").await;
    page.tap(MemoryTouch::Forget(one)).await;

    // Opening sends the list, and the page's own answer follows it.
    page.open().await;
    assert_eq!(page.next_list().await, texts(&["two"], Some("one")));
    page.nothing_sent().await;
}

#[tokio::test]
async fn an_undo_into_a_full_list_is_refused_and_drops_nothing() {
    // Six noted facts of 197 bytes are the whole 1,200 bytes of the list.
    let text = |tag: char| format!("{tag}{}", "n".repeat(196));
    let mut page = Page::start().await;
    for tag in ['a', 'b', 'c', 'd', 'e', 'f'] {
        page.facts
            .insert(&text(tag), FactOrigin::Noted)
            .await
            .expect("fits");
    }
    page.open().await;
    let (a, b) = (page.id(&text('a')).await, page.id(&text('b')).await);
    page.tap(MemoryTouch::Forget(a)).await;
    page.add(&text('g')).await;
    let full = page.next_list().await;
    assert_eq!(full.0.len(), 6);
    assert_eq!(full.1, Some(text('a')));
    let before = page.stored().await;

    let reason = page.refused(MemoryTouch::Restore(a)).await;

    assert_eq!(
        reason,
        "The list is full. Tell me to forget something first."
    );
    assert_eq!(page.stored().await, before);
    page.nothing_sent().await;
    // With room again the same undo works.
    let b = FactId(i64::try_from(b).expect("small"));
    page.facts.remove(b).await.expect("removed");
    assert_eq!(page.next_list().await.1, Some(text('a')));
    let restored = page.tap(MemoryTouch::Restore(a)).await;
    assert_eq!((restored.0.len(), restored.1), (6, None));
}

#[tokio::test]
async fn a_change_by_voice_or_by_noting_shows_on_the_open_page() {
    let mut page = Page::open_with(&["one"]).await;
    let mut memory = MemoryControl::default();

    // "remember that ...", after a new conversation has begun.
    page.session.reset().await.expect("a new session");
    memory.remember("two", &page.session).await;
    assert_eq!(page.next_list().await, texts(&["two", "one"], None));
    // "forget that".
    let forget = crate::features::control::MemoryCommand::ForgetFocus;
    memory.run(forget, None, &mut page.session).await;
    assert_eq!(page.next_list().await, texts(&["one"], None));

    // Noting while idle.
    let archive =
        crate::storage::ConversationArchive::open(page.directory.path().join("jarvis.sqlite3"))
            .await
            .expect("opens");
    let turn = archive
        .append_turn(
            "I have a job.",
            crate::storage::ArchiveOutcome::Completed("Noted.".to_owned()),
            crate::storage::MemoryEligibility::Eligible,
            &[],
            None,
        )
        .await
        .expect("archived")
        .turn_id;
    page.facts
        .finish_examination(turn, vec!["The user has a job.".to_owned()])
        .await
        .expect("noted");
    assert_eq!(
        page.next_list().await,
        texts(&["The user has a job.", "one"], None)
    );
    page.nothing_sent().await;
}

#[tokio::test]
async fn a_change_never_opens_a_closed_page() {
    let mut page = Page::open_with(&["one"]).await;
    page.close().await;

    page.add("two").await;

    page.nothing_sent().await;
    assert_eq!(page.panels.shown(), None);
}

/// What changes between the read and the opening cannot be sent by
/// `serve_memory`, which finds no page yet.
#[tokio::test]
async fn a_change_while_the_page_opens_is_sent_after_it() {
    let page = Page::start().await;
    page.add("one").await;
    let (panels, inbox) = channel();
    let facts = page.facts.clone();
    let opener = panels.clone();
    let mut opening = Box::pin(show_memory(&opener, Some(&facts)));
    // Read, and waiting for the panel state, which does not run yet.
    tokio::select! {
        _ = &mut opening => panic!("it cannot have opened"),
        () = sleep(QUIET) => {}
    }
    page.add("two").await;

    let (to_orb, mut sent) = mpsc::channel(8);
    let (_events, from_orb) = mpsc::channel(8);
    let orb = OrbHandle {
        to_orb,
        from_orb,
        screens: watch::channel(1).1,
    };
    tokio::spawn(async move { match inbox.run(Some(orb), PANEL_TIMEOUT).await {} });
    opening.await.expect("it opens");

    for expected in [texts(&["one"], None), texts(&["two", "one"], None)] {
        let message = timeout(WAIT, sent.recv()).await.expect("in time");
        let Some(ToOrb::ShowMemory(sent)) = message else {
            panic!("the list is sent: {message:?}");
        };
        assert_eq!(listed(&sent), expected);
    }
}

#[tokio::test]
async fn a_change_that_storage_cannot_make_is_refused() {
    let mut page = Page::open_with(&["one"]).await;
    rusqlite::Connection::open(page.directory.path().join("jarvis.sqlite3"))
        .expect("opens")
        .execute_batch("DROP TABLE facts;")
        .expect("dropped");

    let deleted = page.refused(MemoryTouch::Forget(1)).await;
    assert_eq!(deleted, "I cannot save that right now.");
    // Nothing to put back, so the answer is the list, which cannot be read.
    let answered = page.refused(MemoryTouch::Restore(1)).await;
    assert_eq!(answered, "I cannot read what I remember.");
}

/// Storage keeps a list far within these, but a database changed by hand must
/// not stop Jarvis.
#[test]
fn a_list_past_the_pages_limits_is_cut_to_them() {
    let fact = |id, chars| Fact {
        id: FactId(id),
        text: "a".repeat(chars),
        origin: FactOrigin::Stated,
        created_at_unix_ms: 0,
    };
    let listed: Vec<Fact> = (1..=401).map(|id| fact(id, 201)).collect();

    let page = memory_panel(&listed, Some(&fact(500, 201)), &TimeZone::UTC);

    assert_eq!(page.facts().len(), 400);
    assert_eq!(page.facts()[0].id, 401, "the newest are kept");
    assert_eq!(page.facts()[0].text.len(), 200);
    assert_eq!(page.removed().map(|removed| removed.text.len()), Some(200));
}
