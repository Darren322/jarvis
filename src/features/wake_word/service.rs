//! The one unit between the open microphone and the loop that answers: it owns
//! whether Jarvis listens for his name, keeps the microphone open while he
//! does, feeds the detector and hands on the calls.
//!
//! `CallService` runs beside the loop for as long as the loop does, and `Calls`
//! is what the loop waits on. The feeding is the service's own future, so it
//! goes on whatever the loop is awaiting. The detector is fed only while the
//! loop waits in `Calls::next`, and begins afresh each time it starts to.
//!
//! What is wanted (`WakeWordSwitch`) is changed only here, by a request from
//! the screen or the loop. What is so (`WakeWordStatus`) is published on one
//! watch, and published again in answer to every request. Off means that no
//! recorder runs and that the detector, with what it had heard, is dropped.

use std::{convert::Infallible, fmt, future::pending, pin::pin, time::Duration};

use tokio::{
    sync::{broadcast, mpsc, oneshot, watch},
    time::{Instant, sleep, timeout},
};

use super::{Detector, WakeWordError};
use crate::error_chain::error_chain;
use crate::features::listening::{AudioChunk, Listener, Observer, Sound};
use crate::storage::{WakeWordRepository, WakeWordSwitch};

/// How long the opened microphone may take to give its first sound before the
/// status is `Failed`. It stays being tried, and is `On` once sound comes.
const FIRST_SOUND_WAIT: Duration = Duration::from_secs(3);
/// How long the loop waits for the answer to a switch: the load of the
/// detector and `FIRST_SOUND_WAIT`, with room to spare.
const SWITCH_ANSWER_WAIT: Duration = Duration::from_secs(10);
/// Requests that may wait for the service; a person makes them one at a time.
const QUEUED_REQUESTS: usize = 4;

/// Where the loop is, as far as the service needs to know.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AtTheLoop {
    /// Not listening for anything.
    Busy,
    /// Waiting for a call, in the wait of this number, so that a call from an
    /// earlier one is known as such.
    Waiting(u64),
    /// Recording, perhaps from the open microphone, which therefore stays open.
    Recording,
}

/// A call: the wait it came in, and its score.
type Call = Option<(u64, f32)>;

/// Whether Jarvis listens for his name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WakeWordStatus {
    /// The microphone is open, has given sound, and the detector runs.
    On,
    /// Switched off: the microphone is closed.
    Off,
    /// Wanted on, but the detector or the recorder does not work.
    Failed,
}

/// What the service said to a request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Answer {
    /// The status when the request arrived; `None` before the first one.
    pub(crate) was: Option<WakeWordStatus>,
    pub(crate) now: WakeWordStatus,
}

/// What a switch asked by the loop came to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Switched {
    /// Nothing listens for the name in this session.
    NotSetUp,
    /// No answer within `SWITCH_ANSWER_WAIT`. It may still take effect.
    NoAnswer,
    Answered(Answer),
}

struct Request {
    wanted: WakeWordSwitch,
    /// The loop waits for the answer; the screen reads the status instead.
    reply: Option<oneshot::Sender<Answer>>,
}

/// How the screen and the loop ask the service, and read what is so.
#[derive(Clone)]
pub(crate) struct SwitchHandle {
    requests: mpsc::Sender<Request>,
    status: watch::Receiver<Option<WakeWordStatus>>,
}

impl SwitchHandle {
    /// Asks without waiting for the answer, which the status carries. Waits
    /// only for room in the queue.
    pub(crate) async fn ask(&self, wanted: WakeWordSwitch) {
        // A service that is gone has nothing to switch.
        let _ = self
            .requests
            .send(Request {
                wanted,
                reply: None,
            })
            .await;
    }

    /// `None` until the first status is known. A change is marked for every
    /// request answered, even when the status is the same.
    pub(crate) fn status(&self) -> watch::Receiver<Option<WakeWordStatus>> {
        self.status.clone()
    }

    async fn set(&self, wanted: WakeWordSwitch) -> Option<Answer> {
        let (reply, answer) = oneshot::channel();
        let request = Request {
            wanted,
            reply: Some(reply),
        };
        self.requests.send(request).await.ok()?;
        answer.await.ok()
    }
}

/// While this lives the loop may be recording from the open microphone, so a
/// switch to off closes it only once this is dropped.
#[derive(Debug)]
#[must_use = "the microphone is held only while this lives"]
pub(crate) struct MicrophoneHold(watch::Sender<AtTheLoop>);

impl MicrophoneHold {
    fn take(at: &watch::Sender<AtTheLoop>) -> Self {
        at.send_replace(AtTheLoop::Recording);
        Self(at.clone())
    }
}

