//! The one owner of the microphone: the recorder runs all the time, the newest
//! seconds stay in memory, and a recording or an observer reads from it.
//!
//! One recorder at a time: `Microphone` says who has the device, and every
//! choice between the owner and a recording's own recorder is made in the same
//! step that changes it.

use std::{io, pin::Pin, pin::pin, process::ExitStatus, sync::Arc, time::Duration};

use tokio::{
    io::AsyncReadExt,
    process::{Child, ChildStdout},
    sync::{broadcast, watch},
    time::{sleep, timeout},
};

use super::{
    AudioChunk, CaptureError, MAX_RECORDING_BYTES, PAST_BYTES, READ_CHUNK_BYTES, RecentSound,
    Recorder,
};
use crate::error_chain::error_chain;

/// The pause before the recorder is started again after its first failure.
const FIRST_RESTART_PAUSE: Duration = Duration::from_millis(500);
/// The pause doubles with each failure up to this.
const LONGEST_RESTART_PAUSE: Duration = Duration::from_secs(30);
/// A run that gave this much sound worked, so the next failure starts again
/// from `FIRST_RESTART_PAUSE`: 2 s of PCM.
const HEALTHY_RUN_BYTES: usize = PAST_BYTES;
/// A running recorder that sends nothing for this long is killed and started
/// again, and so is one that closed its output and does not exit.
pub(super) const RECORDER_STALL_WAIT: Duration = Duration::from_secs(5);

/// Who has the microphone.
pub(super) enum Microphone {
    /// The owner's recorder does not run: there is no owner, it was stopped, or
    /// it waits to try again. A recording starts its own recorder;
    /// `own_recorders` counts those that run.
    Closed { own_recorders: usize },
    /// The owner's recorder runs. Recordings read from it.
    Open {
        recent: RecentSound,
        /// What each recording under way holds.
        recordings: Vec<watch::Sender<Held>>,
    },
}

impl Microphone {
    pub(super) const fn new() -> Self {
        Self::Closed { own_recorders: 0 }
    }
}

/// The sound one recording holds, past part first, at most
/// `MAX_RECORDING_BYTES`. The owner appends to it, so a slow recording loses
/// nothing.
pub(super) struct Held {
    pub(super) pcm: Vec<u8>,
    /// Why the owner's recorder ended by itself. `None` while it runs, and when
    /// it was ended from here.
    pub(super) end: Option<RecorderEnd>,
}

/// How a recorder ended by itself, told to every recording that read from it.
#[derive(Clone, Debug)]
pub(super) enum RecorderEnd {
    Exited(ExitStatus),
    Unreadable(Arc<io::Error>),
}

impl RecorderEnd {
    /// What a recording under way returns: a recorder that exited with success
    /// is not an error for it.
    pub(super) fn into_result(self) -> Result<(), CaptureError> {
        match self {
            Self::Exited(status) if status.success() => Ok(()),
            Self::Exited(status) => Err(CaptureError::Failed(status)),
            Self::Unreadable(error) => Err(CaptureError::Read(io::Error::new(error.kind(), error))),
        }
    }
}

/// What a new recording reads from.
pub(super) enum Claim<'a> {
    /// The owner's recorder.
    Owner(watch::Receiver<Held>),
    /// Nobody: the recording may start its own recorder while it holds this.
    Own(Lent<'a>),
}

/// The microphone lent to one recording's own recorder, given back on drop.
pub(super) struct Lent<'a>(&'a watch::Sender<Microphone>);

impl Drop for Lent<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|microphone| match microphone {
            Microphone::Closed { own_recorders } => {
                *own_recorders = own_recorders.saturating_sub(1)
            }
            // The owner cannot open while a microphone is lent.
            Microphone::Open { .. } => {}
        });
    }
}

/// The open microphone, closed on drop: recordings see the end of their sound
/// and observers are told that it does not go on.
struct Opened<'a> {
    recorder: &'a Recorder,
    heard_bytes: usize,
}

impl Opened<'_> {
    /// Keeps a chunk of whole samples and gives it to every reader. It never
    /// waits for one.
    fn publish(&mut self, chunk: &[u8]) {
        self.heard_bytes = self.heard_bytes.saturating_add(chunk.len());
        self.recorder.microphone.send_modify(|microphone| {
            if let Microphone::Open { recent, recordings } = microphone {
                recent.push(chunk);
                recordings.retain(|recording| !recording.is_closed());
                for recording in recordings {
                    recording.send_modify(|held| {
                        let room = MAX_RECORDING_BYTES.saturating_sub(held.pcm.len());
                        held.pcm.extend_from_slice(&chunk[..chunk.len().min(room)]);
                    });
                }
            }
        });
        if self.recorder.observers.receiver_count() > 0 {
            // It fails only without receivers, which is fine.
            let _ = self.recorder.observers.send(Sound::Chunk(Arc::from(chunk)));
        }
    }

    /// Tells the recordings under way why the recorder ended.
    fn tell(&self, end: &RecorderEnd) {
        self.recorder.microphone.send_modify(|microphone| {
            if let Microphone::Open { recordings, .. } = microphone {
                for recording in recordings {
                    recording.send_modify(|held| held.end = Some(end.clone()));
                }
            }
        });
    }
}

