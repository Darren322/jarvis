//! What Jarvis says by himself when the internet goes and when it is back
//! (offline 02): the producer of [`Topic::Internet`].
//!
//! It checks nothing: it follows what the monitor proves, and what was told,
//! because "it is back" is only said when Darren was told that it was gone. When
//! a thing is said, or only shown, is not its business. No model is involved.

use std::{convert::Infallible, time::Duration};

use orb_protocol::{BuiltPanel, PanelPart};
use tokio::{sync::watch, time::Instant};

use crate::features::timers::WallClock;
use crate::features::unasked::{
    InternetKey, Saying, SayingKey, SayingsHandle, Told, Topic, Urgency,
};

use super::{Connectivity, Proven};

/// How long the internet must have been gone, counted from the first failed
/// check, before that is told, aloud or by the sign on the screen.
pub(super) const GONE_AFTER: Duration = Duration::from_secs(60);
/// The least time from telling that it is gone to telling that of another outage,
/// so a connection that comes and goes gets one pair of lines in this time.
const BETWEEN_OUTAGES: Duration = Duration::from_secs(10 * 60);
/// How long after the return "it is back" is still news.
const BACK_FOR: Duration = Duration::from_secs(30 * 60);
/// How long before a start an outage may have been told and still be the one
/// Darren knows of. After an older one, a start without internet is told anew.
const REMEMBERED: Duration = Duration::from_secs(24 * 60 * 60);

const PANEL_TITLE: &str = "Internet";
const BACK_LINE: &str = "The internet is back, sir.";

/// Publishes what there is to say of the internet, again after every check and
/// everything told. `waits` names what cannot work without it, as a sentence.
///
/// Never returns; safe to drop at any `.await`: what Darren was told is kept by
/// whoever told it, and the rest is made again from the checks.
pub(crate) async fn tell_of_internet(
    waits: String,
    mut proven: watch::Receiver<Proven>,
    mut told: watch::Receiver<Told>,
    clock: impl WallClock,
    sayings: SayingsHandle,
) -> Infallible {
    let mut notices = Notices::new(&waits, clock.now_unix_ms());
    loop {
        let list = notices.sayings(
            *proven.borrow_and_update(),
            &told.borrow_and_update(),
            clock.now_unix_ms(),
        );
        sayings.publish(Topic::Internet, list);
        tokio::select! {
            // An error means the other side is gone, and its branch stays off.
            Ok(()) = proven.changed() => {}
            Ok(()) = told.changed() => {}
            else => std::future::pending().await,
        }
    }
}

/// The failed checks since the last answer.
#[derive(Clone, Copy)]
struct Failing {
    since: Instant,
    /// `since` by the wall clock, read once: it names the outage.
    at_unix_ms: i64,
}

struct Notices {
    gone_line: String,
    started_unix_ms: i64,
    failing: Option<Failing>,
    /// Since when the internet is back, while that is still to be said.
    returned_unix_ms: Option<i64>,
    /// An outage whose return was never told and is now too old to tell.
    given_up: Option<i64>,
}

impl Notices {
    fn new(waits: &str, now_unix_ms: i64) -> Self {
        Self {
            gone_line: format!("I have lost the internet, sir. {waits} The rest of me is fine."),
            started_unix_ms: now_unix_ms,
            failing: None,
            returned_unix_ms: None,
            given_up: None,
        }
    }

    /// Everything there is to say now: one line at most.
    fn sayings(&mut self, proven: Proven, told: &Told, now_unix_ms: i64) -> Vec<Saying> {
        self.failing = proven.failing_since.map(|since| match self.failing {
            Some(failing) if failing.since == since => failing,
            Some(_) | None => Failing {
                since,
                at_unix_ms: now_unix_ms.saturating_sub(millis(since.elapsed())),
            },
        });
        let last = last_told_gone(told);
        // The outage Darren believes he is in, unless its return was told.
        let known = last.filter(|&(outage, told_at)| {
            told_at >= self.started_unix_ms.saturating_sub(millis(REMEMBERED))
                && Some(outage) != self.given_up
        });
        match proven.connectivity {
            Connectivity::Unknown => Vec::new(),
            Connectivity::NoInternet | Connectivity::NoNetwork => {
                // Without a date for it there is no minute to count.
                let Some(failing) = self.failing else {
                    return Vec::new();
                };
                let mut open = known.filter(|&(outage, _)| {
                    told.told_at(&InternetKey::Back { outage }.key()).is_none()
                });
                // A return he was never told of is old news by now, and this is
                // another outage.
                if let Some(returned) = self.returned_unix_ms.take()
                    && now_unix_ms.saturating_sub(returned) >= millis(BACK_FOR)
                    && let Some((outage, _)) = open.take()
                {
                    self.given_up = Some(outage);
                }
                let after_a_minute = failing.at_unix_ms.saturating_add(millis(GONE_AFTER));
                let (outage, from) = match open {
                    // Published again: one only shown at night is still to say.
                    Some((outage, _)) => (outage, after_a_minute),
                    None => {
                        // A time ahead of the clock, which was set back, does
                        // not count: it could keep him silent for days.
                        let spaced = last
                            .filter(|&(_, told_at)| told_at <= now_unix_ms)
                            .map(|(_, told_at)| told_at.saturating_add(millis(BETWEEN_OUTAGES)));
                        (
                            failing.at_unix_ms,
                            spaced.map_or(after_a_minute, |spaced| spaced.max(after_a_minute)),
                        )
                    }
                };
                let key = InternetKey::Gone { outage }.key();
                vec![saying(key, "Lost", self.gone_line.clone(), from, i64::MAX)]
            }
            // The last check failed, though that proves nothing yet: a return is
            // not told on the strength of it.
            Connectivity::Online if self.failing.is_some() => Vec::new(),
            Connectivity::Online => {
                let Some((outage, _)) = known
                    .filter(|&(outage, _)| !told.was_said(&InternetKey::Back { outage }.key()))
                else {
                    self.returned_unix_ms = None;
                    return Vec::new();
                };
                let key = InternetKey::Back { outage }.key();
                // One already shown counts from then, also after a restart.
                let returned = told
                    .told_at(&key)
                    .or(self.returned_unix_ms)
                    .unwrap_or(now_unix_ms);
                self.returned_unix_ms = Some(returned);
                let until = returned.saturating_add(millis(BACK_FOR));
                vec![saying(key, "Back", BACK_LINE.to_owned(), returned, until)]
            }
        }
    }
}

/// The outage told of last, and when.
fn last_told_gone(told: &Told) -> Option<(i64, i64)> {
    told.keys()
        .filter_map(|key| match InternetKey::of(key)? {
            InternetKey::Gone { outage } => Some((outage, told.told_at(key)?)),
            InternetKey::Back { .. } => None,
        })
        .max_by_key(|&(_, told_at)| told_at)
}

/// A line with its card, which is what the quiet hours show of it.
fn saying(key: SayingKey, card: &str, line: String, from: i64, until: i64) -> Saying {
    let panel = BuiltPanel::new(
        PANEL_TITLE.to_owned(),
        vec![PanelPart::Card {
            title: card.to_owned(),
            text: line.clone(),
        }],
    )
    .ok();
    Saying {
        key,
        line,
        panel,
        urgency: Urgency::CanWait,
        from_unix_ms: from,
        until_unix_ms: until,
    }
}

fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
#[path = "../../../tests/unit/features/internet/notices_tests.rs"]
mod tests;