impl Drop for MicrophoneHold {
    fn drop(&mut self) {
        self.0.send_if_modified(|at| {
            let was_held = *at == AtTheLoop::Recording;
            if was_held {
                *at = AtTheLoop::Busy;
            }
            was_held
        });
    }
}

/// A call, to be logged as it is (W4: false wakes are counted from the log):
/// it says the score and nothing of what was said. It holds the microphone, so
/// keep it until the call's recordings are done.
#[derive(Debug)]
pub(crate) struct NameHeard {
    score: f32,
    _microphone: MicrophoneHold,
}

impl fmt::Display for NameHeard {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Heard the name, score {:.3}.", self.score)
    }
}

/// The loop's side: the calls and the switch, when there can be any.
pub(crate) struct Calls(Option<Waiting>);

struct Waiting {
    at: watch::Sender<AtTheLoop>,
    calls: watch::Receiver<Call>,
    waits: u64,
    switch: SwitchHandle,
}

/// The side that runs beside the loop.
pub(crate) struct CallService {
    at: watch::Receiver<AtTheLoop>,
    calls: watch::Sender<Call>,
    desk: Desk,
    first_sound_wait: Duration,
}

/// The two sides. Run the service, or no call and no answer comes.
pub(crate) fn calls() -> (Calls, CallService) {
    let (at, at_the_loop) = watch::channel(AtTheLoop::Busy);
    let (called, calls) = watch::channel(None);
    let (request, requests) = mpsc::channel(QUEUED_REQUESTS);
    let (published, status) = watch::channel(None);
    (
        Calls(Some(Waiting {
            at,
            calls,
            waits: 0,
            switch: SwitchHandle {
                requests: request,
                status,
            },
        })),
        CallService {
            at: at_the_loop,
            calls: called,
            desk: Desk {
                requests,
                status: published,
                unanswered: Vec::new(),
                wanted: WakeWordSwitch::On,
                repository: None,
            },
            first_sound_wait: FIRST_SOUND_WAIT,
        },
    )
}

/// Ends the wait of this number on drop, unless a call was taken in it.
struct EndOfWait<'a>(&'a watch::Sender<AtTheLoop>, u64);

impl Drop for EndOfWait<'_> {
    fn drop(&mut self) {
        let this = AtTheLoop::Waiting(self.1);
        self.0.send_if_modified(|at| {
            let is_waiting = *at == this;
            if is_waiting {
                *at = AtTheLoop::Busy;
            }
            is_waiting
        });
    }
}

impl Calls {
    /// No wake word: `next` never completes, and there is nothing to switch.
    pub(crate) fn none() -> Self {
        Self(None)
    }

    /// Completes when the name is said, counting only sound heard from now on.
    ///
    /// Never completes without a wake word, or while it is off or does not
    /// work. Safe to drop in `select!`: a call is taken only as this returns,
    /// and one that arrives after the drop is not given to a later wait.
    pub(crate) async fn next(&mut self) -> NameHeard {
        let Some(waiting) = self.0.as_mut() else {
            return pending().await;
        };
        waiting.waits += 1;
        let this = waiting.waits;
        waiting.at.send_replace(AtTheLoop::Waiting(this));
        let _end = EndOfWait(&waiting.at, this);
        while waiting.calls.changed().await.is_ok() {
            if let Some((wait, score)) = *waiting.calls.borrow_and_update()
                && wait == this
            {
                return NameHeard {
                    score,
                    _microphone: MicrophoneHold::take(&waiting.at),
                };
            }
        }
        pending().await
    }

    /// Keeps the microphone open, if it is, while a recording that was not
    /// started by a call is under way. `None` without a wake word.
    pub(crate) fn hold_the_microphone(&self) -> Option<MicrophoneHold> {
        self.0
            .as_ref()
            .map(|waiting| MicrophoneHold::take(&waiting.at))
    }

    /// Switches listening for the name and waits for what came of it. Never
    /// call it while holding the microphone: off is answered only once the
    /// microphone is closed.
    ///
    /// Safe to drop at any `.await`: a request once sent still takes effect.
    pub(crate) async fn switch(&self, wanted: WakeWordSwitch) -> Switched {
        let Some(waiting) = &self.0 else {
            return Switched::NotSetUp;
        };
        match timeout(SWITCH_ANSWER_WAIT, waiting.switch.set(wanted)).await {
            Ok(Some(answer)) => Switched::Answered(answer),
            Ok(None) | Err(_) => Switched::NoAnswer,
        }
    }

    /// For the screen; `None` without a wake word.
    pub(crate) fn switch_handle(&self) -> Option<SwitchHandle> {
        self.0.as_ref().map(|waiting| waiting.switch.clone())
    }
}

/// The requests, what they asked for, and the answers owed.
struct Desk {
    requests: mpsc::Receiver<Request>,
    status: watch::Sender<Option<WakeWordStatus>>,
    /// Those of the loop, with the status each arrived at.
    unanswered: Vec<(Option<WakeWordStatus>, oneshot::Sender<Answer>)>,
    wanted: WakeWordSwitch,
    repository: Option<WakeWordRepository>,
}

