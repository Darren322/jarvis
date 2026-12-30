//! "Hey Jarvis": sound in, "he said the name" out.
//!
//! The models run on a thread of their own, one frame at a time and in order.
//! Feeding it never waits. Sound that was lost, or a pause, starts a new
//! generation: whatever was heard before it, queued, half scored or not yet
//! taken, no longer counts.

use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
};

use thiserror::Error;
use tokio::{
    sync::{oneshot, watch},
    task::{JoinError, spawn_blocking},
};
use tract_onnx::prelude::TractError;

use self::{
    frames::{Frame, Frames},
    models::Models,
    rule::WakeRule,
};
use crate::features::listening::AudioChunk;

mod call;
mod frames;
mod models;
mod rule;
mod service;

pub(crate) use call::{CallRecording, Came, NextStep};
pub(crate) use service::{
    Answer, CallService, Calls, NameHeard, SwitchHandle, Switched, WakeWordStatus, calls,
};

#[cfg(test)]
#[path = "../../../tests/unit/features/wake_word/pretend.rs"]
pub(crate) mod pretend;

/// Chunks that may wait to be scored: 32 recorder reads, up to 4 s of sound.
const QUEUED_CHUNKS: usize = 32;

#[derive(Debug, Error)]
pub(crate) enum WakeWordError {
    #[error("could not load the wake word model {}", path.display())]
    Load {
        path: PathBuf,
        #[source]
        source: TractError,
    },
    #[error("loading the wake word models did not finish")]
    Loading(#[source] JoinError),
    #[error("could not run the wake word model {model}")]
    Run {
        model: &'static str,
        #[source]
        source: TractError,
    },
    #[error("the wake word model {model} answered with {values} values, which is the wrong number")]
    Unusable { model: &'static str, values: usize },
    #[error("could not start the wake word thread")]
    Thread(#[source] io::Error),
    #[error("the wake word detector stopped")]
    Stopped,
}

/// The models as the thread uses them; tests put a fake in their place.
trait ScoreFrames: Send + 'static {
    /// How much this frame, after those before it, sounds like the name.
    fn score(&mut self, frame: &Frame) -> Result<f32, WakeWordError>;
    /// Forgets the frames before.
    fn reset(&mut self);
}

/// What hears the name in the sound: `WakeWord`, or a scripted one in tests.
pub(crate) trait Detector {
    /// Hands over the next chunk of sound without waiting. If the detector is
    /// too far behind to take it, the sound is lost and it begins afresh.
    fn feed(&self, chunk: AudioChunk);

    /// Forgets everything heard so far, a wake not yet taken included. For
    /// sound that was lost and for after a pause.
    fn begin_afresh(&self);

    /// Waits for the name and gives its score. An error means no wake will ever
    /// come; the cause is given once, then `Stopped`.
    ///
    /// Safe to drop in `select!`: a wake is taken only as this returns.
    async fn wake(&mut self) -> Result<f32, WakeWordError>;
}

struct Sound {
    generation: u64,
    chunk: AudioChunk,
}

/// A running detector. Dropping it ends its thread, without waiting for it.
pub(crate) struct WakeWord {
    sound: mpsc::SyncSender<Sound>,
    /// Only this handle writes it.
    generation: Arc<AtomicU64>,
    /// The generation and score of the latest wake.
    wakes: watch::Receiver<Option<(u64, f32)>>,
    /// Why the thread gave up, if it did.
    failure: oneshot::Receiver<WakeWordError>,
}

impl WakeWord {
    /// Loads the three model files in `dir` and starts listening to what is fed.
    pub(crate) async fn load(dir: &Path) -> Result<Self, WakeWordError> {
        let dir = dir.to_owned();
        let models = spawn_blocking(move || Models::load(&dir))
            .await
            .map_err(WakeWordError::Loading)??;
        Self::start(models)
    }

    fn start(models: impl ScoreFrames) -> Result<Self, WakeWordError> {
        let (sound, queue) = mpsc::sync_channel(QUEUED_CHUNKS);
        let (woke, wakes) = watch::channel(None);
        let (failed, failure) = oneshot::channel();
        let generation = Arc::new(AtomicU64::new(0));
        let current = Arc::clone(&generation);
        thread::Builder::new()
            .name("wake-word".to_owned())
            .spawn(move || {
                if let Err(error) = listen(models, queue, &current, &woke) {
                    // A receiver that is gone means nobody is listening any more.
                    let _ = failed.send(error);
                }
                // `woke` goes after the error is sent, so `wake` finds it.
            })
            .map_err(WakeWordError::Thread)?;
        Ok(Self {
            sound,
            generation,
            wakes,
            failure,
        })
    }
}

impl Detector for WakeWord {
    fn feed(&self, chunk: AudioChunk) {
        let sound = Sound {
            generation: self.generation.load(Ordering::Relaxed),
            chunk,
        };
        match self.sound.try_send(sound) {
            Err(mpsc::TrySendError::Full(_)) => self.begin_afresh(),
            // A thread that is gone is reported by `wake`.
            Ok(()) | Err(mpsc::TrySendError::Disconnected(_)) => {}
        }
    }

    fn begin_afresh(&self) {
        // Relaxed: the number guards no other data, and the queue orders the
        // thread's read after this write for all sound fed after it.
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    async fn wake(&mut self) -> Result<f32, WakeWordError> {
        while self.wakes.changed().await.is_ok() {
            let current = self.generation.load(Ordering::Relaxed);
            if let Some((generation, score)) = *self.wakes.borrow_and_update()
                && generation == current
            {
                return Ok(score);
            }
        }
        Err(self.failure.try_recv().unwrap_or(WakeWordError::Stopped))
    }
}

/// The thread's work, until the handle is dropped or the models fail.
fn listen(
    mut models: impl ScoreFrames,
    queue: mpsc::Receiver<Sound>,
    current: &AtomicU64,
    woke: &watch::Sender<Option<(u64, f32)>>,
) -> Result<(), WakeWordError> {
    let mut generation = 0;
    let mut frames = Frames::default();
    let mut rule = WakeRule::default();
    for sound in queue {
        if sound.generation != generation {
            generation = sound.generation;
            frames.clear();
            rule = WakeRule::default();
            models.reset();
        }
        for frame in frames.push(&sound.chunk) {
            // Sound from before a `begin_afresh` is not worth scoring.
            if sound.generation != current.load(Ordering::Relaxed) {
                break;
            }
            let score = models.score(&frame)?;
            if rule.hear(score) {
                woke.send_replace(Some((generation, score)));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../../tests/unit/features/wake_word/wake_word_tests.rs"]
mod tests;
