//! The Alerts page (speaks-first 07), without the model: "what did I miss",
//! `/alerts` and the menu's button. What is said of it holds how many are new and
//! never what, save with no screen, and then no calendar title (S3).

use std::{convert::Infallible, future};

use jiff::Zoned;
use orb_protocol::{
    Alert as WireAlert, AlertKind as WireKind, AlertsPanel, MAX_ALERTS, MAX_ALERTS_UNSEEN, ToOrb,
};
use tokio::sync::{mpsc, watch};

use super::{Notice, activity::when, memory_page::things};
use crate::features::{
    panel::{PanelHandle, Showing, ShownPanel},
    unasked::Alerts,
};
use crate::storage::{Alert, AlertId, AlertKind};

const UNREADABLE: &str = "I cannot read the alerts.";
const NOTHING_NEW: &str = "Nothing new, sir.";
/// The most alerts said one by one with no screen to show them on.
const MAX_SAID_ALERTS: usize = 3;
/// One more than a page lists, to know whether older ones are left out.
const PAGE_READ: usize = MAX_ALERTS + 1;

/// What the terminal and the menu are told of a page that did not open.
pub(super) fn unreadable() -> Notice {
    Notice::Info(UNREADABLE.to_owned())
}

/// What is said of alerts that could not be read, and what the terminal is
/// warned of.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct AlertsUnread {
    pub(crate) said: Notice,
    pub(crate) warning: String,
}

impl AlertsUnread {
    fn new(warning: String) -> Self {
        Self {
            said: unreadable(),
            warning,
        }
    }
}

/// Opens the Alerts page and gives what is then said. On a connected screen the
/// rows sent are seen from then on. With no screen nothing is marked, and the
/// newest new ones are said after their number.
pub(crate) async fn show_alerts(
    panels: &PanelHandle,
    alerts: &Alerts,
) -> Result<Vec<Notice>, AlertsUnread> {
    // Followed from before the read, so that one added before the page shows,
    // which `serve_alerts` cannot send yet, is not missed.
    let (Some(mut added), Some(unseen), Some(now)) =
        (alerts.added(), alerts.unseen(), alerts.now())
    else {
        return Err(AlertsUnread::new(
            "there are no alerts: local memory storage is unavailable".to_owned(),
        ));
    };
    added.mark_unchanged();
    let rows = read(alerts).await.map_err(AlertsUnread::new)?;
    let seen_up_to = match panels.on_screen() {
        // Asked for again while it shows, it stays the same opening.
        Some(ShownPanel::Alerts { seen_up_to }) => seen_up_to,
        _ => newest_seen(&rows),
    };
    let page = alerts_panel(&rows, seen_up_to, &now);
    let showing = panels
        .show_alerts(page, seen_up_to)
        .await
        .map_err(|error| AlertsUnread::new(format!("could not show the alerts: {error}")))?;
    match showing {
        Showing::OnScreen => {
            // Only what the page holds is said to be on it: an older one that was
            // left out stays unseen, and is never listed again.
            let new = rows
                .iter()
                .take(MAX_ALERTS)
                .filter(|alert| !alert.is_seen)
                .count();
            mark_sent(alerts, &rows).await;
            if added.has_changed().unwrap_or(false) {
                refresh(panels, alerts).await;
            }
            let said = match new {
                0 => said_of(new),
                1 => format!("{} It is on the screen.", said_of(new)),
                _ => format!("{} They are on the screen.", said_of(new)),
            };
            Ok(vec![Notice::Info(said)])
        }
        Showing::NoScreen => {
            let count = said_of(*unseen.borrow());
            let lines = rows
                .iter()
                .filter(|alert| !alert.is_seen)
                .take(MAX_SAID_ALERTS)
                .map(|alert| Notice::Info(alert.aloud.clone()));
            Ok(std::iter::once(Notice::Info(count)).chain(lines).collect())
        }
    }
}

/// How many are new, as it is said.
fn said_of(new: usize) -> String {
    match new {
        0 => NOTHING_NEW.to_owned(),
        _ => format!("{}, sir.", things(new)),
    }
}

