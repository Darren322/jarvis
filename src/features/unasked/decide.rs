//! The choice itself, as a pure function of what is published, what was told and
//! one "now", so every limit is tested with plain numbers.

use std::{collections::HashMap, time::Duration};

use jiff::{Timestamp, tz::TimeZone};

use crate::storage::{ToldHow, ToldRows};

use super::{
    BETWEEN_SAYINGS, QUIET_UNTIL_HOUR, SHOWN_FOR_AT_MOST, Saying, SayingKey, Sayings, Telling,
    Urgency,
};

/// What was told before, with when.
#[derive(Debug, Default)]
pub(crate) struct Told {
    said: HashMap<SayingKey, i64>,
    shown: HashMap<SayingKey, i64>,
}

impl Told {
    pub(super) fn add(&mut self, key: SayingKey, how: ToldHow, at_unix_ms: i64) {
        match how {
            ToldHow::Said => {
                self.said.insert(key, at_unix_ms);
            }
            ToldHow::Shown => {
                self.shown.insert(key, at_unix_ms);
            }
        }
    }

    pub(crate) fn was_said(&self, key: &SayingKey) -> bool {
        self.said.contains_key(key)
    }

    /// When the thing under `key` was last said or shown, in unix milliseconds.
    pub(crate) fn told_at(&self, key: &SayingKey) -> Option<i64> {
        self.said.get(key).max(self.shown.get(key)).copied()
    }

    /// The key of everything told, one said and shown twice.
    pub(crate) fn keys(&self) -> impl Iterator<Item = &SayingKey> {
        self.said.keys().chain(self.shown.keys())
    }

    /// Whether a sentence was said less than [`BETWEEN_SAYINGS`] ago. One said in
    /// the future, before the clock was set back, does not count: it could keep
    /// Jarvis silent for days.
    fn spoke_just_now(&self, now_unix_ms: i64) -> bool {
        self.said.values().any(|&said| {
            u128::try_from(now_unix_ms.saturating_sub(said))
                .is_ok_and(|ago_ms| ago_ms < BETWEEN_SAYINGS.as_millis())
        })
    }
}

impl From<ToldRows> for Told {
    fn from(rows: ToldRows) -> Self {
        Self {
            said: rows
                .said
                .into_iter()
                .map(|(key, at)| (SayingKey(key), at))
                .collect(),
            shown: rows
                .shown
                .into_iter()
                .map(|(key, at)| (SayingKey(key), at))
                .collect(),
        }
    }
}

/// The thing to tell at `now`, if any: of those that matter now and were not told,
/// a near one first, then the one that stops mattering first.
pub(super) fn choose(
    sayings: &Sayings,
    told: &Told,
    now_unix_ms: i64,
    zone: &TimeZone,
) -> Option<Telling> {
    let mut open: Vec<&Saying> = sayings
        .values()
        .flatten()
        .filter(|saying| (saying.from_unix_ms..saying.until_unix_ms).contains(&now_unix_ms))
        .filter(|saying| !told.was_said(&saying.key))
        .collect();
    open.sort_by_key(|saying| (saying.urgency != Urgency::Near, saying.until_unix_ms));

    if is_quiet(now_unix_ms, zone) {
        return open
            .into_iter()
            .filter(|saying| !told.shown.contains_key(&saying.key))
            .find_map(|saying| {
                let left_ms = saying.until_unix_ms.saturating_sub(now_unix_ms);
                let left = Duration::from_millis(u64::try_from(left_ms).ok()?);
                Some(Telling::Show {
                    key: saying.key.clone(),
                    line: saying.line.clone(),
                    panel: saying.panel.clone()?,
                    stays: left.min(SHOWN_FOR_AT_MOST),
                })
            });
    }
    let spoke_just_now = told.spoke_just_now(now_unix_ms);
    open.into_iter()
        .find(|saying| match saying.urgency {
            Urgency::Near => true,
            Urgency::CanWait => !spoke_just_now,
        })
        .cloned()
        .map(Telling::Say)
}

/// Whether `now` is between midnight and [`QUIET_UNTIL_HOUR`]. A time that is no
/// date is quiet.
fn is_quiet(now_unix_ms: i64, zone: &TimeZone) -> bool {
    Timestamp::from_millisecond(now_unix_ms).map_or(true, |now| {
        now.to_zoned(zone.clone()).hour() < QUIET_UNTIL_HOUR
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/features/unasked/decide_tests.rs"]
mod tests;
