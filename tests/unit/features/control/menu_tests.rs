use std::{
    fs,
    num::NonZeroU32,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use orb_protocol::{BoardCardId, BoardColumn, BoardColumnName, ToOrb};
use tempfile::TempDir;
use tokio::{sync::watch, time::timeout};
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};

use super::*;
use crate::clients::google_calendar::GoogleCalendar;
use crate::features::board::BoardChange;
use crate::features::control::serve_board;
use crate::features::panel::{PANEL_TIMEOUT, PanelHandle, channel};
use crate::interfaces::orb::OrbHandle;
use crate::storage::ConversationArchive;
use crate::tools::calendar::CalendarFailure;

const WAIT: Duration = Duration::from_secs(5);

/// The menu with one screen connected.
struct Menu {
    panels: PanelHandle,
    taps: mpsc::Sender<MenuTap>,
    shown: mpsc::Receiver<ToOrb>,
    said: mpsc::Receiver<Notice>,
}

impl Menu {
    fn new(calendar: Option<CalendarAccess>, files: &TempDir) -> Self {
        Self::over(calendar, Board::new(files.path().to_owned(), None))
    }

    fn over(calendar: Option<CalendarAccess>, board: Board) -> Self {
        let (panels, inbox) = channel();
        let (to_orb, shown) = mpsc::channel(16);
        let (events, from_orb) = mpsc::channel(16);
        let orb = OrbHandle {
            to_orb,
            from_orb,
            screens: watch::channel(1).1,
        };
        tokio::spawn(async move {
            // Held so that the orb's side of the channel stays open.
            let _events = events;
            match inbox.run(Some(orb), PANEL_TIMEOUT).await {}
        });
        let (taps, tap_queue) = mpsc::channel(8);
        let (say, said) = mpsc::channel(4);
        let menu_panels = panels.clone();
        tokio::spawn(async move {
            serve_menu(tap_queue, &menu_panels, calendar.as_ref(), &board, say).await;
        });
        Self {
            panels,
            taps,
            shown,
            said,
        }
    }

    async fn tap(&self, tap: MenuTap) {
        self.taps.send(tap).await.expect("the menu is served");
    }

    async fn shown(&mut self) -> ToOrb {
        timeout(WAIT, self.shown.recv())
            .await
            .expect("a panel opens")
            .expect("the panels run")
    }

    async fn said(&mut self) -> Notice {
        timeout(WAIT, self.said.recv())
            .await
            .expect("a line is said")
            .expect("the menu is served")
    }
}

fn one_ticket() -> TempDir {
    let dir = TempDir::new().expect("a directory");
    let issues = dir.path().join("e/issues");
    fs::create_dir_all(&issues).expect("directories");
    fs::write(
        issues.join("01-a.md"),
        "# 01: A\n\nStatus: ready-for-agent\n",
    )
    .expect("writes");
    dir
}

/// A calendar whose server takes longer to answer than any test waits.
async fn slow_calendar() -> (CalendarAccess, MockServer) {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(200).set_delay(WAIT * 2))
        .mount(&server)
        .await;
    let access = CalendarAccess::Ready(Arc::new(GoogleCalendar::against(&server)));
    (access, server)
}

#[tokio::test]
async fn a_tap_opens_its_panel_and_nothing_is_said() {
    let mut menu = Menu::new(None, &one_ticket());

    menu.tap(MenuTap::Open(MenuPanel::Stats)).await;
    assert_eq!(
        menu.shown().await,
        ToOrb::ShowPanel {
            panel: PanelName::Stats
        }
    );
    menu.tap(MenuTap::Open(MenuPanel::Camera)).await;
    assert_eq!(
        menu.shown().await,
        ToOrb::ShowPanel {
            panel: PanelName::Camera
        }
    );
    assert!(menu.said.try_recv().is_err());
}

#[tokio::test]
async fn the_board_opens_from_its_files() {
    let files = one_ticket();
    let mut menu = Menu::new(None, &files);

    menu.tap(MenuTap::Open(MenuPanel::Board)).await;

    assert!(matches!(menu.shown().await, ToOrb::ShowBoard(_)));
    assert!(menu.said.try_recv().is_err());
}

#[tokio::test]
async fn a_panel_that_cannot_open_is_said_once_and_the_next_tap_works() {
    let empty = TempDir::new().expect("a directory");
    let signed_out = CalendarAccess::Unusable(CalendarFailure::SignIn);
    for (calendar, panel, line) in [
        (None, MenuPanel::Calendar, "The calendar is not set up."),
        (
            Some(signed_out),
            MenuPanel::Calendar,
            "Calendar needs signing in again.",
        ),
        (None, MenuPanel::Board, "I cannot find the board's files."),
    ] {
        let mut menu = Menu::new(calendar, &empty);

        menu.tap(MenuTap::Open(panel)).await;

        assert_eq!(menu.said().await.text(), line);
        menu.tap(MenuTap::Open(MenuPanel::Stats)).await;
        assert!(matches!(menu.shown().await, ToOrb::ShowPanel { .. }));
        assert!(menu.said.try_recv().is_err());
    }
}

