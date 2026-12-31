//! What Jarvis says without being asked (speaks-first): one place decides when,
//! whatever the reason (S6).
//!
//! Each [`Topic`] has one producer, which publishes everything it has to say as a
//! whole list. A list replaces the topic's last one, so an event that moved takes
//! its old warning with it, and publishing the same list twice changes nothing.
//! When a thing is said, and whether it was said before, is not the producer's
//! business.
//!
//! What an interface says at a touch, the morning summary (speaks-first 03), is
//! not chosen here, but it is noted here, so it too is said once and counts for
//! the wait between two sentences.

mod alerts;
mod decide;

use std::{collections::BTreeMap, time::Duration};

use jiff::{Timestamp, Zoned, tz::TimeZone};
use orb_protocol::BuiltPanel;
use tokio::sync::watch;

use crate::features::timers::WallClock;
use crate::storage::{StorageError, ToldHow, UnaskedRepository};

use decide::choose;

pub(crate) use alerts::Alerts;
pub(crate) use decide::Told;

/// How long after one unasked sentence the next may come (S7), unless it is
/// [`Urgency::Near`].
pub(crate) const BETWEEN_SAYINGS: Duration = Duration::from_secs(10 * 60);

/// The first hour of the day in which Jarvis may speak unasked: before it, from
/// midnight on, he only shows (S4).
const QUIET_UNTIL_HOUR: i8 = 8;

/// The longest a Panel of the quiet hours stays by itself. What is still so then,
/// such as no internet, is said after them.
const SHOWN_FOR_AT_MOST: Duration = Duration::from_secs(30 * 60);

/// How often the clock is read while nothing is due, so a thing is told at most
/// this long after its time. Only memory is read.
const RECHECK: Duration = Duration::from_secs(10);

/// What a thing to say is about.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Topic {
    /// A calendar event that is near.
    Events,
    /// The internet going, and coming back (offline 02).
    Internet,
}

/// Names one thing to say, so it is never said twice, also after a restart. It is
/// stored: it holds no private text, such as an event's title (S2).
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct SayingKey(pub(crate) String);

/// The keys of what is said of the internet (offline 02). An outage is named by
/// when its first check failed, in unix milliseconds, so each is told once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum InternetKey {
    Gone { outage: i64 },
    Back { outage: i64 },
}

impl InternetKey {
    const GONE: &str = "internet:gone:";
    const BACK: &str = "internet:back:";

    pub(crate) fn key(self) -> SayingKey {
        SayingKey(match self {
            Self::Gone { outage } => format!("{}{outage}", Self::GONE),
            Self::Back { outage } => format!("{}{outage}", Self::BACK),
        })
    }

    /// `None` for the key of anything else.
    pub(crate) fn of(key: &SayingKey) -> Option<Self> {
        if let Some(outage) = key.0.strip_prefix(Self::GONE) {
            return outage.parse().ok().map(|outage| Self::Gone { outage });
        }
        let outage = key.0.strip_prefix(Self::BACK)?.parse().ok()?;
        Some(Self::Back { outage })
    }
}

/// Whether a thing to say keeps its distance from the last one (S7).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Urgency {
    /// Said as soon as Jarvis is idle: an event that is near.
    Near,
    /// Waits until the last unasked sentence is long enough ago.
    CanWait,
}

/// One thing to say. It matters from `from_unix_ms` until just before
/// `until_unix_ms`; outside that it is neither said nor shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Saying {
    pub(crate) key: SayingKey,
    /// Said aloud, so never with an event's title (S3).
    pub(crate) line: String,
    /// Opened on the screen with it.
    pub(crate) panel: Option<BuiltPanel>,
    pub(crate) urgency: Urgency,
    pub(crate) from_unix_ms: i64,
    pub(crate) until_unix_ms: i64,
}

/// What every topic has to say.
pub(crate) type Sayings = BTreeMap<Topic, Vec<Saying>>;

/// How a producer says what it has to say. Cheap to clone.
#[derive(Clone)]
pub(crate) struct SayingsHandle {
    sayings: watch::Sender<Sayings>,
}

impl SayingsHandle {
    /// Replaces everything `topic` has to say.
    pub(crate) fn publish(&self, topic: Topic, sayings: Vec<Saying>) {
        self.sayings.send_if_modified(|current| {
            if current.get(&topic) == Some(&sayings) {
                return false;
            }
            current.insert(topic, sayings);
            true
        });
    }
}

/// A handle for the producers, and what they have to say for [`Unasked::open`].
pub(crate) fn channel() -> (SayingsHandle, watch::Receiver<Sayings>) {
    let (sayings, receiver) = watch::channel(Sayings::new());
    (SayingsHandle { sayings }, receiver)
}

