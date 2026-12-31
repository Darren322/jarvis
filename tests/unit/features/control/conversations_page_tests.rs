use std::time::Duration;

use jiff::{civil::date, tz::TimeZone};
use orb_protocol::{FromOrb, ToOrb};
use tempfile::TempDir;
use tokio::{
    sync::{mpsc, watch},
    time::timeout,
};

use super::*;
use crate::features::panel::{PANEL_TIMEOUT, channel};
use crate::interfaces::orb::OrbHandle;
use crate::storage::{ArchiveOutcome, ConversationArchive, MemoryEligibility};

const WAIT: Duration = Duration::from_secs(5);

/// One screen, the panel state and an archive.
struct Screen {
    panels: PanelHandle,
    sent: mpsc::Receiver<ToOrb>,
    events: mpsc::Sender<FromOrb>,
    connected: watch::Sender<usize>,
    archive: ConversationArchive,
    directory: TempDir,
}

impl Screen {
    async fn new() -> Self {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let archive = ConversationArchive::open(directory.path().join("jarvis.sqlite3"))
            .await
            .expect("archive opens");
        let (panels, inbox) = channel();
        let (to_orb, sent) = mpsc::channel(8);
        let (events, from_orb) = mpsc::channel(8);
        let (connected, screens) = watch::channel(1);
        tokio::spawn(async move {
            let orb = OrbHandle {
                to_orb,
                from_orb,
                screens,
            };
            match inbox.run(Some(orb), PANEL_TIMEOUT).await {}
        });
        Self {
            panels,
            sent,
            events,
            connected,
            archive,
            directory,
        }
    }

    async fn said(&self, asked: &str) {
        let outcome = ArchiveOutcome::Completed(format!("You said {asked}."));
        self.archive
            .append_turn(asked, outcome, MemoryEligibility::Eligible, &[], None)
            .await
            .expect("turn is archived");
    }

    /// `count` conversations, of one exchange each.
    async fn talked(&mut self, count: usize) {
        for _ in 0..count {
            self.archive = self.archive.next_session().await.expect("the next starts");
            self.said("hello").await;
        }
    }

    async fn show(&self) -> Result<Notice, ConversationsUnread> {
        let conversations = self.archive.conversations_repository();
        show_conversations(&self.panels, Some(&conversations)).await
    }

    async fn open(&self, id: u64) {
        let conversations = self.archive.conversations_repository();
        open_conversation(id, &self.panels, Some(&conversations)).await;
    }

    /// Takes the turns away, as from a file that is broken.
    fn break_the_turns(&self) {
        rusqlite::Connection::open(self.directory.path().join("jarvis.sqlite3"))
            .and_then(|file| file.execute_batch("ALTER TABLE turns RENAME TO broken"))
            .expect("the table goes");
    }

    async fn sent(&mut self) -> ToOrb {
        timeout(WAIT, self.sent.recv())
            .await
            .expect("something is sent")
            .expect("the panels run")
    }

    async fn page(&mut self) -> ConversationsPanel {
        match self.sent().await {
            ToOrb::ShowConversations(page) => page,
            other => panic!("not the page: {other:?}"),
        }
    }
}

fn said(text: &str) -> Result<Notice, ConversationsUnread> {
    Ok(Notice::Info(text.to_owned()))
}

fn refused(id: u64, reason: &str) -> ToOrb {
    ToOrb::ConversationRefused {
        id,
        reason: reason.to_owned(),
    }
}

#[tokio::test]
async fn he_says_how_many_there_are_and_the_newest_50_are_listed() {
    for (talked, line, listed, has_more) in [
        (0, "Nothing yet, sir.", 0, false),
        (1, "One conversation, sir. It is on the screen.", 1, false),
        (
            12,
            "Twelve conversations, sir. They are on the screen.",
            12,
            false,
        ),
        (
            50,
            "50 conversations, sir. They are on the screen.",
            50,
            false,
        ),
        (
            51,
            "51 conversations, sir. The newest 50 are on the screen.",
            50,
            true,
        ),
    ] {
        let mut screen = Screen::new().await;
        screen.talked(talked).await;

        assert_eq!(screen.show().await, said(line));
        let page = screen.page().await;
        assert_eq!(page.conversations().len(), listed, "{talked}");
        assert_eq!(page.has_more(), has_more, "{talked}");
        assert_eq!(
            page.conversations()
                .iter()
                .filter(|row| row.present)
                .count(),
            listed.min(1),
            "only the one going on is marked"
        );
    }
}

#[tokio::test]
async fn without_a_screen_only_the_number_is_said() {
    let mut screen = Screen::new().await;
    screen.talked(2).await;
    screen.connected.send_replace(0);

    assert_eq!(
        screen.show().await,
        said("Two conversations, sir. No screen is connected to show them on.")
    );
    assert!(screen.sent.try_recv().is_err());
}

#[tokio::test]
async fn a_database_that_cannot_be_read_opens_nothing_and_is_said() {
    let mut screen = Screen::new().await;
    screen.talked(1).await;
    let missing = show_conversations(&screen.panels, None).await;
    screen.break_the_turns();

    for unread in [missing, screen.show().await] {
        let unread = unread.expect_err("nothing was read");
        assert_eq!(unread.said.text(), "I cannot read our conversations.");
    }
    assert!(screen.panels.shown().is_none());
}