#[tokio::test]
async fn a_later_tap_wins_over_a_calendar_that_is_still_being_read() {
    let (calendar, server) = slow_calendar().await;
    let mut menu = Menu::new(Some(calendar), &one_ticket());

    menu.tap(MenuTap::Open(MenuPanel::Calendar)).await;
    while server
        .received_requests()
        .await
        .is_none_or(|sent| sent.is_empty())
    {
        tokio::task::yield_now().await;
    }
    menu.tap(MenuTap::Open(MenuPanel::Stats)).await;

    assert!(matches!(menu.shown().await, ToOrb::ShowPanel { .. }));
    assert!(menu.said.try_recv().is_err());
}

#[tokio::test]
async fn leaving_the_panel_drops_a_calendar_that_is_still_being_read() {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(500).set_delay(Duration::from_millis(300)))
        .mount(&server)
        .await;
    let calendar = CalendarAccess::Ready(Arc::new(GoogleCalendar::against(&server)));
    let mut menu = Menu::new(Some(calendar), &one_ticket());

    menu.tap(MenuTap::Open(MenuPanel::Calendar)).await;
    menu.tap(MenuTap::Left).await;
    tokio::time::sleep(Duration::from_millis(800)).await;

    assert!(menu.said.try_recv().is_err());
    assert!(menu.shown.try_recv().is_err());
}

/// Every file under `dir`: its path, its bytes and when it was changed.
fn every_file(dir: &Path) -> Vec<(PathBuf, Vec<u8>, SystemTime)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).expect("lists") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files.extend(every_file(&path));
        } else {
            let changed = fs::metadata(&path)
                .and_then(|metadata| metadata.modified())
                .expect("a time");
            let bytes = fs::read(&path).expect("reads");
            files.push((path, bytes, changed));
        }
    }
    files.sort();
    files
}

/// The board on the ticket files under `specs`, with its changes in the database
/// under `data`: what a start of Jarvis puts together.
async fn start_board(specs: &TempDir, data: &TempDir) -> Board {
    let archive = ConversationArchive::open(data.path().join("jarvis.sqlite3"))
        .await
        .expect("the archive opens");
    Board::new(specs.path().to_owned(), Some(archive.board_repository()))
}

fn titles(column: &BoardColumn) -> Vec<&str> {
    column
        .cards
        .iter()
        .map(|card| card.title.as_str())
        .collect()
}

/// Work-board 03 from end to end: what the screen moves and ticks is on the board
/// after a restart, and no ticket file is written.
#[tokio::test]
async fn moves_and_ticks_are_on_the_board_after_a_restart_and_no_file_is_written() {
    let specs = TempDir::new().expect("a directory");
    let data = TempDir::new().expect("a directory");
    for (path, text) in [
        (
            "e/issues/01-a.md",
            "# 01: A\n\nStatus: ready-for-agent\n\n## Acceptance criteria\n- [ ] It opens\n",
        ),
        ("e/issues/02-b.md", "# 02: B\n\nStatus: done\n"),
        ("panel-touch/spec.md", "# Touching\n\nStatus: parked\n"),
    ] {
        let path = specs.path().join(path);
        fs::create_dir_all(path.parent().expect("in a directory")).expect("directories");
        fs::write(path, text).expect("writes");
    }
    let before = every_file(specs.path());
    let card = |id: &str| BoardCardId::try_from(id.to_owned()).expect("a card's id");
    let move_card = |id: &str, to| BoardChange::Move { card: card(id), to };

    let board = start_board(&specs, &data).await;
    let menu = Menu::over(None, start_board(&specs, &data).await);
    let (changes, queue) = mpsc::channel(8);
    for change in [
        BoardChange::Tick {
            card: card("e/01-a"),
            number: NonZeroU32::MIN,
            met: true,
        },
        move_card("e/01-a", BoardColumnName::Done),
        move_card("e/02-b", BoardColumnName::Bin),
        move_card("panel-touch", BoardColumnName::Waiting),
    ] {
        changes.send(change).await.expect("has room");
    }
    drop(changes);
    serve_board(queue, &menu.panels, &board).await;
    drop((menu, board));

    let mut menu = Menu::over(None, start_board(&specs, &data).await);
    menu.tap(MenuTap::Open(MenuPanel::Board)).await;

    let ToOrb::ShowBoard(shown) = menu.shown().await else {
        panic!("the board is shown");
    };
    assert_eq!(titles(shown.todo()), [""; 0]);
    assert_eq!(titles(shown.waiting()), ["Touching"]);
    assert_eq!(titles(shown.done()), ["A"]);
    assert_eq!(titles(shown.bin()), ["B"]);
    assert!(shown.done().cards[0].checks[0].met);
    assert_eq!(every_file(specs.path()), before);
}
