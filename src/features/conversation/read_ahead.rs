//! Which conversations the model server has read and saved, so that going back to one
//! is fast (sessions 09). It saves to a few fixed names, so nothing piles up there, and
//! what was said in a deleted conversation is written over.

use crate::features::assistant::{CacheWarmup, SavedPrompt};
use crate::storage::SessionId;

/// How many of the last conversations are read ahead. Reading a full one takes the
/// model server about 20 s, and all of them are read again when a fact changes.
pub(super) const READ_AHEAD: usize = 5;

/// What to read next, and where to save it.
#[derive(Debug)]
pub(crate) struct ReadAhead {
    pub(crate) warmup: CacheWarmup,
    pub(crate) saving: Saving,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Saving {
    pub(crate) save_as: SavedPrompt,
    holds: Holds,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Holds {
    /// Whatever was saved there before Jarvis started.
    #[default]
    Unknown,
    /// How every request begins, by its fingerprint, and no conversation.
    Start(u64),
    Conversation {
        id: SessionId,
        fingerprint: u64,
    },
}

#[derive(Debug, Default)]
pub(super) struct SavedPrompts {
    start: Holds,
    places: [Holds; READ_AHEAD],
}

impl SavedPrompts {
    /// Where `id` is saved as `fingerprint`, if it is.
    pub(super) fn find(&self, id: SessionId, fingerprint: u64) -> Option<SavedPrompt> {
        let place = self
            .places
            .iter()
            .position(|holds| *holds == Holds::Conversation { id, fingerprint })?;
        Some(SavedPrompt::Conversation(place))
    }

    /// The first thing not saved as it is now: the start, then `latest` with the newest
    /// first, then the places left over, which must not keep an old conversation.
    pub(super) fn next(
        &self,
        start: (CacheWarmup, u64),
        latest: Vec<(SessionId, CacheWarmup, u64)>,
    ) -> Option<ReadAhead> {
        let (start, start_is) = start;
        let start_is = Holds::Start(start_is);
        if self.start != start_is {
            return Some(ReadAhead {
                warmup: start,
                saving: Saving {
                    save_as: SavedPrompt::Start,
                    holds: start_is,
                },
            });
        }
        let is_latest = |holds: &Holds| {
            matches!(holds, Holds::Conversation { id, .. }
                if latest.iter().any(|(latest, ..)| latest == id))
        };
        let left_over = self.places.iter().position(|holds| !is_latest(holds));
        let missing = latest
            .iter()
            .position(|(id, _, fingerprint)| self.find(*id, *fingerprint).is_none());
        if let Some(missing) = missing {
            let (id, warmup, fingerprint) = latest.into_iter().nth(missing)?;
            // An older saving of the same one is written over.
            let place = self
                .places
                .iter()
                .position(
                    |holds| matches!(holds, Holds::Conversation { id: held, .. } if *held == id),
                )
                .or(left_over)?;
            return Some(ReadAhead {
                warmup,
                saving: Saving {
                    save_as: SavedPrompt::Conversation(place),
                    holds: Holds::Conversation { id, fingerprint },
                },
            });
        }
        let place = self
            .places
            .iter()
            .position(|holds| !is_latest(holds) && !matches!(holds, Holds::Start(_)))?;
        Some(ReadAhead {
            warmup: start,
            saving: Saving {
                save_as: SavedPrompt::Conversation(place),
                holds: start_is,
            },
        })
    }

    pub(super) fn saved(&mut self, Saving { save_as, holds }: Saving) {
        match save_as {
            SavedPrompt::Start => self.start = holds,
            SavedPrompt::Conversation(place) => {
                if let Some(place) = self.places.get_mut(place) {
                    *place = holds;
                }
            }
        }
    }

    pub(super) fn is_start_saved(&self) -> bool {
        self.start != Holds::Unknown
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/conversation/read_ahead_tests.rs"]
mod tests;
