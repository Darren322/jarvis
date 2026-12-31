use std::time::Duration;

use orb_protocol::{
    ActivityPanel, ActivityToday, BoardCardId, BoardColumn, BoardPanel, BuiltPanel, CalendarDay,
    CalendarEvent, CalendarMonth, CalendarPanel, CalendarView, FromOrb, GaugeSource, MemoryPanel,
    MonthDay, MonthPanel, PanelName, PanelPart, SearchPanel, SearchResult, ToOrb,
};
use tokio::{
    sync::{
        mpsc::{self, error::TryRecvError},
        watch,
    },
    task::{JoinHandle, yield_now},
};

use super::{PANEL_TIMEOUT, PanelError, PanelHandle, Showing, ShownPanel, channel, timeout_for};
use crate::features::{
    control::{TapAction, tap_action},
    state::AssistantState,
};
use crate::interfaces::orb::OrbHandle;

const ONE_MILLISECOND: Duration = Duration::from_millis(1);

/// A running panel state with the orb's side of its channels.
struct Rig {
    panels: PanelHandle,
    shown_to_orb: mpsc::Receiver<ToOrb>,
    from_orb: mpsc::Sender<FromOrb>,
    /// How many screens are connected.
    screens: watch::Sender<usize>,
    task: JoinHandle<()>,
}

/// A panel state with one screen connected.
fn start() -> Rig {
    start_with(PANEL_TIMEOUT)
}

fn start_with(timeout: Duration) -> Rig {
    let (panels, inbox) = channel();
    let (screens, connected) = watch::channel(1);
    let (to_orb, shown_to_orb) = mpsc::channel(16);
    let (from_orb, orb_events) = mpsc::channel(16);
    let orb = OrbHandle {
        to_orb,
        from_orb: orb_events,
        screens: connected,
    };
    let task = tokio::spawn(async move { match inbox.run(Some(orb), timeout).await {} });
    Rig {
        panels,
        shown_to_orb,
        from_orb,
        screens,
        task,
    }
}

/// Lets the panel task run everything it can without time passing.
async fn settle() {
    for _ in 0..8 {
        yield_now().await;
    }
}

impl Rig {
    async fn show_stats(&mut self) {
        self.show(PanelName::Stats).await;
    }

    async fn show(&mut self, panel: PanelName) {
        let showing = self.panels.show(panel).await;
        assert_eq!(
            showing.expect("the panel task is running"),
            Showing::OnScreen
        );
        assert_eq!(
            self.shown_to_orb.recv().await,
            Some(ToOrb::ShowPanel { panel })
        );
    }

    async fn show_built(&mut self) {
        let showing = self.panels.show_built(facts()).await;
        assert_eq!(
            showing.expect("the panel task is running"),
            Showing::OnScreen
        );
        assert_eq!(
            self.shown_to_orb.recv().await,
            Some(ToOrb::ShowBuiltPanel(facts()))
        );
    }

    async fn show_calendar(&mut self) {
        let showing = self.panels.show_calendar(today()).await;
        assert_eq!(
            showing.expect("the panel task is running"),
            Showing::OnScreen
        );
        assert_eq!(
            self.shown_to_orb.recv().await,
            Some(ToOrb::ShowCalendar(today()))
        );
    }

    async fn show_search(&mut self) {
        let showing = self.panels.show_search(a_search(), [None].into()).await;
        assert_eq!(
            showing.expect("the panel task is running"),
            Showing::OnScreen
        );
        assert_eq!(
            self.shown_to_orb.recv().await,
            Some(ToOrb::ShowSearch(a_search()))
        );
    }

    async fn show_board(&mut self) {
        let showing = self.panels.show_board(board()).await;
        assert_eq!(
            showing.expect("the panel task is running"),
            Showing::OnScreen
        );
        assert_eq!(
            self.shown_to_orb.recv().await,
            Some(ToOrb::ShowBoard(board()))
        );
    }

    /// The orb says the panel was touched, and the panel state hears it.
    async fn touch(&mut self) {
        self.from_orb
            .send(FromOrb::PanelTouched {})
            .await
            .expect("the panel task is running");
        settle().await;
    }

    fn nothing_sent(&mut self) {
        assert!(matches!(
            self.shown_to_orb.try_recv(),
            Err(TryRecvError::Empty)
        ));
    }
}

/// A small built Panel: Darren's facts as a list, and a gauge.
fn facts() -> BuiltPanel {
    BuiltPanel::new(
        "Facts".to_owned(),
        vec![
            PanelPart::List {
                title: "Facts".to_owned(),
                items: vec!["Darren likes tea".to_owned()],
            },
            PanelPart::Gauge {
                source: GaugeSource::Cpu,
            },
        ],
    )
    .expect("within the limits")
}

/// A calendar with one event.
fn today() -> CalendarPanel {
    let event = CalendarEvent {
        time: "2:00 PM to 3:00 PM".to_owned(),
        title: "Dentist".to_owned(),
        place: None,
        next: true,
    };
    let day = CalendarDay {
        label: "Today".to_owned(),
        events: vec![event],
    };
    CalendarPanel::new(CalendarView::List, "Today".to_owned(), vec![day], false)
        .expect("within the limits")
}

