//! How a call goes on after the name: in one breath, in two, or not at all.
//!
//! A call takes one recording, or two. The first has the name in it, and the
//! question too when both came in one breath. The second follows the listening
//! sound.

use std::time::Duration;

use crate::features::control::{after_the_name, from_the_name};

/// How far back the recording with the name begins, so that a question said in
/// one breath with it is whole.
const NAME_PAST: Duration = Duration::from_secs(2);
/// How long after the wake the name may still be ending. Of five voices saying
/// only the name, two went on long enough to count as a question (2026-12-30); in
/// one breath the question goes on well past this.
const NAME_TAIL: Duration = Duration::from_millis(300);
/// In one breath, speech goes on or starts this soon after the wake.
const ONE_BREATH_WINDOW: Duration = Duration::from_millis(700);
/// How long after the listening sound the question may take to start.
const QUESTION_WINDOW: Duration = Duration::from_secs(5);

/// One of the two recordings of a call.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CallRecording {
    /// Begun at the wake, `NAME_PAST` back.
    WithTheName,
    /// Begun after the listening sound.
    Question,
}

/// What one recording of a call came to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Came<'a> {
    /// No speech started in time, so it was dropped without being transcribed.
    NoSpeech,
    Transcript(&'a str),
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum NextStep<'a> {
    /// Handle this as what was said. The name is taken off, and what was said
    /// before it.
    Send(&'a str),
    /// Sound the listening cue and record the question.
    AskForTheQuestion,
    /// Back to rest without a word.
    Rest,
}

impl CallRecording {
    pub(crate) const fn past(self) -> Duration {
        match self {
            Self::WithTheName => NAME_PAST,
            Self::Question => Duration::ZERO,
        }
    }

    /// How long the end of the name may still be heard, where it can be.
    pub(crate) const fn name_tail(self) -> Option<Duration> {
        match self {
            Self::WithTheName => Some(NAME_TAIL),
            Self::Question => None,
        }
    }

    /// Speech must start within this much sound from now, the past not counted.
    pub(crate) const fn speech_starts_within(self) -> Duration {
        match self {
            Self::WithTheName => ONE_BREATH_WINDOW,
            Self::Question => QUESTION_WINDOW,
        }
    }

    pub(crate) fn then(self, came: Came<'_>) -> NextStep<'_> {
        match (self, came) {
            (Self::WithTheName, Came::NoSpeech) => NextStep::AskForTheQuestion,
            // Without the name in it, the detector was wrong, and what was said is
            // nobody's business (W4).
            (Self::WithTheName, Came::Transcript(transcript)) => from_the_name(transcript)
                .map_or(NextStep::Rest, |called| {
                    after_the_name(called).map_or(NextStep::AskForTheQuestion, NextStep::Send)
                }),
            (Self::Question, Came::NoSpeech) => NextStep::Rest,
            (Self::Question, Came::Transcript(transcript)) => {
                after_the_name(transcript).map_or(NextStep::Rest, NextStep::Send)
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/wake_word/call_tests.rs"]
mod tests;
