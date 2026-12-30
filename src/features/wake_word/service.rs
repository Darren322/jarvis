//! The one unit between the open microphone and the loop that answers: it keeps
//! the microphone open, feeds the detector and hands on the calls.
//!
//! `CallService` runs beside the loop, and `Calls` is what the loop waits on.
//! The feeding is the service's own future, so it goes on whatever the loop is
//! awaiting. The detector is fed only while the loop waits in `Calls::next`, and
//! begins afresh each time it starts to.

use std::{convert::Infallible, fmt, future::pending};

use tokio::sync::{oneshot, watch};

use super::{Detector, WakeWordError};
use crate::error_chain::error_chain;
use crate::features::listening::{Listener, Observer, Sound};

/// The wait the loop is in, numbered so that a call from an earlier one is
/// known as such; `None` while it is busy.
type Wait = Option<u64>;
/// A call: the wait it came in, and its score.
type Call = Option<(u64, f32)>;

/// A call, to be logged as it is (W4: false wakes are counted from the log):
/// it says the score and nothing of what was said.
#[derive(Debug)]
pub(crate) struct NameHeard(f32);

impl fmt::Display for NameHeard {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Heard the name, score {:.3}.", self.0)
    }
}

/// The loop's side: the calls, when there can be any.
pub(crate) struct Calls(Option<Waiting>);

struct Waiting {
    wait: watch::Sender<Wait>,
    calls: watch::Receiver<Call>,
    waits: u64,
}

/// The side that runs beside the loop.
pub(crate) struct CallService {
    wait: watch::Receiver<Wait>,
    calls: watch::Sender<Call>,
}

/// The two sides. Run the service, or no call comes.
pub(crate) fn calls() -> (Calls, CallService) {
    let (wait, waiting) = watch::channel(None);
    let (called, calls) = watch::channel(None);
    (
        Calls(Some(Waiting {
            wait,
            calls,
            waits: 0,
        })),
        CallService {
            wait: waiting,
            calls: called,
        },
    )
}

/// Ends the wait on drop, so that the detector is fed no more.
struct EndOfWait<'a>(&'a watch::Sender<Wait>);

impl Drop for EndOfWait<'_> {
    fn drop(&mut self) {
        self.0.send_replace(None);
    }
}

impl Calls {
    /// No wake word: `next` never completes.
    pub(crate) fn none() -> Self {
        Self(None)
    }

    /// Completes when the name is said, counting only sound heard from now on.
    ///
    /// Never completes without a wake word, or once it has stopped working. Safe
    /// to drop in `select!`: a call is taken only as this returns, and one that
    /// arrives after the drop is not given to a later wait.
    pub(crate) async fn next(&mut self) -> NameHeard {
        let Some(waiting) = self.0.as_mut() else {
            return pending().await;
        };
        waiting.waits += 1;
        let this = waiting.waits;
        waiting.wait.send_replace(Some(this));
        let _end = EndOfWait(&waiting.wait);
        while waiting.calls.changed().await.is_ok() {
            if let Some((wait, score)) = *waiting.calls.borrow_and_update()
                && wait == this
            {
                return NameHeard(score);
            }
        }
        pending().await
    }
}

impl CallService {
    /// Loads the detector, then keeps the microphone open and feeds it until the
    /// loop is gone. Returns early, with one warning and the microphone closed,
    /// if the detector cannot be loaded or stops working (W8).
    ///
    /// Safe to drop at any `.await`: dropping it kills the recorder.
    pub(crate) async fn run<D: Detector>(
        self,
        detector: impl Future<Output = Result<D, WakeWordError>>,
        listener: &Listener,
    ) {
        let detector = match detector.await {
            Ok(detector) => detector,
            Err(error) => {
                eprintln!("Warning: \"Hey Jarvis\" is off: {}", error_chain(&error));
                return;
            }
        };
        // Before the microphone opens, so that nothing is missed.
        let sound = listener.observe();
        let (close, closed) = oneshot::channel::<Infallible>();
        let keep_open = listener.keep_open(async {
            // Nothing is ever sent: it resolves when `close` is dropped.
            let _ = closed.await;
        });
        let feed = async {
            if let Err(error) = self.feed(detector, sound).await {
                eprintln!(
                    "Warning: \"Hey Jarvis\" stopped working: {}",
                    error_chain(&error)
                );
            }
            drop(close);
        };
        tokio::join!(keep_open, feed);
    }

    /// Passes the sound on while the loop waits, and the calls back.
    async fn feed(
        mut self,
        mut detector: impl Detector,
        mut sound: Observer,
    ) -> Result<(), WakeWordError> {
        let mut wait = None;
        loop {
            // Sound first: what was heard while the loop was busy is read, and
            // thrown away, before a new wait is noticed.
            tokio::select! {
                biased;
                heard = sound.next() => match heard {
                    Some(Sound::Chunk(chunk)) => {
                        if wait.is_some() {
                            detector.feed(chunk);
                        }
                    }
                    Some(Sound::Lost) => detector.begin_afresh(),
                    None => return Ok(()),
                },
                changed = self.wait.changed() => {
                    if changed.is_err() {
                        return Ok(());
                    }
                    wait = *self.wait.borrow_and_update();
                    if wait.is_some() {
                        detector.begin_afresh();
                    }
                }
                woke = detector.wake(), if wait.is_some() => {
                    let score = woke?;
                    if let Some(wait) = wait {
                        self.calls.send_replace(Some((wait, score)));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/wake_word/service_tests.rs"]
mod tests;
