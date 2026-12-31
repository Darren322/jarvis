use std::{
    fs,
    num::NonZeroU32,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

use jiff::{ToSpan, Zoned};
use orb_protocol::{
    BoardCardId, BoardColumn, BoardColumnName, CalendarMonth, CalendarView, MonthDay, MonthPanel,
    ToOrb,
};
use rig_core::serde_json::json;
use tempfile::TempDir;
use tokio::{sync::watch, time::timeout};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{any, method},
};

use super::*;
use crate::clients::google_calendar::GoogleCalendar;
use crate::features::board::BoardChange;
use crate::features::control::serve_board;
use crate::features::panel::{PANEL_TIMEOUT, PanelHandle, Showing, channel};
use crate::interfaces::orb::OrbHandle;
use crate::storage::{
    ActivityRepository, ConversationArchive, ConversationsRepository, FactsRepository,
};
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
        Self::with_activity(calendar, board, None)
    }

    fn with_activity(
        calendar: Option<CalendarAccess>,
        board: Board,
        activity: Option<ActivityRepository>,
    ) -> Self {
        Self::with_memory(calendar, board, activity, None)
    }

    fn with_memory(
        calendar: Option<CalendarAccess>,
        board: Board,
        activity: Option<ActivityRepository>,
        facts: Option<FactsRepository>,
    ) -> Self {
        Self::with_alerts(calendar, board, activity, facts, Alerts::default())
    }

    fn with_conversations(files: &TempDir, conversations: ConversationsRepository) -> Self {
        let board = Board::new(files.path().to_owned(), None);
        Self::serve(
            None,
            board,
            None,
            None,
            Alerts::default(),
            Some(conversations),
        )
    }

    fn with_alerts(
        calendar: Option<CalendarAccess>,
        board: Board,
        activity: Option<ActivityRepository>,
        facts: Option<FactsRepository>,
        alerts: Alerts,
    ) -> Self {
        Self::serve(calendar, board, activity, facts, alerts, None)
    }

    fn serve(
        calendar: Option<CalendarAccess>,
        board: Board,
        activity: Option<ActivityRepository>,
        facts: Option<FactsRepository>,
        alerts: Alerts,
        conversations: Option<ConversationsRepository>,
    ) -> Self {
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
            serve_menu(
                tap_queue,
                &menu_panels,
                calendar.as_ref(),
                &board,
                activity.as_ref(),
                facts.as_ref(),
                &alerts,
                conversations.as_ref(),
                say,
            )
            .await;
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
        (None, MenuPanel::CalendarWeek, "The calendar is not set up."),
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

/// The month `ahead` months after this one.
fn month_from_now(ahead: i32) -> CalendarMonth {
    let date = Zoned::now()
        .date()
        .first_of_month()
        .saturating_add(ahead.months());
    CalendarMonth::new(
        u16::try_from(date.year()).expect("a year of today"),
        u8::try_from(date.month()).expect("a month"),
    )
    .expect("a month")
}

/// A calendar that answers its first read at once and every later one only
/// after `delay`.
async fn calendar_slow_to_turn(delay: Duration) -> (CalendarAccess, MockServer) {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": "token", "expires_in": 3600})),
        )
        .mount(&server)
        .await;
    let nothing = ResponseTemplate::new(200).set_body_json(json!({"items": []}));
    Mock::given(method("GET"))
        .respond_with(nothing.clone())
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(nothing.set_delay(delay))
        .mount(&server)
        .await;
    let access = CalendarAccess::Ready(Arc::new(GoogleCalendar::against(&server)));
    (access, server)
}

const TURN_DELAY: Duration = Duration::from_millis(300);

/// Long enough for a read that was not dropped to have arrived.
async fn past_every_read() {
    tokio::time::sleep(TURN_DELAY * 3).await;
}

/// How many reads of the calendar the server has been asked for.
async fn reads(server: &MockServer) -> usize {
    let requests = server.received_requests().await.expect("recording is on");
    requests
        .iter()
        .filter(|request| request.method.as_str() == "GET")
        .count()
}