/// What to tell now.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Telling {
    /// Say the line, and open its Panel.
    Say(Saying),
    /// Quiet hours: only open the Panel, for as long as it matters.
    Show {
        key: SayingKey,
        /// Not said: it is what the Alerts page keeps of a Panel without a list.
        line: String,
        panel: BuiltPanel,
        stays: Duration,
    },
}

/// The one place that decides (S6). An interface owns it and asks while idle.
pub(crate) struct Unasked {
    published: watch::Receiver<Sayings>,
    /// `None` without the archive: what was told is then forgotten at the end.
    repository: Option<UnaskedRepository>,
    /// Followed by a producer whose next sentence depends on the last one.
    told: watch::Sender<Told>,
    clock: Box<dyn WallClock>,
    zone: TimeZone,
    /// Where the words of what is told are kept (speaks-first 07).
    alerts: Alerts,
}

impl Unasked {
    /// Reads what was told before. When that fails Jarvis goes on without it, and
    /// the error is returned too, for a warning.
    pub(crate) async fn open(
        published: watch::Receiver<Sayings>,
        repository: Option<UnaskedRepository>,
        clock: impl WallClock,
        zone: TimeZone,
    ) -> (Self, Option<StorageError>) {
        let read = match &repository {
            Some(repository) => repository.told().await.map(Told::from),
            None => Ok(Told::default()),
        };
        let (told, error) = match read {
            Ok(told) => (told, None),
            Err(error) => (Told::default(), Some(error)),
        };
        let unasked = Self {
            published,
            repository,
            told: watch::Sender::new(told),
            clock: Box::new(clock),
            zone,
            alerts: Alerts::default(),
        };
        (unasked, error)
    }

    /// Keeps the words of what is told in `alerts`; without it they are not kept.
    pub(crate) fn with_alerts(mut self, alerts: Alerts) -> Self {
        self.alerts = alerts;
        self
    }

    pub(crate) fn alerts(&self) -> &Alerts {
        &self.alerts
    }

    /// Follows what was told, what was read at [`Self::open`] included.
    pub(crate) fn follow_told(&self) -> watch::Receiver<Told> {
        self.told.subscribe()
    }

    /// Waits until there is something to tell. It is chosen as this returns, from
    /// what is published then. Safe to drop at any `.await`: nothing changes
    /// before [`Self::record`], and until then it is chosen again.
    pub(crate) async fn next(&mut self) -> Telling {
        loop {
            let now = self.clock.now_unix_ms();
            let telling = choose(
                &self.published.borrow_and_update(),
                &self.told.borrow(),
                now,
                &self.zone,
            );
            if let Some(telling) = telling {
                return telling;
            }
            tokio::select! {
                // An error means every producer is gone; the clock still runs.
                Ok(()) = self.published.changed() => {}
                () = tokio::time::sleep(RECHECK) => {}
            }
        }
    }

    /// The time by the clock and in the zone this place decides by. `None` when
    /// the clock reads no date.
    pub(crate) fn now(&self) -> Option<Zoned> {
        let now = Timestamp::from_millisecond(self.clock.now_unix_ms()).ok()?;
        Some(now.to_zoned(self.zone.clone()))
    }

    /// Whether the thing under `key` was said, before or since the start.
    pub(crate) fn was_said(&self, key: &SayingKey) -> bool {
        self.told.borrow().was_said(key)
    }

    /// Notes that `telling` is told. Call it before telling: after a crash the
    /// thing may be lost, but it is never said twice. On an error it is
    /// remembered until a restart only.
    pub(crate) async fn record(&mut self, telling: &Telling) -> Result<(), StorageError> {
        match telling {
            Telling::Say(saying) => self.note(&saying.key, ToldHow::Said).await,
            Telling::Show { key, .. } => self.note(key, ToldHow::Shown).await,
        }
    }

    /// As [`Self::record`], for a sentence that did not come from [`Self::next`].
    /// It counts for [`BETWEEN_SAYINGS`] like any other.
    pub(crate) async fn record_said(&mut self, key: &SayingKey) -> Result<(), StorageError> {
        self.note(key, ToldHow::Said).await
    }

    async fn note(&mut self, key: &SayingKey, how: ToldHow) -> Result<(), StorageError> {
        let now = self.clock.now_unix_ms();
        self.told
            .send_modify(|told| told.add(key.clone(), how, now));
        match &self.repository {
            Some(repository) => repository.record(key.0.clone(), how, now).await,
            None => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/unasked/unasked_tests.rs"]
mod tests;
