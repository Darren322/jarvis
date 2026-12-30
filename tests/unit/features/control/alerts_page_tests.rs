use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

use jiff::tz::TimeZone;
use orb_protocol::FromOrb;
use tempfile::TempDir;
use tokio::{sync::watch, task::JoinHandle, time::timeout};

use super::*;
use crate::features::panel::{PANEL_TIMEOUT, PanelInbox, channel};
use crate::features::timers::WallClock;
use crate::interfaces::orb::OrbHandle;
use crate::storage::{ConversationArchive, NewAlert};

const WAIT: Duration = Duration::from_secs(5);
/// How long nothing has to arrive before nothing is coming.
const QUIET: Duration = Duration::from_millis(200);
/// 2026-12-30 13:30 UTC.
const HALF_PAST_ONE: i64 = 1_798_637_400_000;

/// A clock that goes a millisecond on each reading, so no two keys are alike.
#[derive(Clone)]
struct Ticking(Arc<AtomicI64>);

impl WallClock for Ticking {
    fn now_unix_ms(&self) -> i64 {
        self.0.fetch_add(1, Ordering::SeqCst)
    }
}

async fn alerts_in(path: &Path) -> Alerts {
    let repository = ConversationArchive::open(path)
        .await
        .expect("archive opens")
        .unasked_repository()
        .alerts();
    let clock = Ticking(Arc::new(AtomicI64::new(HALF_PAST_ONE)));
    let (alerts, error) = Alerts::open(Some(repository), clock, TimeZone::UTC).await;
    assert!(error.is_none(), "{error:?}");
    alerts
}

/// Keeps an event alert named `title`.
async fn keep(alerts: &Alerts, title: &str) {
    alerts
        .keep(NewAlert {
            kind: AlertKind::Event,
            key: title.to_owned(),
            text: title.to_owned(),
            aloud: format!("aloud {title}"),
        })
        .await
        .expect("kept");
}

async fn unseen_rows(alerts: &Alerts) -> Vec<String> {
    let rows = alerts.newest(100).await.expect("an archive").expect("read");
    rows.into_iter()
        .filter(|alert| !alert.is_seen)
        .map(|alert| alert.text)
        .collect()
}

/// One screen and the panel state.
struct Screen {
    panels: PanelHandle,
    to_orb: mpsc::Sender<ToOrb>,
    sent: mpsc::Receiver<ToOrb>,
    events: mpsc::Sender<FromOrb>,
    connected: watch::Sender<usize>,
    alerts: Alerts,
    _archive: TempDir,
}

impl Screen {
    /// The panel state is not yet run.
    async fn parts() -> (Self, PanelInbox, OrbHandle) {
        let directory = tempfile::tempdir().expect("a temporary directory");
        let alerts = alerts_in(&directory.path().join("jarvis.sqlite3")).await;
        let (panels, inbox) = channel();
        let (to_orb, sent) = mpsc::channel(32);
        let (events, from_orb) = mpsc::channel(16);
        let (connected, screens) = watch::channel(1);
        let orb = OrbHandle {
            to_orb: to_orb.clone(),
            from_orb,
            screens,
        };
        let screen = Self {
            panels,
            to_orb,
            sent,
            events,
            connected,
            alerts,
            _archive: directory,
        };
        (screen, inbox, orb)
    }

    async fn new() -> Self {
        let (screen, inbox, orb) = Self::parts().await;
        run(inbox, orb);
        screen
    }

    fn serve(&self) -> JoinHandle<()> {
        let (alerts, panels, to_orb) = (
            self.alerts.clone(),
            self.panels.clone(),
            self.to_orb.clone(),
        );
        tokio::spawn(async move { match serve_alerts(&alerts, &panels, to_orb).await {} })
    }

    async fn show(&self) -> Vec<String> {
        let said = show_alerts(&self.panels, &self.alerts)
            .await
            .expect("the alerts are read");
        said.iter().map(|notice| notice.text().to_owned()).collect()
    }

    async fn sent(&mut self) -> ToOrb {
        timeout(WAIT, self.sent.recv())
            .await
            .expect("something is sent")
            .expect("the panels run")
    }

    async fn sends_nothing(&mut self) {
        let sent = timeout(QUIET, self.sent.recv()).await;
        assert!(sent.is_err(), "{sent:?}");
    }

    /// The next page sent: each row's text and whether it is new, and `has_more`.
    async fn page(&mut self) -> (Vec<(String, bool)>, bool) {
        match self.sent().await {
            ToOrb::ShowAlerts(page) => (
                page.alerts()
                    .iter()
                    .map(|alert| (alert.text.clone(), alert.new))
                    .collect(),
                page.has_more(),
            ),
            other => panic!("not the alerts page: {other:?}"),
        }
    }
}

