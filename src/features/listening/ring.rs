//! The newest few seconds of sound, in memory only.

use std::collections::VecDeque;

use super::PAST_BYTES;

/// The newest `PAST_BYTES` of sound; older sound is overwritten. Holds whole
/// samples only, so every push must be a whole number of samples.
pub(super) struct RecentSound {
    bytes: VecDeque<u8>,
}

impl RecentSound {
    pub(super) fn new() -> Self {
        Self {
            bytes: VecDeque::with_capacity(PAST_BYTES),
        }
    }

    pub(super) fn push(&mut self, chunk: &[u8]) {
        let kept = &chunk[chunk.len().saturating_sub(PAST_BYTES)..];
        let overflow = (self.bytes.len() + kept.len()).saturating_sub(PAST_BYTES);
        self.bytes.drain(..overflow);
        self.bytes.extend(kept);
    }

    /// The newest `bytes` of sound, or all of it when there is less, cut to
    /// whole samples.
    pub(super) fn newest(&self, bytes: usize) -> Vec<u8> {
        let length = bytes.min(self.bytes.len()) & !1;
        self.bytes
            .range(self.bytes.len() - length..)
            .copied()
            .collect()
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/listening/ring_tests.rs"]
mod tests;