#[test]
fn the_stats_panel_times_out_after_the_configured_time() {
    let timeout = Duration::from_secs(7);
    assert_eq!(timeout_for(PanelName::Stats, timeout), Some(timeout));
    assert_eq!(PANEL_TIMEOUT, Duration::from_secs(30));
}

#[test]
fn the_camera_panel_never_times_out() {
    assert_eq!(timeout_for(PanelName::Camera, Duration::from_secs(7)), None);
}

/// Longer than an hour, which is as long as ticket 11 asks the camera to stay.
const OVER_AN_HOUR: Duration = Duration::from_secs(60 * 60 + 1);

#[tokio::test(start_paused = true)]
async fn the_camera_panel_stays_shown_for_over_an_hour() {
    let mut rig = start();
    rig.show(PanelName::Camera).await;

    tokio::time::advance(OVER_AN_HOUR).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Camera));
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn the_camera_replacing_the_stats_drops_the_stats_timeout() {
    let mut rig = start();
    rig.show_stats().await;
    rig.show(PanelName::Camera).await;

    tokio::time::advance(PANEL_TIMEOUT * 2).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Camera));
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn the_panel_is_shown_until_the_timeout_and_then_hidden() {
    let mut rig = start();
    rig.show_stats().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Stats));

    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Stats));
    rig.nothing_sent();

    tokio::time::advance(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn a_panel_closed_message_hides_the_panel_without_a_reply() {
    let mut rig = start();
    rig.show_stats().await;

    rig.from_orb
        .send(FromOrb::PanelClosed {})
        .await
        .expect("the panel task is running");
    settle().await;

    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
    // The old deadline is gone: the timeout does not send a second hide.
    tokio::time::advance(PANEL_TIMEOUT * 2).await;
    settle().await;
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn showing_a_panel_again_replaces_it_and_restarts_the_timeout() {
    let mut rig = start();
    rig.show_stats().await;
    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;
    settle().await;

    rig.show_stats().await;
    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;
    settle().await;
    // The first deadline has passed, but the second show replaced it.
    assert_eq!(rig.panels.shown(), Some(PanelName::Stats));
    rig.nothing_sent();

    tokio::time::advance(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn closing_hides_the_shown_panel_and_does_nothing_when_none_is_shown() {
    let mut rig = start();
    rig.panels.close().await.expect("the panel task is running");
    settle().await;
    rig.nothing_sent();

    rig.show_stats().await;
    rig.panels.close().await.expect("the panel task is running");
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);
}

#[tokio::test(start_paused = true)]
async fn a_tap_means_listen_and_leaves_the_panel_shown() {
    let mut rig = start();
    rig.show_stats().await;

    // A tap never reaches the panel: the loop acts on it from the real state.
    assert_eq!(tap_action(AssistantState::Idle), TapAction::Listen);
    settle().await;

    assert_eq!(rig.panels.shown(), Some(PanelName::Stats));
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn without_an_orb_nothing_is_ever_shown() {
    let (panels, inbox) = channel();
    let task = tokio::spawn(async move { match inbox.run(None, PANEL_TIMEOUT).await {} });

    assert_eq!(
        panels.show(PanelName::Stats).await.unwrap(),
        Showing::NoScreen
    );
    assert_eq!(panels.shown(), None);
    task.abort();
}

#[tokio::test(start_paused = true)]
async fn with_no_screen_nothing_opens_and_a_screen_that_connects_later_finds_nothing() {
    let mut rig = start();
    rig.screens.send_replace(0);

    let asked = [
        rig.panels.show(PanelName::Stats).await,
        rig.panels.show(PanelName::Camera).await,
        rig.panels.show_built(facts()).await,
        rig.panels.show_calendar(today()).await,
    ];
    for showing in asked {
        assert_eq!(showing.unwrap(), Showing::NoScreen);
    }
    rig.screens.send_replace(1);
    settle().await;

    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn the_panel_goes_when_no_screen_is_left_even_without_panel_closed() {
    let mut rig = start();
    rig.screens.send_replace(2);
    rig.show(PanelName::Camera).await;

    rig.screens.send_replace(1);
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Camera));

    rig.screens.send_replace(0);
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

#[tokio::test]
async fn asking_a_stopped_panel_service_is_an_error() {
    let rig = start();
    rig.task.abort();
    let _ = rig.task.await;

    assert!(rig.panels.show(PanelName::Stats).await.is_err());
    assert!(rig.panels.close().await.is_err());
}

#[tokio::test(start_paused = true)]
async fn a_timeout_too_long_for_the_clock_means_the_panel_stays_until_closed() {
    let mut rig = start_with(Duration::MAX);
    rig.show_stats().await;
    settle().await;
    assert!(!rig.task.is_finished());

    tokio::time::advance(Duration::from_secs(86_400)).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Stats));
    rig.task.abort();
}

#[tokio::test(start_paused = true)]
async fn the_configured_timeout_decides_when_the_panel_hides() {
    let configured = Duration::from_secs(1);
    let mut rig = start_with(configured);
    rig.show_stats().await;
    settle().await;

    tokio::time::advance(configured - ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Stats));
    tokio::time::advance(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.task.abort();
}

#[test]
fn a_built_panel_times_out_with_the_stats_timeout() {
    let timeout = Duration::from_secs(7);
    assert_eq!(timeout_for(PanelName::Built, timeout), Some(timeout));
}

#[tokio::test(start_paused = true)]
async fn a_built_panel_is_shown_with_its_parts_until_the_stats_timeout() {
    let mut rig = start();
    rig.show_built().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Built));

    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Built));
    rig.nothing_sent();

    tokio::time::advance(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn a_built_panel_closes_on_panel_closed_without_a_reply() {
    let mut rig = start();
    rig.show_built().await;

    rig.from_orb
        .send(FromOrb::PanelClosed {})
        .await
        .expect("the panel task is running");
    settle().await;

    assert_eq!(rig.panels.shown(), None);
    tokio::time::advance(PANEL_TIMEOUT * 2).await;
    settle().await;
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn closing_hides_a_built_panel() {
    let mut rig = start();
    rig.show_built().await;
    rig.panels.close().await.expect("the panel task is running");
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);
}

#[tokio::test(start_paused = true)]
async fn the_stats_or_the_camera_replace_a_built_panel_and_a_built_panel_replaces_them() {
    let mut rig = start();
    rig.show_built().await;
    rig.show_stats().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Stats));

    rig.show_built().await;
    rig.show(PanelName::Camera).await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Camera));
    // The built Panel's deadline went with it: the camera stays.
    tokio::time::advance(PANEL_TIMEOUT * 2).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Camera));
    rig.nothing_sent();

    // A built Panel over the camera brings the timeout back.
    rig.show_built().await;
    tokio::time::advance(PANEL_TIMEOUT).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);
}