fn run(inbox: PanelInbox, orb: OrbHandle) {
    tokio::spawn(async move { match inbox.run(Some(orb), PANEL_TIMEOUT).await {} });
}

fn rows(rows: &[(&str, bool)]) -> Vec<(String, bool)> {
    rows.iter()
        .map(|(text, new)| ((*text).to_owned(), *new))
        .collect()
}

#[tokio::test]
async fn the_page_lists_newest_first_and_what_was_sent_is_seen() {
    let mut screen = Screen::new().await;
    keep(&screen.alerts, "Dentist").await;
    keep(&screen.alerts, "Lunch").await;

    assert_eq!(
        screen.show().await,
        ["Two things, sir. They are on the screen."]
    );
    let ToOrb::ShowAlerts(page) = screen.sent().await else {
        panic!("the page opens");
    };
    let first = &page.alerts()[0];
    assert_eq!(
        (first.kind, first.day.as_str(), first.time.as_str()),
        (WireKind::Event, "Today", "1:30 PM")
    );
    assert_eq!(page.alerts()[1].text, "Dentist");
    assert!(page.alerts().iter().all(|alert| alert.new));
    assert!(unseen_rows(&screen.alerts).await.is_empty());

    keep(&screen.alerts, "Call").await;
    screen.panels.close().await.expect("closed");
    assert_eq!(screen.sent().await, ToOrb::HidePanel {});
    assert_eq!(
        screen.show().await,
        ["One thing, sir. It is on the screen."]
    );
    assert_eq!(
        screen.page().await.0,
        rows(&[("Call", true), ("Lunch", false), ("Dentist", false)])
    );

    screen.panels.close().await.expect("closed");
    assert_eq!(screen.sent().await, ToOrb::HidePanel {});
    assert_eq!(screen.show().await, ["Nothing new, sir."]);
    assert!(screen.page().await.0.iter().all(|row| !row.1));
}

#[tokio::test]
async fn with_no_alert_the_page_still_opens() {
    let mut screen = Screen::new().await;

    assert_eq!(screen.show().await, ["Nothing new, sir."]);

    assert_eq!(screen.page().await, (Vec::new(), false));
    assert_eq!(
        screen.panels.on_screen(),
        Some(ShownPanel::Alerts {
            seen_up_to: AlertId(0)
        })
    );
}

#[tokio::test]
async fn a_page_takes_50_and_marks_no_row_it_left_out() {
    let mut screen = Screen::new().await;
    for number in 1..=MAX_ALERTS {
        keep(&screen.alerts, &format!("alert {number}")).await;
    }
    screen.show().await;
    let (listed, has_more) = screen.page().await;
    assert_eq!((listed.len(), has_more), (MAX_ALERTS, false));

    // Fifty-one new ones: the oldest of them is left out, is not seen, and is not
    // among those said to be on the screen.
    screen.panels.close().await.expect("closed");
    assert_eq!(screen.sent().await, ToOrb::HidePanel {});
    for number in MAX_ALERTS + 1..=2 * MAX_ALERTS + 1 {
        keep(&screen.alerts, &format!("alert {number}")).await;
    }
    assert_eq!(
        screen.show().await,
        ["50 things, sir. They are on the screen."]
    );
    let (listed, has_more) = screen.page().await;
    assert_eq!((listed.len(), has_more), (MAX_ALERTS, true));
    assert!(listed.iter().all(|row| row.1));
    assert_eq!(unseen_rows(&screen.alerts).await, ["alert 51"]);

    // The one left out is never listed, so it is not said to be there.
    screen.panels.close().await.expect("closed");
    assert_eq!(screen.sent().await, ToOrb::HidePanel {});
    assert_eq!(screen.show().await, ["Nothing new, sir."]);
    assert!(screen.page().await.0.iter().all(|row| !row.1));
}

#[tokio::test]
async fn with_no_screen_at_most_three_are_said_without_titles_and_none_is_seen() {
    let screen = Screen::new().await;
    screen.connected.send_replace(0);

    assert_eq!(screen.show().await, ["Nothing new, sir."]);

    for title in ["a", "b", "c"] {
        keep(&screen.alerts, title).await;
    }
    assert_eq!(
        screen.show().await,
        ["Three things, sir.", "aloud c", "aloud b", "aloud a"]
    );
    keep(&screen.alerts, "d").await;
    assert_eq!(
        screen.show().await,
        ["Four things, sir.", "aloud d", "aloud c", "aloud b"]
    );
    assert_eq!(unseen_rows(&screen.alerts).await, ["d", "c", "b", "a"]);
}