/// Keeps the screen's count of unseen alerts and an open page up to date until
/// the screen's server is gone. It never opens the page.
///
/// Safe to drop at any `.await`: marking as seen is one transaction.
pub(crate) async fn serve_alerts(
    alerts: &Alerts,
    panels: &PanelHandle,
    to_orb: mpsc::Sender<ToOrb>,
) -> Infallible {
    let (Some(mut added), Some(mut unseen)) = (alerts.added(), alerts.unseen()) else {
        // Without the archive there is nothing to count.
        match future::pending::<Infallible>().await {}
    };
    let mut told = None;
    loop {
        let count = wire_count(&mut unseen);
        if told != Some(count) {
            if to_orb.send(ToOrb::AlertsUnseen { count }).await.is_err() {
                match future::pending::<Infallible>().await {}
            }
            told = Some(count);
        }
        tokio::select! {
            biased;
            // The alerts keep their senders, so neither fails.
            Ok(()) = added.changed() => refresh(panels, alerts).await,
            Ok(()) = unseen.changed() => {}
        }
    }
}

fn wire_count(unseen: &mut watch::Receiver<usize>) -> u8 {
    let count = *unseen.borrow_and_update();
    u8::try_from(count).map_or(MAX_ALERTS_UNSEEN, |count| count.min(MAX_ALERTS_UNSEEN))
}

/// Sends the alerts as they are now to the page that shows them; what it was
/// sent is seen. With the page gone, or another in its place, nothing is marked.
async fn refresh(panels: &PanelHandle, alerts: &Alerts) {
    let (Some(ShownPanel::Alerts { seen_up_to }), Some(now)) = (panels.on_screen(), alerts.now())
    else {
        return;
    };
    let rows = match read(alerts).await {
        Ok(rows) => rows,
        Err(warning) => return eprintln!("Warning: {warning}"),
    };
    match panels
        .update_alerts(alerts_panel(&rows, seen_up_to, &now))
        .await
    {
        Ok(Showing::OnScreen) => mark_sent(alerts, &rows).await,
        Ok(Showing::NoScreen) => {}
        Err(error) => eprintln!("Warning: could not update the alerts page: {error}"),
    }
}

async fn read(alerts: &Alerts) -> Result<Vec<Alert>, String> {
    match alerts.newest(PAGE_READ).await {
        Some(read) => read.map_err(|error| format!("the alerts could not be read: {error}")),
        None => Ok(Vec::new()),
    }
}

/// Marks the rows of a page that was sent, and no row the page left out.
async fn mark_sent(alerts: &Alerts, rows: &[Alert]) {
    let ids = rows
        .iter()
        .take(MAX_ALERTS)
        .filter(|alert| !alert.is_seen)
        .map(|alert| alert.id)
        .collect();
    if let Err(error) = alerts.mark_seen(ids).await {
        eprintln!("Warning: the alerts could not be marked as seen: {error}");
    }
}

/// The newest of `rows` seen before; every later one is new to an opening. What
/// is seen is older than what is not, as each opening marks the newest.
fn newest_seen(rows: &[Alert]) -> AlertId {
    rows.iter()
        .take(MAX_ALERTS)
        .find(|alert| alert.is_seen)
        .map_or(AlertId(0), |alert| alert.id)
}

/// The page of `rows`, newest first, their days named as seen at `now`.
fn alerts_panel(rows: &[Alert], seen_up_to: AlertId, now: &Zoned) -> AlertsPanel {
    let alerts = rows
        .iter()
        .take(MAX_ALERTS)
        .map(|alert| {
            let (day, time) = when(alert.at_unix_ms, now);
            WireAlert {
                kind: match alert.kind {
                    AlertKind::Event => WireKind::Event,
                    AlertKind::Summary => WireKind::Summary,
                    AlertKind::Timer => WireKind::Timer,
                    AlertKind::Notice => WireKind::Notice,
                },
                text: alert.text.clone(),
                day,
                time,
                new: alert.id > seen_up_to,
            }
        })
        .collect();
    AlertsPanel::new(alerts, rows.len() > MAX_ALERTS)
        .expect("the list is cut to its limit, each text was when kept, and a day is short")
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/alerts_page_tests.rs"]
mod tests;