#[tokio::test(start_paused = true)]
async fn showing_a_built_panel_again_replaces_it_and_restarts_the_timeout() {
    let mut rig = start();
    rig.show_built().await;
    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;
    settle().await;

    rig.show_built().await;
    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Built));
    rig.nothing_sent();

    tokio::time::advance(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
}

#[tokio::test(start_paused = true)]
async fn the_built_panel_cannot_be_shown_by_name() {
    let mut rig = start();
    assert!(matches!(
        rig.panels.show(PanelName::Built).await,
        Err(PanelError::BuiltByName)
    ));
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

#[test]
fn the_calendar_times_out_with_the_stats_timeout() {
    let timeout = Duration::from_secs(7);
    assert_eq!(timeout_for(PanelName::Calendar, timeout), Some(timeout));
}

#[tokio::test(start_paused = true)]
async fn the_calendar_is_shown_with_its_events_until_the_stats_timeout() {
    let mut rig = start();
    rig.show_calendar().await;

    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Calendar));
    rig.nothing_sent();

    tokio::time::advance(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);
}

#[tokio::test(start_paused = true)]
async fn the_calendar_closes_by_voice_and_by_a_tap_outside() {
    let mut rig = start();
    rig.show_calendar().await;
    rig.panels.close().await.expect("the panel task is running");
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);

    rig.show_calendar().await;
    rig.from_orb
        .send(FromOrb::PanelClosed {})
        .await
        .expect("the panel task is running");
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn the_calendar_opens_over_every_other_panel_and_each_opens_over_it() {
    let mut rig = start();
    rig.show_stats().await;
    rig.show_calendar().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Calendar));
    rig.show_stats().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Stats));

    rig.show_built().await;
    rig.show_calendar().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Calendar));
    rig.show_built().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Built));

    // The camera drops the calendar's deadline, and the calendar brings one back.
    rig.show_calendar().await;
    rig.show(PanelName::Camera).await;
    tokio::time::advance(PANEL_TIMEOUT * 2).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Camera));
    rig.nothing_sent();
    rig.show_calendar().await;
    tokio::time::advance(PANEL_TIMEOUT).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);
}