#[tokio::test]
async fn a_tapped_conversation_opens_with_its_newest_30_exchanges_in_order() {
    for (exchanges, first, has_more) in [(30, "sentence 1", false), (31, "sentence 2", true)] {
        let mut screen = Screen::new().await;
        for number in 1..=exchanges {
            screen.said(&format!("sentence {number}")).await;
        }
        let _ = screen.show().await;
        let id = screen.page().await.conversations()[0].id;

        screen.open(id).await;

        let ToOrb::ShowConversation(opened) = screen.sent().await else {
            panic!("it opens");
        };
        assert_eq!((opened.id(), opened.has_more()), (id, has_more));
        let shown = opened.exchanges();
        assert_eq!(shown.len(), 30);
        assert_eq!(shown[0].asked.as_deref(), Some(first));
        let last = format!("You said sentence {exchanges}.");
        assert_eq!(shown[29].replied.as_deref(), Some(last.as_str()));
    }
}

#[tokio::test]
async fn one_that_is_gone_or_cannot_be_read_is_refused_and_the_list_stays() {
    let mut screen = Screen::new().await;
    screen.talked(1).await;
    let _ = screen.show().await;
    let id = screen.page().await.conversations()[0].id;

    for gone in [0, id + 1, u64::MAX] {
        screen.open(gone).await;
        assert_eq!(
            screen.sent().await,
            refused(gone, "That conversation is gone.")
        );
    }
    screen.break_the_turns();
    screen.open(id).await;
    assert_eq!(
        screen.sent().await,
        refused(id, "I cannot read that conversation.")
    );
    assert_eq!(screen.panels.on_screen().map(|shown| shown.name()), {
        Some(orb_protocol::PanelName::Conversations)
    });
}

#[tokio::test]
async fn carrying_one_on_closes_the_page_and_a_refusal_is_told_on_it() {
    let mut screen = Screen::new().await;
    screen.talked(1).await;
    let gone = Some("That conversation is gone.");
    let id = SessionId(7);
    assert!(!answer_continue(id, gone, &screen.panels).await);
    assert!(screen.sent.try_recv().is_err(), "no page shows");

    let _ = screen.show().await;
    screen.page().await;
    assert!(answer_continue(id, gone, &screen.panels).await);
    assert_eq!(
        screen.sent().await,
        refused(7, "That conversation is gone.")
    );

    assert!(!answer_continue(id, None, &screen.panels).await);
    assert_eq!(screen.sent().await, ToOrb::HidePanel {});
}

#[tokio::test]
async fn a_conversation_read_too_late_does_not_open_the_page_again() {
    let mut screen = Screen::new().await;
    screen.talked(1).await;
    let _ = screen.show().await;
    let id = screen.page().await.conversations()[0].id;
    screen
        .events
        .send(FromOrb::PanelClosed {})
        .await
        .expect("the panels run");
    let mut shown = screen.panels.watch_shown();
    timeout(WAIT, shown.wait_for(Option::is_none))
        .await
        .expect("the page closes")
        .expect("the panels run");

    screen.open(id).await;
    screen.open(id + 1).await;
    // Answered after both, so neither is still on its way.
    let _ = screen.show().await;

    assert!(matches!(screen.sent().await, ToOrb::ShowConversations(_)));
}

#[test]
fn a_title_is_one_line_and_every_text_is_cut_at_its_limit() {
    let now = date(2026, 12, 31)
        .at(9, 0, 0, 0)
        .to_zoned(TimeZone::UTC)
        .expect("the time exists");
    let title = |words: String| {
        let past = PastConversation {
            id: SessionId(41),
            title: words,
            at_unix_ms: now.timestamp().as_millisecond() - 43_200_000,
            is_present: true,
        };
        row(&past, &now)
    };
    assert_eq!(
        title(" what should\ni pack ".to_owned()),
        Conversation {
            id: 41,
            title: "what should i pack".to_owned(),
            day: "Yesterday".to_owned(),
            time: "9:00 PM".to_owned(),
            present: true,
        }
    );
    let cut = |chars: usize| format!("{}…", "é".repeat(chars - 1));
    assert_eq!(title("é".repeat(120)).title, "é".repeat(120));
    assert_eq!(title("é".repeat(121)).title, cut(120));

    let said = |asked: usize, replied: usize| {
        let exchange = PastExchange {
            asked: Some("é".repeat(asked)),
            replied: Some("é".repeat(replied)),
        };
        opened(1, &[exchange]).exchanges()[0].clone()
    };
    let whole = said(1_000, 4_000);
    assert_eq!(whole.asked, Some("é".repeat(1_000)));
    assert_eq!(whole.replied, Some("é".repeat(4_000)));
    let longer = said(1_001, 4_001);
    assert_eq!(longer.asked, Some(cut(1_000)));
    assert_eq!(longer.replied, Some(cut(4_000)));
}

#[test]
fn an_answer_keeps_its_lines_and_a_missing_side_stays_missing() {
    let exchange = |asked: Option<&str>, replied: Option<&str>| PastExchange {
        asked: asked.map(str::to_owned),
        replied: replied.map(str::to_owned),
    };
    let opened = opened(
        1,
        &[
            exchange(None, Some("Two things:\n- one\n- two\n")),
            exchange(Some("and?"), None),
        ],
    );
    assert_eq!(
        opened.exchanges(),
        [
            Exchange {
                asked: None,
                replied: Some("Two things:\n- one\n- two".to_owned()),
            },
            Exchange {
                asked: Some("and?".to_owned()),
                replied: None,
            },
        ]
    );
}