impl Desk {
    /// Reads what was chosen last. If that cannot be known he stays off: a
    /// microphone must not open that Darren may have closed.
    async fn recall(
        &mut self,
        repository: Option<WakeWordRepository>,
        warn: &mut impl FnMut(String),
    ) {
        self.wanted = match &repository {
            Some(repository) => repository.stored().await.unwrap_or_else(|error| {
                warn(format!(
                    "Warning: \"Hey Jarvis\" is off until switched on: whether it was on could not be read: {}",
                    error_chain(&error)
                ));
                WakeWordSwitch::Off
            }),
            None => {
                warn(
                    "Warning: \"Hey Jarvis\" is off until switched on: there is no archive to say whether it was on"
                        .to_owned(),
                );
                WakeWordSwitch::Off
            }
        };
        self.repository = repository;
    }

    /// Takes a request: stored first, then in effect. Do not race it: a drop
    /// while it stores would lose the request.
    async fn take(&mut self, request: Request, warn: &mut impl FnMut(String)) {
        if let Some(reply) = request.reply {
            self.unanswered.push((*self.status.borrow(), reply));
        }
        self.wanted = request.wanted;
        let stored = match &self.repository {
            Some(repository) => repository
                .store(request.wanted)
                .await
                .map_err(|error| error_chain(&error)),
            None => Err("there is no archive".to_owned()),
        };
        if let Err(cause) = stored {
            warn(format!(
                "Warning: whether to listen for the name could not be saved, so a restart forgets it: {cause}"
            ));
        }
    }

    /// Says what is so, to the screens and to whoever asked.
    fn publish(&mut self, now: WakeWordStatus) {
        self.status.send_replace(Some(now));
        for (was, reply) in self.unanswered.drain(..) {
            // A loop that stopped waiting has nothing to be told.
            let _ = reply.send(Answer { was, now });
        }
    }
}

/// What the open microphone has shown of itself.
enum Kept {
    /// Started, with no sound yet. The sound of any recording is watched
    /// meanwhile, as one with its own recorder has the microphone for a while.
    /// Only here: a receiver nobody reads would keep that sound in memory.
    Opening(broadcast::Receiver<AudioChunk>),
    /// It gives sound.
    Open,
    /// The recorder ended or gives nothing; the owner tries it again.
    Down,
}

/// How one time of listening ended.
enum Ended {
    SwitchedOff,
    /// Asked on while the recorder was down: load and open once more, now.
    Again,
    Failed(WakeWordError),
    LoopGone,
}

impl CallService {
    /// Listens for the name whenever that is wanted, until the loop is gone.
    /// What is wanted is read from `repository` at the start and kept there.
    ///
    /// `load` makes a detector each time listening starts. One that cannot be
    /// loaded or stops working is one warning, with the microphone closed, and
    /// the status is `Failed` until it is switched again (W8).
    ///
    /// Safe to drop at any `.await`: dropping it kills the recorder.
    pub(crate) async fn run<D: Detector>(
        mut self,
        mut load: impl AsyncFnMut() -> Result<D, WakeWordError>,
        listener: &Listener,
        repository: Option<WakeWordRepository>,
        mut warn: impl FnMut(String),
    ) {
        self.desk.recall(repository, &mut warn).await;
        loop {
            match self.desk.wanted {
                WakeWordSwitch::Off => self.desk.publish(WakeWordStatus::Off),
                WakeWordSwitch::On => match self.listen(&mut load, listener, &mut warn).await {
                    Ended::SwitchedOff | Ended::Again => continue,
                    Ended::Failed(error) => {
                        warn(format!(
                            "Warning: \"Hey Jarvis\" is not working: {}",
                            error_chain(&error)
                        ));
                        self.desk.publish(WakeWordStatus::Failed);
                    }
                    Ended::LoopGone => return,
                },
            }
            // Off or failed: nothing to do until somebody asks.
            let request = loop {
                tokio::select! {
                    biased;
                    request = self.desk.requests.recv() => break request,
                    changed = self.at.changed() => {
                        if changed.is_err() {
                            return;
                        }
                    }
                }
            };
            let Some(request) = request else {
                return;
            };
            self.desk.take(request, &mut warn).await;
        }
    }

