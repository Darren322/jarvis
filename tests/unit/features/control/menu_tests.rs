use std::{fs, sync::Arc, time::Duration};

use orb_protocol::ToOrb;
use tempfile::TempDir;
use tokio::{sync::watch, time::timeout};
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};

use super::*;
use crate::clients::google_calendar::GoogleCalendar;
use crate::features::panel::{PANEL_TIMEOUT, channel};
use crate::interfaces::orb::OrbHandle;
use crate::tools::calendar::CalendarFailure;

const WAIT: Duration = Duration::from_secs(5);

/// The menu with one screen connected.
struct Menu {
    taps: mpsc::Sender<MenuTap>,
    shown: mpsc::Receiver<ToOrb>,
    said: mpsc::Receiver<Notice>,
}

impl Menu {
    fn new(calendar: Option<CalendarAccess>, board: &TempDir) -> Self {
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
        let dir = board.path().to_owned();
        tokio::spawn(async move {
            serve_menu(tap_queue, &panels, calendar.as_ref(), &dir, say).await;
        });
        Self { taps, shown, said }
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