#[tokio::test]
async fn without_the_archive_the_alerts_cannot_be_read() {
    let screen = Screen::new().await;

    let unread = show_alerts(&screen.panels, &Alerts::default())
        .await
        .expect_err("nothing to read");

    assert_eq!(unread.said.text(), "I cannot read the alerts.");
    assert_eq!(screen.panels.shown(), None);
}

#[tokio::test]
async fn the_screen_hears_the_count_at_the_start_and_at_each_change() {
    let mut screen = Screen::new().await;
    let _service = screen.serve();
    assert_eq!(screen.sent().await, ToOrb::AlertsUnseen { count: 0 });

    for number in 1..=usize::from(MAX_ALERTS_UNSEEN) {
        keep(&screen.alerts, &format!("alert {number}")).await;
        let count = u8::try_from(number).expect("small");
        assert_eq!(screen.sent().await, ToOrb::AlertsUnseen { count });
    }
    // The hundredth is counted as 99, which the screen was told already.
    keep(&screen.alerts, "one more").await;
    screen.sends_nothing().await;

    screen.show().await;
    assert!(matches!(screen.sent().await, ToOrb::ShowAlerts(_)));
    assert_eq!(screen.sent().await, ToOrb::AlertsUnseen { count: 50 });
}

#[tokio::test]
async fn an_alert_added_while_the_page_shows_is_seen_at_once_and_still_new() {
    let mut screen = Screen::new().await;
    keep(&screen.alerts, "old").await;
    screen.show().await;
    screen.page().await;
    screen.panels.close().await.expect("closed");
    assert_eq!(screen.sent().await, ToOrb::HidePanel {});
    keep(&screen.alerts, "first").await;
    let _service = screen.serve();
    assert_eq!(screen.sent().await, ToOrb::AlertsUnseen { count: 1 });
    screen.show().await;
    assert_eq!(
        screen.page().await.0,
        rows(&[("first", true), ("old", false)])
    );
    assert_eq!(screen.sent().await, ToOrb::AlertsUnseen { count: 0 });

    keep(&screen.alerts, "second").await;

    let both_new = rows(&[("second", true), ("first", true), ("old", false)]);
    assert_eq!(screen.page().await.0, both_new);
    screen.sends_nothing().await;
    assert!(unseen_rows(&screen.alerts).await.is_empty());

    // Asked for again while it shows, it is the same opening.
    assert_eq!(screen.show().await, ["Nothing new, sir."]);
    assert_eq!(screen.page().await.0, both_new);
}

#[tokio::test]
async fn an_alert_the_screen_was_not_sent_stays_unseen() {
    // Another panel has taken the page's place, the screen closed it, or left.
    for gone in ["replaced", "closed", "left"] {
        let mut screen = Screen::new().await;
        screen.show().await;
        screen.page().await;
        match gone {
            "replaced" => {
                let shown = screen.panels.show(orb_protocol::PanelName::Stats).await;
                assert_eq!(shown.expect("shown"), Showing::OnScreen);
                screen.sent().await;
            }
            "closed" => screen
                .events
                .try_send(FromOrb::PanelClosed {})
                .expect("room"),
            _ => {
                screen.connected.send_replace(0);
            }
        }
        keep(&screen.alerts, "missed").await;
        // What `serve_alerts` does about it.
        refresh(&screen.panels, &screen.alerts).await;

        screen.sends_nothing().await;
        assert_eq!(unseen_rows(&screen.alerts).await, ["missed"], "{gone}");
    }
}

#[tokio::test]
async fn an_alert_added_before_the_page_is_up_is_not_missed() {
    let (mut screen, inbox, orb) = Screen::parts().await;
    let alerts = screen.alerts.clone();
    keep(&alerts, "first").await;
    let panels = screen.panels.clone();
    let opener = screen.alerts.clone();
    // The panel state does not run yet, so the page is read and waits to show.
    let mut opening = Box::pin(show_alerts(&panels, &opener));
    assert!(timeout(QUIET, &mut opening).await.is_err());
    keep(&alerts, "second").await;
    run(inbox, orb);

    timeout(WAIT, opening)
        .await
        .expect("it opens")
        .expect("read");

    assert_eq!(screen.page().await.0, rows(&[("first", true)]));
    assert_eq!(
        screen.page().await.0,
        rows(&[("second", true), ("first", true)])
    );
    assert!(unseen_rows(&screen.alerts).await.is_empty());
}
