//! What Jarvis told Darren by himself, kept for the Alerts page (speaks-first
//! 07). This is the one owner of those rows: whatever tells something saves it
//! here, before telling it, and the page reads it and marks it as seen here.
//!
//! The text may hold calendar titles. It goes to storage and to this Pi's
//! screen, and no line this module writes, no span and no model request carries
//! it.

use std::{sync::Arc, time::Duration};

use jiff::{Timestamp, Zoned, tz::TimeZone};
use orb_protocol::{BuiltPanel, MAX_ALERT_TEXT_CHARS, PanelPart};
use tokio::sync::watch;

use crate::features::timers::WallClock;
use crate::storage::{Alert, AlertId, AlertKind, AlertsRepository, NewAlert, StorageError};

use super::{InternetKey, Telling};

/// How long an alert is kept. An older one goes when one is added, and at start.
pub(crate) const ALERTS_KEPT: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Saves, lists, counts and marks the alerts. Cheap to clone. Without the
/// archive it keeps nothing.
#[derive(Clone, Default)]
pub(crate) struct Alerts {
    kept: Option<Kept>,
}

#[derive(Clone)]
struct Kept {
    repository: AlertsRepository,
    clock: Arc<dyn WallClock>,
    zone: TimeZone,
}

impl Alerts {
    /// Drops what is too old and reads how many are not seen. The error is that
    /// this failed: saving is tried all the same.
    pub(crate) async fn open(
        repository: Option<AlertsRepository>,
        clock: impl WallClock,
        zone: TimeZone,
    ) -> (Self, Option<StorageError>) {
        let alerts = Self {
            kept: repository.map(|repository| Kept {
                repository,
                clock: Arc::new(clock),
                zone,
            }),
        };
        let error = match &alerts.kept {
            Some(kept) => kept.repository.drop_older(kept.cut()).await.err(),
            None => None,
        };
        (alerts, error)
    }

    /// Keeps `alert`, with its texts cut to what the screen takes. One whose key
    /// is kept already changes nothing.
    pub(crate) async fn keep(&self, alert: NewAlert) -> Result<(), StorageError> {
        let Some(kept) = &self.kept else {
            return Ok(());
        };
        let alert = NewAlert {
            text: cut(&alert.text, MAX_ALERT_TEXT_CHARS),
            aloud: cut(&alert.aloud, MAX_ALERT_TEXT_CHARS),
            ..alert
        };
        let now = kept.clock.now_unix_ms();
        kept.repository.add(alert, now, kept.cut()).await
    }

    /// Keeps what [`Unasked::next`](super::Unasked::next) chose, said or only
    /// shown, under its saying's key, so it is one row either way. What is said of
    /// the internet is a notice; everything else comes from the calendar.
    pub(crate) async fn keep_telling(&self, telling: &Telling) -> Result<(), StorageError> {
        let (key, panel, line) = match telling {
            Telling::Say(saying) => (&saying.key, saying.panel.as_ref(), &saying.line),
            Telling::Show {
                key, panel, line, ..
            } => (key, Some(panel), line),
        };
        let kind = match InternetKey::of(key) {
            Some(InternetKey::Gone { .. } | InternetKey::Back { .. }) => AlertKind::Notice,
            None => AlertKind::Event,
        };
        // An event's Panel is a list, which says more than its line.
        let (text, aloud) = panel
            .and_then(event_texts)
            .unwrap_or_else(|| (line.clone(), line.clone()));
        self.keep(NewAlert {
            kind,
            key: key.0.clone(),
            text,
            aloud,
        })
        .await
    }

    /// Keeps the summary of the first tap of the day, once a day.
    pub(crate) async fn keep_summary(&self, line: &str) -> Result<(), StorageError> {
        let Some(now) = self.now() else {
            return Ok(());
        };
        self.keep(NewAlert {
            kind: AlertKind::Summary,
            key: format!("summary:{}", now.date()),
            text: line.to_owned(),
            aloud: line.to_owned(),
        })
        .await
    }

    /// Keeps something Jarvis announced. Each announcement is one of its own.
    pub(crate) async fn keep_notice(&self, line: &str) -> Result<(), StorageError> {
        let Some(kept) = &self.kept else {
            return Ok(());
        };
        self.keep(NewAlert {
            kind: AlertKind::Notice,
            key: format!("notice:{}", kept.clock.now_unix_ms()),
            text: line.to_owned(),
            aloud: line.to_owned(),
        })
        .await
    }

    /// The `limit` newest, newest first; `None` without the archive.
    pub(crate) async fn newest(&self, limit: usize) -> Option<Result<Vec<Alert>, StorageError>> {
        let kept = self.kept.as_ref()?;
        Some(kept.repository.newest(limit).await)
    }

    /// Marks `ids` as seen, and no other.
    pub(crate) async fn mark_seen(&self, ids: Vec<AlertId>) -> Result<(), StorageError> {
        match &self.kept {
            Some(kept) if !ids.is_empty() => kept.repository.mark_seen(ids).await,
            Some(_) | None => Ok(()),
        }
    }

    /// Follows the alerts added from now on; `None` without the archive.
    pub(crate) fn added(&self) -> Option<watch::Receiver<()>> {
        self.kept.as_ref().map(|kept| kept.repository.added())
    }

    /// Follows how many are not seen; `None` without the archive.
    pub(crate) fn unseen(&self) -> Option<watch::Receiver<usize>> {
        self.kept.as_ref().map(|kept| kept.repository.unseen())
    }

    /// The time by the clock and in the zone the page's days are named by.
    pub(crate) fn now(&self) -> Option<Zoned> {
        let kept = self.kept.as_ref()?;
        let now = Timestamp::from_millisecond(kept.clock.now_unix_ms()).ok()?;
        Some(now.to_zoned(kept.zone.clone()))
    }
}

impl Kept {
    /// What was told before this time is too old.
    fn cut(&self) -> i64 {
        let kept_ms = i64::try_from(ALERTS_KEPT.as_millis()).unwrap_or(i64::MAX);
        self.clock.now_unix_ms().saturating_sub(kept_ms)
    }
}

/// What the screen shows of an event warning, its titles and their time, and
/// what may be said of it, the time alone (S3). Both come from its Panel.
fn event_texts(panel: &BuiltPanel) -> Option<(String, String)> {
    let PanelPart::List { title: time, items } = panel.parts().first()? else {
        return None;
    };
    // The titles are cut, never the time.
    let tail = format!(", {time}");
    let room = MAX_ALERT_TEXT_CHARS.saturating_sub(tail.chars().count());
    let titles = cut(&items.join(", "), room);
    Some((format!("{titles}{tail}"), format!("Something at {time}.")))
}

/// `text` in at most `max_chars` characters, a longer one ending in an ellipsis
/// within the limit, with control characters as spaces.
fn cut(text: &str, max_chars: usize) -> String {
    let mut kept: String = text
        .chars()
        .take(max_chars)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if text.chars().nth(max_chars).is_some() {
        kept.pop();
        kept.push('…');
    }
    kept
}

#[cfg(test)]
#[path = "../../../tests/unit/features/unasked/alerts_tests.rs"]
mod tests;