    /// Loads a detector, then keeps the microphone open and feeds it. The
    /// recorder is gone when this returns.
    async fn listen<D: Detector>(
        &mut self,
        load: &mut impl AsyncFnMut() -> Result<D, WakeWordError>,
        listener: &Listener,
        warn: &mut impl FnMut(String),
    ) -> Ended {
        let loaded = {
            let mut loading = pin!(load());
            loop {
                tokio::select! {
                    biased;
                    request = self.desk.requests.recv() => {
                        let Some(request) = request else {
                            return Ended::LoopGone;
                        };
                        self.desk.take(request, warn).await;
                        if self.desk.wanted == WakeWordSwitch::Off {
                            return Ended::SwitchedOff;
                        }
                    }
                    loaded = &mut loading => break loaded,
                }
            }
        };
        let detector = match loaded {
            Ok(detector) => detector,
            Err(error) => return Ended::Failed(error),
        };
        // Before the microphone opens, so that nothing is missed.
        let sound = listener.observe();
        let (close, closed) = oneshot::channel::<Infallible>();
        let keep_open = listener.keep_open(async {
            // Nothing is ever sent: it resolves when `close` is dropped.
            let _ = closed.await;
        });
        let feed = async {
            let ended = self.feed(detector, sound, listener, warn).await;
            drop(close);
            ended
        };
        tokio::join!(keep_open, feed).1
    }

    /// Passes the sound on while the loop waits, and the calls back, and says
    /// how the microphone does, until there is a reason to close it.
    async fn feed(
        &mut self,
        mut detector: impl Detector,
        mut sound: Observer,
        listener: &Listener,
        warn: &mut impl FnMut(String),
    ) -> Ended {
        // The loop may be waiting already, and then says nothing more.
        let mut at = *self.at.borrow_and_update();
        if let AtTheLoop::Waiting(_) = at {
            detector.begin_afresh();
        }
        let mut kept = Kept::Opening(listener.tap());
        // The wait a call was last sent for.
        let mut called = None;
        let mut first_sound = pin!(sleep(self.first_sound_wait));
        loop {
            let is_off = self.desk.wanted == WakeWordSwitch::Off;
            if is_off && !self.is_recorded_from(listener, called) {
                return Ended::SwitchedOff;
            }
            let is_listening = !is_off && matches!(at, AtTheLoop::Waiting(_));
            // Sound before the loop's state: what was heard while the loop was
            // busy is read, and thrown away, before a new wait is noticed.
            tokio::select! {
                biased;
                request = self.desk.requests.recv() => {
                    let Some(request) = request else {
                        return Ended::LoopGone;
                    };
                    self.desk.take(request, warn).await;
                    if self.desk.wanted == WakeWordSwitch::On {
                        match kept {
                            Kept::Open => self.desk.publish(WakeWordStatus::On),
                            Kept::Down => return Ended::Again,
                            Kept::Opening(_) => {}
                        }
                    }
                }
                heard = sound.next() => match heard {
                    Some(Sound::Chunk(chunk)) => {
                        if !matches!(kept, Kept::Open) && !is_off {
                            kept = Kept::Open;
                            self.desk.publish(WakeWordStatus::On);
                        }
                        if is_listening {
                            detector.feed(chunk);
                        }
                    }
                    Some(Sound::Lost) => {
                        detector.begin_afresh();
                        // Open still: only this reader fell behind.
                        if !listener.is_open() && !is_off {
                            kept = Kept::Down;
                            self.desk.publish(WakeWordStatus::Failed);
                        }
                    }
                    None => return Ended::LoopGone,
                },
                changed = self.at.changed() => {
                    if changed.is_err() {
                        return Ended::LoopGone;
                    }
                    at = *self.at.borrow_and_update();
                    if let AtTheLoop::Waiting(_) = at {
                        detector.begin_afresh();
                    }
                }
                woke = detector.wake(), if is_listening => {
                    let score = match woke {
                        Ok(score) => score,
                        Err(error) => return Ended::Failed(error),
                    };
                    if let AtTheLoop::Waiting(wait) = at {
                        called = Some(wait);
                        self.calls.send_replace(Some((wait, score)));
                    }
                }
                () = &mut first_sound, if matches!(kept, Kept::Opening(_)) && !is_off => {
                    match &mut kept {
                        Kept::Opening(recorded) if !recorded.is_empty() => {
                            // From here on only: what was watched is let go.
                            *recorded = recorded.resubscribe();
                            first_sound.as_mut().reset(Instant::now() + self.first_sound_wait);
                        }
                        Kept::Opening(_) | Kept::Open | Kept::Down => {
                            kept = Kept::Down;
                            self.desk.publish(WakeWordStatus::Failed);
                        }
                    }
                }
            }
        }
    }

    /// Whether the loop is recording from the open microphone, or is about to
    /// take a call that was sent to it.
    fn is_recorded_from(&self, listener: &Listener, called: Option<u64>) -> bool {
        listener.is_open()
            && match *self.at.borrow() {
                AtTheLoop::Recording => true,
                AtTheLoop::Waiting(wait) => called == Some(wait),
                AtTheLoop::Busy => false,
            }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/wake_word/service_tests.rs"]
mod tests;