async fn until_reads(server: &MockServer, count: usize) {
    timeout(WAIT, async {
        while reads(server).await < count {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the calendar is read");
}

/// The menu with this month on its screen.
async fn menu_on_this_month() -> (Menu, MockServer) {
    let (calendar, server) = calendar_slow_to_turn(TURN_DELAY).await;
    let mut menu = Menu::new(Some(calendar), &one_ticket());
    menu.tap(MenuTap::Open(MenuPanel::Calendar)).await;
    assert_eq!(menu.shown_month().await, month_from_now(0));
    (menu, server)
}

impl Menu {
    async fn shown_month(&mut self) -> CalendarMonth {
        match self.shown().await {
            ToOrb::ShowMonth(shown) => shown.month(),
            other => panic!("expected a month, got {other:?}"),
        }
    }
}

#[tokio::test]
async fn calendar_week_opens_the_ring() {
    let (calendar, _server) = calendar_slow_to_turn(TURN_DELAY).await;
    let mut menu = Menu::new(Some(calendar), &one_ticket());

    menu.tap(MenuTap::Open(MenuPanel::CalendarWeek)).await;

    let shown = menu.shown().await;
    assert!(
        matches!(&shown, ToOrb::ShowCalendar(week) if week.view() == CalendarView::Ring),
        "{shown:?}"
    );
}

#[tokio::test]
async fn of_two_quick_turns_only_the_last_month_is_shown() {
    let (mut menu, server) = menu_on_this_month().await;

    menu.tap(MenuTap::Month(month_from_now(1))).await;
    until_reads(&server, 2).await;
    menu.tap(MenuTap::Month(month_from_now(2))).await;

    assert_eq!(menu.shown_month().await, month_from_now(2));
    past_every_read().await;
    assert!(menu.shown.try_recv().is_err());
    assert!(menu.said.try_recv().is_err());
}

#[tokio::test]
async fn leaving_the_panel_drops_a_month_that_is_still_being_read() {
    let (mut menu, server) = menu_on_this_month().await;

    menu.tap(MenuTap::Month(month_from_now(1))).await;
    until_reads(&server, 2).await;
    menu.tap(MenuTap::Left).await;
    past_every_read().await;

    // The panel state was told nothing here, so only the drop stops the month.
    assert!(menu.shown.try_recv().is_err());
}

#[tokio::test]
async fn a_month_too_far_away_is_not_read_and_drops_nothing() {
    let (mut menu, server) = menu_on_this_month().await;

    menu.tap(MenuTap::Month(month_from_now(1))).await;
    until_reads(&server, 2).await;
    for too_far in [-13, 25] {
        menu.tap(MenuTap::Month(month_from_now(too_far))).await;
    }

    assert_eq!(menu.shown_month().await, month_from_now(1));
    past_every_read().await;
    assert_eq!(reads(&server).await, 2);
    assert!(menu.shown.try_recv().is_err());
}

#[tokio::test]
async fn the_furthest_months_each_way_are_read() {
    let (mut menu, _server) = menu_on_this_month().await;

    for furthest in [-12, 24] {
        menu.tap(MenuTap::Month(month_from_now(furthest))).await;

        assert_eq!(menu.shown_month().await, month_from_now(furthest));
    }
}

/// A screen that still shows a month while Jarvis has no calendar.
#[tokio::test]
async fn a_turn_without_a_calendar_is_refused_on_the_screen_only() {
    let day = MonthDay {
        label: "A day".to_owned(),
        today: false,
        total: 0,
        events: vec![],
    };
    let month = month_from_now(0);
    let shown = MonthPanel::new(
        month,
        "A month".to_owned(),
        None,
        None,
        0,
        28,
        vec![day; 28],
    )
    .expect("within the limits");
    let mut menu = Menu::new(None, &one_ticket());
    let showing = menu.panels.show_month(shown).await.expect("the panels run");
    assert_eq!(showing, Showing::OnScreen);
    menu.shown().await;

    menu.tap(MenuTap::Month(month)).await;

    assert_eq!(
        menu.shown().await,
        ToOrb::MonthRefused {
            month,
            reason: "The calendar is not set up.".to_owned()
        }
    );
    assert!(menu.said.try_recv().is_err());
}

#[tokio::test]
async fn the_activity_opens_from_the_archive_and_nothing_is_said() {
    let files = TempDir::new().expect("a directory");
    let archive = ConversationArchive::open(files.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let board = Board::new(files.path().to_owned(), None);
    let mut menu = Menu::with_activity(None, board, Some(archive.activity_repository()));

    menu.tap(MenuTap::Open(MenuPanel::Activity)).await;

    assert!(matches!(menu.shown().await, ToOrb::ShowActivity(_)));
    assert!(menu.said.try_recv().is_err());
}

#[tokio::test]
async fn an_activity_that_cannot_be_read_is_said() {
    let mut menu = Menu::new(None, &one_ticket());

    menu.tap(MenuTap::Open(MenuPanel::Activity)).await;

    assert_eq!(menu.said().await.text(), "I cannot read the activity.");
}

#[tokio::test]
async fn the_memory_page_opens_from_the_archive_and_nothing_is_said() {
    let files = TempDir::new().expect("a directory");
    let archive = ConversationArchive::open(files.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let board = Board::new(files.path().to_owned(), None);
    let mut menu = Menu::with_memory(None, board, None, Some(archive.facts_repository()));

    menu.tap(MenuTap::Open(MenuPanel::Memory)).await;

    assert!(matches!(menu.shown().await, ToOrb::ShowMemory(_)));
    assert!(menu.said.try_recv().is_err());
}

#[tokio::test]
async fn a_memory_page_that_cannot_be_read_is_said() {
    let mut menu = Menu::new(None, &one_ticket());

    menu.tap(MenuTap::Open(MenuPanel::Memory)).await;

    assert_eq!(menu.said().await.text(), "I cannot read what I remember.");
}

#[tokio::test]
async fn the_alerts_page_opens_from_the_menu_and_nothing_is_said() {
    let files = TempDir::new().expect("a directory");
    let archive = ConversationArchive::open(files.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let (alerts, _) = Alerts::open(
        Some(archive.unasked_repository().alerts()),
        crate::features::timers::SystemClock,
        jiff::tz::TimeZone::UTC,
    )
    .await;
    let board = Board::new(files.path().to_owned(), None);
    let mut menu = Menu::with_alerts(None, board, None, None, alerts);

    menu.tap(MenuTap::Open(MenuPanel::Alerts)).await;

    assert!(matches!(menu.shown().await, ToOrb::ShowAlerts(_)));
    assert!(menu.said.try_recv().is_err());
}

#[tokio::test]
async fn an_alerts_page_that_cannot_be_read_is_said() {
    let mut menu = Menu::new(None, &one_ticket());

    menu.tap(MenuTap::Open(MenuPanel::Alerts)).await;

    assert_eq!(menu.said().await.text(), "I cannot read the alerts.");
}

#[tokio::test]
async fn the_conversations_page_and_one_of_them_open_and_nothing_is_said() {
    let files = TempDir::new().expect("a directory");
    let archive = ConversationArchive::open(files.path().join("jarvis.sqlite3"))
        .await
        .expect("archive opens");
    let mut menu = Menu::with_conversations(&files, archive.conversations_repository());

    menu.tap(MenuTap::Open(MenuPanel::Conversations)).await;
    assert!(matches!(menu.shown().await, ToOrb::ShowConversations(_)));

    menu.tap(MenuTap::Conversation(7)).await;
    assert!(matches!(
        menu.shown().await,
        ToOrb::ConversationRefused { id: Some(7), .. }
    ));
    assert!(menu.said.try_recv().is_err());
}

#[tokio::test]
async fn conversations_that_cannot_be_read_are_said() {
    let mut menu = Menu::new(None, &one_ticket());

    menu.tap(MenuTap::Open(MenuPanel::Conversations)).await;

    assert_eq!(menu.said().await.text(), "I cannot read our conversations.");
}