#[tokio::test(start_paused = true)]
async fn the_calendar_cannot_be_shown_by_name() {
    let mut rig = start();
    assert!(matches!(
        rig.panels.show(PanelName::Calendar).await,
        Err(PanelError::CalendarByName)
    ));
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn the_panel_on_screen_is_known_with_the_title_it_goes_by() {
    let mut rig = start();
    assert_eq!(rig.panels.on_screen(), None);

    rig.show_stats().await;
    assert_eq!(rig.panels.on_screen(), Some(ShownPanel::Stats));
    rig.show(PanelName::Camera).await;
    assert_eq!(rig.panels.on_screen(), Some(ShownPanel::Camera));
    rig.show_built().await;
    let title = "Facts".to_owned();
    assert_eq!(rig.panels.on_screen(), Some(ShownPanel::Built { title }));
    rig.show_calendar().await;
    let title = "Today".to_owned();
    assert_eq!(rig.panels.on_screen(), Some(ShownPanel::Calendar { title }));

    rig.panels.close().await.expect("the panel task is running");
    settle().await;
    assert_eq!(rig.panels.on_screen(), None);
}

#[test]
fn a_panel_is_described_by_its_title_on_one_line_of_at_most_40_characters() {
    let built = |title: &str| {
        ShownPanel::Built {
            title: title.to_owned(),
        }
        .described()
    };
    let calendar = |title: &str| {
        ShownPanel::Calendar {
            title: title.to_owned(),
        }
        .described()
    };
    let forty = "a".repeat(40);
    let accented = "\u{e9}".repeat(40);
    let cases = [
        (forty.clone(), forty.clone()),
        (format!("{forty}b"), forty.clone()),
        (format!("{accented}b"), accented.clone()),
        // A cut that ends on a space leaves none behind.
        (format!("{} bc", "a".repeat(39)), "a".repeat(39)),
        (
            "Milk\r\n\tand\u{2028}eggs\u{1b}[2J".to_owned(),
            "Milk and eggs [2J".to_owned(),
        ),
    ];
    for (title, named) in cases {
        assert_eq!(
            built(&title),
            format!("a panel called {named}"),
            "{title:?}"
        );
        assert_eq!(
            calendar(&title),
            format!("the calendar, {named}"),
            "{title:?}"
        );
    }
    // A title with nothing to read is left out.
    assert_eq!(built(" \n\u{7} "), "a panel");
    assert_eq!(calendar(""), "the calendar");
    assert_eq!(ShownPanel::Stats.described(), "the stats");
    assert_eq!(ShownPanel::Camera.described(), "the camera");
    assert_eq!(ShownPanel::Board.described(), "the work board");
}

/// The configured time, so that a touch is seen to use it and not the default.
const TOUCHED_TIMEOUT: Duration = Duration::from_secs(7);

#[tokio::test(start_paused = true)]
async fn a_touch_starts_the_time_of_a_shown_panel_again() {
    for panel in [
        PanelName::Stats,
        PanelName::Built,
        PanelName::Calendar,
        PanelName::Board,
        PanelName::Search,
    ] {
        let mut rig = start_with(TOUCHED_TIMEOUT);
        match panel {
            PanelName::Stats => rig.show_stats().await,
            PanelName::Built => rig.show_built().await,
            PanelName::Calendar => rig.show_calendar().await,
            PanelName::Board => rig.show_board().await,
            PanelName::Search => rig.show_search().await,
            PanelName::Camera
            | PanelName::Activity
            | PanelName::Memory
            | PanelName::Alerts
            | PanelName::Conversations => {
                unreachable!("it has no time to start again")
            }
        }
        tokio::time::advance(TOUCHED_TIMEOUT - ONE_MILLISECOND).await;
        settle().await;
        let mut changes = rig.panels.watch_shown();
        changes.mark_unchanged();

        rig.touch().await;
        // The first deadline passes, and then all but the last of the new time.
        tokio::time::advance(TOUCHED_TIMEOUT - ONE_MILLISECOND).await;
        settle().await;
        assert_eq!(rig.panels.shown(), Some(panel));
        rig.nothing_sent();
        // A touch changes nothing for whoever follows the shown panel.
        assert!(!changes.has_changed().expect("the panel task is running"));

        tokio::time::advance(ONE_MILLISECOND).await;
        settle().await;
        assert_eq!(
            rig.shown_to_orb.try_recv(),
            Ok(ToOrb::HidePanel {}),
            "{panel:?}"
        );
        assert_eq!(rig.panels.shown(), None);
    }
}

#[tokio::test(start_paused = true)]
async fn a_touch_leaves_the_camera_without_a_time_limit() {
    let mut rig = start();
    rig.show(PanelName::Camera).await;

    rig.touch().await;
    tokio::time::advance(OVER_AN_HOUR).await;
    settle().await;

    assert_eq!(rig.panels.shown(), Some(PanelName::Camera));
    rig.nothing_sent();
}

/// A touch can arrive after the panel it was on has gone.
#[tokio::test(start_paused = true)]
async fn a_touch_with_no_panel_shown_does_nothing() {
    let mut rig = start();
    rig.show_stats().await;
    tokio::time::advance(PANEL_TIMEOUT).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));

    rig.touch().await;
    tokio::time::advance(PANEL_TIMEOUT * 2).await;
    settle().await;

    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

/// A board with nothing on it: its cards do not matter to the panel state.
fn board() -> BoardPanel {
    let empty = BoardColumn {
        total: 0,
        cards: vec![],
    };
    BoardPanel::new(
        "Files of today".to_owned(),
        empty.clone(),
        empty.clone(),
        empty.clone(),
        empty.clone(),
        empty,
    )
    .expect("within the limits")
}

