//! From one score per frame to "he said the name".

/// A score at or above this is the name. Held until the evening with the TV
/// (wake-word 01) settles it.
const WAKE_THRESHOLD: f32 = 0.5;
/// After a wake, only scores under this count towards being ready again.
const LOW_SCORE: f32 = 0.1;
/// Frames of low scores in a row before the name can wake again: 12 frames of
/// 80 ms, so about a second. One call scores high for several frames.
const REARM_LOW_FRAMES: u32 = 12;

/// Turns the scores of one unbroken stretch of sound into wakes.
#[derive(Debug, Default)]
pub(super) enum WakeRule {
    /// The next high score wakes.
    #[default]
    Ready,
    /// Woken by this call already; `low_frames` low scores in a row since.
    Woken { low_frames: u32 },
}

impl WakeRule {
    /// Takes the next frame's score; `true` when this frame is a new wake.
    pub(super) fn hear(&mut self, score: f32) -> bool {
        match *self {
            Self::Ready if score >= WAKE_THRESHOLD => {
                *self = Self::Woken { low_frames: 0 };
                true
            }
            Self::Ready => false,
            Self::Woken { low_frames } => {
                let low_frames = if score < LOW_SCORE { low_frames + 1 } else { 0 };
                *self = if low_frames == REARM_LOW_FRAMES {
                    Self::Ready
                } else {
                    Self::Woken { low_frames }
                };
                false
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/wake_word/rule_tests.rs"]
mod tests;