impl Drop for Opened<'_> {
    fn drop(&mut self) {
        self.recorder.microphone.send_replace(Microphone::new());
        if self.heard_bytes > 0 {
            let _ = self.recorder.observers.send(Sound::Lost);
        }
    }
}

/// What an observer of the open microphone gets.
#[derive(Clone, Debug)]
pub(crate) enum Sound {
    /// The next sound, in whole samples.
    Chunk(
        #[cfg_attr(
            not(test),
            expect(dead_code, reason = "wake-word 04 feeds the detector with it")
        )]
        AudioChunk,
    ),
    /// The next chunk does not follow on from the last: the recorder ended, or
    /// this observer fell behind.
    Lost,
}

/// Reads all the sound the owner hears, whether or not anything records.
pub(crate) struct Observer(broadcast::Receiver<Sound>);

impl Observer {
    /// The next sound; `None` once the recorder's `Recorder` is gone. Safe to
    /// drop at any `.await` without losing anything.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "wake-word 04 feeds the detector with it")
    )]
    pub(crate) async fn next(&mut self) -> Option<Sound> {
        match self.0.recv().await {
            Ok(sound) => Some(sound),
            Err(broadcast::error::RecvError::Lagged(_)) => Some(Sound::Lost),
            Err(broadcast::error::RecvError::Closed) => None,
        }
    }
}

/// How long to pause before the owner starts its recorder again.
#[derive(Clone, Copy, Debug)]
pub(super) struct Backoff {
    first: Duration,
    longest: Duration,
    /// Failures since the recorder last worked.
    failures: u32,
}

impl Backoff {
    pub(super) const fn new(first: Duration, longest: Duration) -> Self {
        Self {
            first,
            longest,
            failures: 0,
        }
    }

    pub(super) const fn standard() -> Self {
        Self::new(FIRST_RESTART_PAUSE, LONGEST_RESTART_PAUSE)
    }

    /// The pause after a run that gave `heard_bytes` of sound and failed.
    fn pause_after(&mut self, heard_bytes: usize) -> Duration {
        if heard_bytes >= HEALTHY_RUN_BYTES {
            self.failures = 0;
        }
        let pause = self
            .first
            .saturating_mul(2_u32.saturating_pow(self.failures))
            .min(self.longest);
        self.failures = self.failures.saturating_add(1);
        pause
    }

    /// Whether the last failure was the first since the recorder worked.
    fn is_new_outage(&self) -> bool {
        self.failures == 1
    }
}

/// How one run of the owner's recorder ended.
enum Run {
    Stopped,
    /// A recording took the microphone before the owner could.
    Taken,
    Failed {
        heard_bytes: usize,
        error: CaptureError,
    },
}

/// A started recorder. Fields drop in this order, so the child is killed before
/// the microphone is closed.
struct Running<'a> {
    child: Child,
    stdout: ChildStdout,
    opened: Opened<'a>,
}

impl Recorder {
    /// Keeps the recorder running until `stop` completes, so that the newest
    /// `MAX_PAST_SECONDS` of sound is in memory, recordings read from it and observers
    /// hear it. Sound goes nowhere else.
    ///
    /// A recorder that fails is started again after a pause that doubles from
    /// `FIRST_RESTART_PAUSE` to `LONGEST_RESTART_PAUSE`, with one warning per
    /// outage. While it waits, and while a recording's own recorder runs, the
    /// microphone is that recording's.
    ///
    /// On `stop` the recorder is killed and reaped before this returns, and
    /// recordings under way end with what they have. Dropping the future does
    /// the same, except that tokio reaps the killed child later. Call it again
    /// to start again; run one at a time.
    pub(crate) async fn keep_open(&self, stop: impl Future<Output = ()>) {
        let mut stop = pin!(stop);
        let mut backoff = self.backoff;
        let mut microphone = self.microphone.subscribe();
        loop {
            tokio::select! {
                biased;
                () = &mut stop => return,
                () = async {
                    // The sender is `self`'s, so the channel cannot close.
                    let _ = microphone
                        .wait_for(|microphone| {
                            matches!(microphone, Microphone::Closed { own_recorders: 0 })
                        })
                        .await;
                } => {}
            }
            match self.run_once(stop.as_mut()).await {
                Run::Stopped => return,
                Run::Taken => {}
                Run::Failed { heard_bytes, error } => {
                    let pause = backoff.pause_after(heard_bytes);
                    if backoff.is_new_outage() {
                        eprintln!(
                            "Warning: the microphone stopped; trying it again: {}",
                            error_chain(&error)
                        );
                    }
                    tokio::select! {
                        biased;
                        () = &mut stop => return,
                        () = sleep(pause) => {}
                    }
                }
            }
        }
    }