#[test]
fn the_board_times_out_with_the_stats_timeout() {
    let timeout = Duration::from_secs(7);
    assert_eq!(timeout_for(PanelName::Board, timeout), Some(timeout));
}

#[tokio::test(start_paused = true)]
async fn the_board_is_shown_with_its_cards_until_the_stats_timeout() {
    let mut rig = start();
    rig.show_board().await;

    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Board));
    assert_eq!(rig.panels.on_screen(), Some(ShownPanel::Board));
    rig.nothing_sent();

    tokio::time::advance(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);
}

#[tokio::test(start_paused = true)]
async fn the_board_closes_by_voice_and_by_a_tap_outside() {
    let mut rig = start();
    rig.show_board().await;
    rig.panels.close().await.expect("the panel task is running");
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);

    rig.show_board().await;
    rig.from_orb
        .send(FromOrb::PanelClosed {})
        .await
        .expect("the panel task is running");
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn the_board_opens_over_every_other_panel_and_each_opens_over_it() {
    let mut rig = start();
    rig.show_stats().await;
    rig.show_board().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Board));
    rig.show_stats().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Stats));

    rig.show_built().await;
    rig.show_board().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Board));
    rig.show_built().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Built));

    rig.show_calendar().await;
    rig.show_board().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Board));
    rig.show_calendar().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Calendar));

    // The camera drops the board's deadline, and the board brings one back.
    rig.show_board().await;
    rig.show(PanelName::Camera).await;
    tokio::time::advance(PANEL_TIMEOUT * 2).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Camera));
    rig.nothing_sent();
    rig.show_board().await;
    tokio::time::advance(PANEL_TIMEOUT).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    assert_eq!(rig.panels.shown(), None);
}

#[tokio::test(start_paused = true)]
async fn the_board_cannot_be_shown_by_name() {
    let mut rig = start();
    assert!(matches!(
        rig.panels.show(PanelName::Board).await,
        Err(PanelError::BoardByName)
    ));
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

const REASON: &str = "Not done yet. 1 check is still open.";

fn a_card() -> BoardCardId {
    BoardCardId::try_from("e/01-a".to_owned()).expect("a card's id")
}

fn refused() -> ToOrb {
    ToOrb::BoardRefused {
        card: a_card(),
        reason: REASON.to_owned(),
    }
}

impl Rig {
    /// Both answers a change to the board can get.
    async fn answer_the_board(&self) {
        self.panels
            .update_board(board())
            .await
            .expect("the panel task is running");
        self.panels
            .refuse_board_change(a_card(), REASON.to_owned())
            .await
            .expect("the panel task is running");
    }
}

#[tokio::test(start_paused = true)]
async fn the_board_that_shows_is_updated_without_starting_its_time_again() {
    let mut rig = start();
    rig.show_board().await;
    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;

    rig.answer_the_board().await;
    settle().await;

    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::ShowBoard(board())));
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(refused()));
    assert_eq!(rig.panels.shown(), Some(PanelName::Board));

    tokio::time::advance(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
}

#[tokio::test(start_paused = true)]
async fn an_answer_never_opens_the_board() {
    // Never opened, closed by voice, and another Panel over it.
    let mut rig = start();
    rig.answer_the_board().await;
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();

    rig.show_board().await;
    rig.panels.close().await.expect("the panel task is running");
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    rig.answer_the_board().await;
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();

    rig.show_board().await;
    rig.show_stats().await;
    rig.answer_the_board().await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Stats));
    rig.nothing_sent();
}

