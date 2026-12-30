//! Sound as it arrives, cut into the frames the models take.

/// One frame: 80 ms of 16 kHz sound.
pub(super) const FRAME_SAMPLES: usize = 1280;

pub(super) type Frame = [i16; FRAME_SAMPLES];

/// Cuts chunks of S16_LE sound into frames, holding what does not yet fill one.
#[derive(Debug, Default)]
pub(super) struct Frames {
    pending: Vec<i16>,
}

impl Frames {
    /// The frames this chunk completes, oldest first. A chunk holds whole
    /// samples (see `AudioChunk`).
    pub(super) fn push(&mut self, chunk: &[u8]) -> impl Iterator<Item = Frame> + '_ {
        let (samples, _) = chunk.as_chunks::<2>();
        self.pending
            .extend(samples.iter().map(|&sample| i16::from_le_bytes(sample)));
        std::iter::from_fn(|| {
            let frame = *self.pending.first_chunk::<FRAME_SAMPLES>()?;
            self.pending.drain(..FRAME_SAMPLES);
            Some(frame)
        })
    }

    /// Forgets the part of a frame held.
    pub(super) fn clear(&mut self) {
        self.pending.clear();
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/wake_word/frames_tests.rs"]
mod tests;