    /// A new observer of everything the owner hears from now on. It never slows
    /// the reading: one that falls `TAP_CAPACITY_CHUNKS` behind gets
    /// `Sound::Lost`.
    pub(crate) fn observe(&self) -> Observer {
        Observer(self.observers.subscribe())
    }

    /// Where a new recording reads from, with up to `past_bytes` of the sound
    /// already heard. Taking that sound and joining the readers is one step, so
    /// nothing is lost or doubled between them.
    pub(super) fn claim(&self, past_bytes: usize) -> Claim<'_> {
        let mut held = None;
        self.microphone.send_modify(|microphone| match microphone {
            Microphone::Closed { own_recorders } => *own_recorders += 1,
            Microphone::Open { recent, recordings } => {
                let (sender, receiver) = watch::channel(Held {
                    pcm: recent.newest(past_bytes),
                    end: None,
                });
                recordings.push(sender);
                held = Some(receiver);
            }
        });
        match held {
            Some(held) => Claim::Owner(held),
            None => Claim::Own(Lent(&self.microphone)),
        }
    }

    /// Starts the owner's recorder and opens the microphone to it in one step,
    /// so a recording never joins a recorder that did not start. `None` when a
    /// recording has the microphone.
    fn open(&self) -> Result<Option<Running<'_>>, CaptureError> {
        let mut started = Ok(None);
        self.microphone.send_if_modified(|microphone| {
            if !matches!(microphone, Microphone::Closed { own_recorders: 0 }) {
                return false;
            }
            started = self.spawn_recorder().map(Some);
            let is_open = started.is_ok();
            if is_open {
                *microphone = Microphone::Open {
                    recent: RecentSound::new(),
                    recordings: Vec::new(),
                };
            }
            is_open
        });
        Ok(started?.map(|(child, stdout)| Running {
            child,
            stdout,
            opened: Opened {
                recorder: self,
                heard_bytes: 0,
            },
        }))
    }

    /// One run of the owner's recorder. Safe to drop at any `.await`.
    async fn run_once(&self, mut stop: Pin<&mut impl Future<Output = ()>>) -> Run {
        let mut running = match self.open() {
            Ok(Some(running)) => running,
            Ok(None) => return Run::Taken,
            Err(error) => {
                return Run::Failed {
                    heard_bytes: 0,
                    error,
                };
            }
        };
        let mut chunk = [0u8; READ_CHUNK_BYTES];
        // 1 when `chunk` starts with half a sample that the last read left.
        let mut carried = 0;
        let read_end = loop {
            let read = tokio::select! {
                biased;
                () = &mut stop => {
                    // Reaped here, so no recorder is left when `keep_open` returns.
                    let _ = running.child.kill().await;
                    return Run::Stopped;
                }
                read = timeout(self.stall_wait, running.stdout.read(&mut chunk[carried..])) => read,
            };
            match read {
                Ok(Ok(0)) => break Ok(()),
                Ok(Ok(count)) => {
                    let filled = carried + count;
                    let whole = filled & !1;
                    if whole > 0 {
                        running.opened.publish(&chunk[..whole]);
                    }
                    chunk.copy_within(whole..filled, 0);
                    carried = filled - whole;
                }
                Ok(Err(error)) => break Err(Some(error)),
                Err(_elapsed) => break Err(None),
            }
        };
        let error = match read_end {
            Ok(()) => match timeout(self.stall_wait, running.child.wait()).await {
                Ok(Ok(status)) => {
                    running.opened.tell(&RecorderEnd::Exited(status));
                    CaptureError::Failed(status)
                }
                Ok(Err(error)) => CaptureError::Stop(error),
                Err(_elapsed) => CaptureError::Silent(self.stall_wait),
            },
            Err(Some(error)) => {
                let error = Arc::new(error);
                running
                    .opened
                    .tell(&RecorderEnd::Unreadable(Arc::clone(&error)));
                CaptureError::Read(io::Error::new(error.kind(), error))
            }
            Err(None) => CaptureError::Silent(self.stall_wait),
        };
        // Already gone after an exit; otherwise it must not outlive this run.
        let _ = running.child.kill().await;
        Run::Failed {
            heard_bytes: running.opened.heard_bytes,
            error,
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/listening/owner_tests.rs"]
mod tests;