/// The orb's "closed" and a change's answer arrive on different queues, and
/// requests are read first: the answer must not overtake the close.
#[tokio::test]
async fn a_close_that_still_waits_is_heard_before_the_board_is_answered() {
    let mut rig = start();
    rig.show_board().await;

    // Both queued before the panel state runs again.
    rig.from_orb
        .try_send(FromOrb::PanelClosed {})
        .expect("the queue has room");
    rig.answer_the_board().await;
    settle().await;

    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn a_board_whose_screen_has_left_is_not_answered() {
    let mut rig = start();
    rig.show_board().await;

    rig.screens.send_replace(0);
    rig.answer_the_board().await;
    settle().await;

    rig.nothing_sent();
}

fn january() -> CalendarMonth {
    CalendarMonth::new(2027, 1).expect("a month")
}

/// A month of empty days: only its title matters to the panel state.
fn month_called(title: &str) -> MonthPanel {
    let day = MonthDay {
        label: "A day".to_owned(),
        today: false,
        total: 0,
        events: vec![],
    };
    MonthPanel::new(
        january(),
        title.to_owned(),
        None,
        None,
        0,
        28,
        vec![day; 28],
    )
    .expect("within the limits")
}

const NO_REACH: &str = "I can't reach your calendar.";

fn month_refused() -> ToOrb {
    ToOrb::MonthRefused {
        month: january(),
        reason: NO_REACH.to_owned(),
    }
}

fn calendar_called(title: &str) -> Option<ShownPanel> {
    Some(ShownPanel::Calendar {
        title: title.to_owned(),
    })
}

impl Rig {
    async fn show_month(&mut self) {
        let showing = self.panels.show_month(month_called("December 2026")).await;
        assert_eq!(
            showing.expect("the panel task is running"),
            Showing::OnScreen
        );
        assert_eq!(
            self.shown_to_orb.recv().await,
            Some(ToOrb::ShowMonth(month_called("December 2026")))
        );
    }

    async fn turn_the_month(&self) {
        self.panels
            .update_month(month_called("January 2027"))
            .await
            .expect("the panel task is running");
    }

    async fn refuse_the_month(&self) {
        self.panels
            .refuse_month(january(), NO_REACH.to_owned())
            .await
            .expect("the panel task is running");
    }

    /// Both answers a turn of the calendar can get.
    async fn answer_the_calendar(&self) {
        self.turn_the_month().await;
        self.refuse_the_month().await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_calendar_that_shows_is_turned_without_starting_its_time_again() {
    let mut rig = start();
    rig.show_month().await;
    assert_eq!(rig.panels.on_screen(), calendar_called("December 2026"));
    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;

    rig.turn_the_month().await;
    settle().await;

    assert_eq!(
        rig.shown_to_orb.try_recv(),
        Ok(ToOrb::ShowMonth(month_called("January 2027")))
    );
    // The prompt names the month that shows now.
    assert_eq!(rig.panels.on_screen(), calendar_called("January 2027"));

    tokio::time::advance(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
}

#[tokio::test(start_paused = true)]
async fn a_refused_month_leaves_the_one_that_shows_and_its_time() {
    let mut rig = start();
    rig.show_month().await;
    tokio::time::advance(PANEL_TIMEOUT - ONE_MILLISECOND).await;

    rig.refuse_the_month().await;
    settle().await;

    assert_eq!(rig.shown_to_orb.try_recv(), Ok(month_refused()));
    assert_eq!(rig.panels.on_screen(), calendar_called("December 2026"));

    tokio::time::advance(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
}

/// The week's ring is the calendar too, and leads back to a month.
#[tokio::test(start_paused = true)]
async fn a_month_takes_the_place_of_the_calendar_list_or_ring() {
    let mut rig = start();
    rig.show_calendar().await;

    rig.turn_the_month().await;
    settle().await;

    assert_eq!(
        rig.shown_to_orb.try_recv(),
        Ok(ToOrb::ShowMonth(month_called("January 2027")))
    );
    assert_eq!(rig.panels.on_screen(), calendar_called("January 2027"));
}

#[tokio::test(start_paused = true)]
async fn a_late_month_never_opens_the_calendar() {
    // Never opened.
    let mut rig = start();
    rig.answer_the_calendar().await;
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();

    // Closed by voice.
    rig.show_month().await;
    rig.panels.close().await.expect("the panel task is running");
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    rig.answer_the_calendar().await;
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();

    // Timed out.
    rig.show_month().await;
    tokio::time::advance(PANEL_TIMEOUT).await;
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    rig.answer_the_calendar().await;
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();

    // Another panel took its place, one that is updated in place too.
    rig.show_month().await;
    rig.show_board().await;
    rig.answer_the_calendar().await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Board));
    rig.nothing_sent();

    // And a board's answer is not for the calendar.
    rig.show_month().await;
    rig.answer_the_board().await;
    settle().await;
    assert_eq!(rig.panels.on_screen(), calendar_called("December 2026"));
    rig.nothing_sent();
}

/// The orb's "closed" and a month's answer arrive on different queues, and
/// requests are read first: the answer must not overtake the close.
#[tokio::test]
async fn a_close_that_still_waits_is_heard_before_the_month_is_turned() {
    let mut rig = start();
    rig.show_month().await;

    // Both queued before the panel state runs again.
    rig.from_orb
        .try_send(FromOrb::PanelClosed {})
        .expect("the queue has room");
    rig.answer_the_calendar().await;
    settle().await;

    assert_eq!(rig.panels.shown(), None);
    rig.nothing_sent();
}

#[tokio::test(start_paused = true)]
async fn a_panel_shown_for_a_time_stays_that_long_and_the_next_one_has_its_own() {
    const STAYS: Duration = Duration::from_secs(20 * 60);
    let rig = start();
    let showing = rig.panels.show_built_for(facts(), STAYS).await;
    assert_eq!(showing.expect("the panel task runs"), Showing::OnScreen);
    settle().await;
    tokio::time::sleep(STAYS - ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.panels.shown(), Some(PanelName::Built));
    tokio::time::sleep(ONE_MILLISECOND).await;
    settle().await;
    assert_eq!(rig.panels.shown(), None);

    let _ = rig.panels.show_built(facts()).await.expect("it runs");
    settle().await;
    tokio::time::sleep(PANEL_TIMEOUT).await;
    settle().await;
    assert_eq!(rig.panels.shown(), None);
    rig.task.abort();
}

fn an_activity_page() -> ActivityPanel {
    let today = ActivityToday {
        answers: 0,
        failed: 0,
        average_ms: None,
    };
    ActivityPanel::new(today, Vec::new()).expect("an empty page is one")
}

/// Observability 02: it is read at leisure, so only closing it ends it.
#[tokio::test(start_paused = true)]
async fn the_activity_page_stays_until_it_is_closed() {
    let mut rig = start();

    let showing = rig.panels.show_activity(an_activity_page()).await;
    assert!(matches!(showing, Ok(Showing::OnScreen)));
    settle().await;
    assert_eq!(
        rig.shown_to_orb.try_recv(),
        Ok(ToOrb::ShowActivity(an_activity_page()))
    );
    rig.touch().await;
    tokio::time::advance(OVER_AN_HOUR).await;
    settle().await;

    assert_eq!(rig.panels.shown(), Some(PanelName::Activity));
    assert_eq!(rig.panels.on_screen(), Some(ShownPanel::Activity));
    rig.nothing_sent();
    assert!(rig.panels.close().await.is_ok());
    settle().await;
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
}

#[tokio::test]
async fn the_activity_page_cannot_be_shown_by_name() {
    let rig = start();

    let shown = rig.panels.show(PanelName::Activity).await;

    assert!(matches!(shown, Err(PanelError::ActivityByName)));
    assert_eq!(rig.panels.shown(), None);
}

/// Observability 02: nothing the model sees changed with the page.
#[test]
fn a_model_run_is_told_of_every_panel_but_the_activity_page() {
    let told = [
        ShownPanel::Stats,
        ShownPanel::Camera,
        ShownPanel::Built {
            title: String::new(),
        },
        ShownPanel::Calendar {
            title: String::new(),
        },
        ShownPanel::Board,
        ShownPanel::Search {
            id: 1,
            pictures: [].into(),
        },
    ];

    assert!(told.iter().all(ShownPanel::is_told_to_the_model));
    assert!(!ShownPanel::Activity.is_told_to_the_model());
    assert_eq!(ShownPanel::Activity.described(), "the activity page");
}

fn a_search() -> SearchPanel {
    let result = SearchResult {
        title: "Things to do in Seoul".to_owned(),
        site: "visitkorea.or.kr".to_owned(),
        text: String::new(),
        picture: false,
    };
    SearchPanel::new(7, vec![result]).expect("one plain result")
}

/// The words are those of the list that this Panel replaced (web-search 04).
#[tokio::test(start_paused = true)]
async fn the_model_is_told_of_a_search_as_before_and_it_opens_only_with_its_results() {
    let mut rig = start();
    rig.show_search().await;

    let shown = rig.panels.on_screen().expect("it shows");
    let list = ShownPanel::Built {
        title: "Web search".to_owned(),
    };
    assert_eq!(shown.described(), list.described());
    assert_eq!(shown.described(), "a panel called Web search");
    assert!(shown.is_told_to_the_model());
    let by_name = rig.panels.show(PanelName::Search).await;
    assert!(matches!(by_name, Err(PanelError::SearchByName)));
}

fn an_empty_memory_page() -> MemoryPanel {
    MemoryPanel::new(Vec::new(), None).expect("an empty page is one")
}

async fn show_memory(rig: &mut Rig) -> u64 {
    let showing = rig.panels.show_memory(an_empty_memory_page()).await;
    assert!(matches!(showing, Ok(Showing::OnScreen)));
    assert_eq!(
        rig.shown_to_orb.recv().await,
        Some(ToOrb::ShowMemory(an_empty_memory_page()))
    );
    rig.panels.memory_opening().expect("the page shows")
}

#[tokio::test(start_paused = true)]
async fn the_memory_page_stays_until_it_is_closed_and_the_model_is_not_told() {
    let mut rig = start();

    show_memory(&mut rig).await;
    rig.touch().await;
    tokio::time::advance(OVER_AN_HOUR).await;
    settle().await;

    assert_eq!(rig.panels.shown(), Some(PanelName::Memory));
    let shown = rig.panels.on_screen().expect("it shows");
    assert!(!shown.is_told_to_the_model());
    assert_eq!(shown.described(), "the memory page");
    rig.nothing_sent();
}

#[tokio::test]
async fn the_memory_page_cannot_be_shown_by_name() {
    let rig = start();

    let shown = rig.panels.show(PanelName::Memory).await;

    assert!(matches!(shown, Err(PanelError::MemoryByName)));
    assert_eq!(rig.panels.shown(), None);
}

/// What can be undone lasts while one opening of the page does.
#[tokio::test]
async fn each_opening_of_the_memory_page_has_its_own_number() {
    let mut rig = start();
    let first = show_memory(&mut rig).await;

    // Asked for again, or brought up to date, while it shows.
    assert_eq!(show_memory(&mut rig).await, first);
    assert!(
        rig.panels
            .update_memory(an_empty_memory_page())
            .await
            .is_ok()
    );
    settle().await;
    assert_eq!(rig.panels.memory_opening(), Some(first));
    assert_eq!(
        rig.shown_to_orb.try_recv(),
        Ok(ToOrb::ShowMemory(an_empty_memory_page()))
    );

    assert!(rig.panels.close().await.is_ok());
    settle().await;
    assert_eq!(rig.panels.memory_opening(), None);
    assert_eq!(rig.shown_to_orb.try_recv(), Ok(ToOrb::HidePanel {}));
    let second = show_memory(&mut rig).await;
    assert_ne!(second, first);

    rig.show(PanelName::Stats).await;
    assert_eq!(rig.panels.memory_opening(), None);
    assert_ne!(show_memory(&mut rig).await, second);
}

#[tokio::test]
async fn an_update_or_a_refusal_never_opens_the_memory_page() {
    let mut rig = start();

    assert!(
        rig.panels
            .update_memory(an_empty_memory_page())
            .await
            .is_ok()
    );
    assert!(rig.panels.refuse_memory("no".to_owned()).await.is_ok());
    settle().await;
    rig.nothing_sent();
    assert_eq!(rig.panels.shown(), None);

    show_memory(&mut rig).await;
    assert!(rig.panels.refuse_memory("no".to_owned()).await.is_ok());
    settle().await;
    assert_eq!(
        rig.shown_to_orb.try_recv(),
        Ok(ToOrb::MemoryRefused {
            reason: "no".to_owned()
        })
    );
}

fn an_empty_alerts_page() -> orb_protocol::AlertsPanel {
    orb_protocol::AlertsPanel::new(Vec::new(), false).expect("an empty page is one")
}

#[tokio::test(start_paused = true)]
async fn the_alerts_page_stays_until_it_is_closed_and_the_model_is_not_told() {
    let mut rig = start();
    let showing = rig
        .panels
        .show_alerts(an_empty_alerts_page(), crate::storage::AlertId(7))
        .await;
    assert!(matches!(showing, Ok(Showing::OnScreen)));
    assert_eq!(
        rig.shown_to_orb.recv().await,
        Some(ToOrb::ShowAlerts(an_empty_alerts_page()))
    );

    rig.touch().await;
    tokio::time::advance(OVER_AN_HOUR).await;
    settle().await;

    assert_eq!(rig.panels.shown(), Some(PanelName::Alerts));
    let shown = rig.panels.on_screen().expect("it shows");
    assert!(!shown.is_told_to_the_model());
    assert_eq!(shown.described(), "the alerts page");
    rig.nothing_sent();
    let by_name = rig.panels.show(PanelName::Alerts).await;
    assert!(matches!(by_name, Err(PanelError::AlertsByName)));
}

#[tokio::test(start_paused = true)]
async fn the_conversations_page_stays_until_it_is_closed_and_the_model_is_not_told() {
    let mut rig = start();
    let page = || {
        orb_protocol::ConversationsPanel::new(Vec::new(), false, None)
            .expect("an empty page is one")
    };
    let opened =
        || orb_protocol::OpenedConversation::new(3, Vec::new(), false).expect("within limits");
    let showing = rig.panels.show_conversations(page()).await;
    assert!(matches!(showing, Ok(Showing::OnScreen)));
    let sent = rig.shown_to_orb.recv().await;
    assert_eq!(sent, Some(ToOrb::ShowConversations(page())));

    let answered = rig.panels.show_conversation(opened()).await;
    assert!(answered.is_ok());
    let sent = rig.shown_to_orb.recv().await;
    assert_eq!(sent, Some(ToOrb::ShowConversation(opened())));
    tokio::time::advance(OVER_AN_HOUR).await;
    settle().await;

    let shown = rig.panels.on_screen().expect("it shows");
    assert_eq!(shown, ShownPanel::Conversations { opening: 1 });
    assert!(!shown.is_told_to_the_model());
    assert_eq!(shown.described(), "the conversations page");
    rig.nothing_sent();
    let by_name = rig.panels.show(PanelName::Conversations).await;
    assert!(matches!(by_name, Err(PanelError::ConversationsByName)));
}

/// An update says whether it was sent, so that nothing is marked as seen that
/// no screen was given.
#[tokio::test(start_paused = true)]
async fn an_update_of_the_alerts_page_says_whether_it_was_sent() {
    let mut rig = start();
    let update = async |rig: &Rig| {
        rig.panels
            .update_alerts(an_empty_alerts_page())
            .await
            .expect("the service runs")
    };
    assert_eq!(update(&rig).await, Showing::NoScreen, "nothing shows");

    let showing = rig
        .panels
        .show_alerts(an_empty_alerts_page(), crate::storage::AlertId(0))
        .await;
    assert!(matches!(showing, Ok(Showing::OnScreen)));
    rig.shown_to_orb.recv().await;

    assert_eq!(update(&rig).await, Showing::OnScreen);
    assert_eq!(
        rig.shown_to_orb.recv().await,
        Some(ToOrb::ShowAlerts(an_empty_alerts_page()))
    );
    rig.show_stats().await;
    assert_eq!(update(&rig).await, Showing::NoScreen, "another panel shows");
    rig.nothing_sent();
}
