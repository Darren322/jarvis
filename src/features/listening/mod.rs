//! Microphone capture through the `arecord` CLI.
//!
//! Audio stays in memory: `arecord` writes raw PCM to its stdout and nothing
//! is stored on disk. A recording starts its own `arecord`, unless the owner
//! (`owner`) keeps one running, which it then reads from.

use std::{
    io,
    process::{ExitStatus, Stdio},
    sync::Arc,
    time::Duration,
};

use thiserror::Error;
use tokio::{
    io::AsyncReadExt,
    process::{Child, ChildStdout, Command},
    sync::{broadcast, oneshot, watch},
    time::Instant,
};

mod level;
mod listener;
mod owner;
mod ring;
mod vad;

pub(crate) use level::{LEVEL_INTERVAL, run_level_meter};
pub(crate) use listener::{Heard, ListenError, Listener};
use owner::{Backoff, Claim, Held, Lent, Microphone, RECORDER_STALL_WAIT};
pub(crate) use owner::{Observer, Sound};
use ring::RecentSound;
pub(crate) use vad::{Speech, speech_ended, watch_speech};

const SAMPLE_RATE_HZ: u32 = 16_000;
const CHANNELS: u32 = 1;
const BYTES_PER_SAMPLE: u32 = 2;
const BYTES_PER_SECOND: u32 = SAMPLE_RATE_HZ * CHANNELS * BYTES_PER_SAMPLE;
/// The longest recording in seconds; a front end can tell the user.
pub(crate) const MAX_RECORDING_SECONDS: u32 = 15;
const MIN_RECORDING_MILLISECONDS: u32 = 300;
const MILLISECONDS_PER_SECOND: u32 = 1000;
const MICROSECONDS_PER_SECOND: u32 = 1_000_000;
// The `as` casts below widen u32 values that are at most
// 16_000 * 2 * 15 = 480_000, so they cannot truncate on any target.
/// How far into the past a recording may begin.
const MAX_PAST_SECONDS: u32 = 2;
/// The sound the owner keeps in memory, and so the longest past part: 2 s of PCM.
const PAST_BYTES: usize = (BYTES_PER_SECOND * MAX_PAST_SECONDS) as usize;
/// Recording stops here even if the caller has not asked it to: 15 s of PCM.
const MAX_RECORDING_BYTES: usize = (BYTES_PER_SECOND * MAX_RECORDING_SECONDS) as usize;
/// Shorter recordings are rejected as accidental: 0.3 s of PCM.
const MIN_RECORDING_BYTES: usize =
    (BYTES_PER_SECOND * MIN_RECORDING_MILLISECONDS / MILLISECONDS_PER_SECOND) as usize;
/// Grace on top of the recording cap for the recorder's start-up latency.
const RECORDING_WAIT_GRACE: Duration = Duration::from_secs(1);
/// Wall-clock limit for one recording, so a recorder that never sends audio
/// (device busy, wrong card) cannot wait for `stop` forever.
const MAX_RECORDING_WAIT: Duration =
    Duration::from_secs(MAX_RECORDING_SECONDS as u64).saturating_add(RECORDING_WAIT_GRACE);
const READ_CHUNK_BYTES: usize = 4096;
/// Chunks an observer of the tap or of the open microphone may fall behind
/// before it loses the oldest: 64 reads, up to 8 s of audio.
const TAP_CAPACITY_CHUNKS: usize = 64;

/// A slice of the recorder's audio, shared by every observer: S16_LE PCM, always a
/// whole number of samples (an even number of bytes), so it can be decoded alone.
pub(crate) type AudioChunk = Arc<[u8]>;

#[derive(Debug, Error)]
pub(crate) enum CaptureError {
    #[error("failed to start the recorder")]
    Spawn(#[source] io::Error),
    #[error("recorder stdout unavailable")]
    MissingStdout,
    #[error("failed to read from the recorder")]
    Read(#[source] io::Error),
    #[error("failed to stop the recorder")]
    Stop(#[source] io::Error),
    #[error("recorder exited with {0}")]
    Failed(ExitStatus),
    #[error("recording too short: {bytes} bytes")]
    TooShort { bytes: usize },
    /// Only the owner reports it: a recording has its own time limit.
    #[error("the recorder sent no sound for {0:?}")]
    Silent(Duration),
}

/// Mono 16 kHz S16_LE PCM held in memory. `pcm` always holds whole samples.
#[derive(Debug)]
pub(crate) struct Recording {
    pub(crate) pcm: Vec<u8>,
}

/// Records from one ALSA device by running a recorder program.
pub(crate) struct Recorder {
    device: String,
    program: String,
    max_wait: Duration,
    /// Every chunk recorded, for observers; see `Recorder::tap`.
    tap: broadcast::Sender<AudioChunk>,
    /// Who has the microphone.
    microphone: watch::Sender<Microphone>,
    /// Everything the owner hears; see `Recorder::observe`.
    observers: broadcast::Sender<Sound>,
    backoff: Backoff,
    stall_wait: Duration,
}

/// Where one recording's sound comes from.
enum Source<'a> {
    /// Its own recorder. Fields drop in this order, so the child is killed
    /// before the microphone is given back.
    Own {
        child: Child,
        stdout: ChildStdout,
        _lent: Lent<'a>,
    },
    /// The owner's recorder, through the sound held for this recording.
    Owner(watch::Receiver<Held>),
}

impl Source<'_> {
    /// Appends the next sound to `pcm`; false once the recorder has ended.
    /// Safe to drop at its `.await`: nothing is taken before it completes.
    async fn read_into(&mut self, pcm: &mut Vec<u8>) -> io::Result<bool> {
        match self {
            Self::Own { stdout, .. } => {
                let mut chunk = [0u8; READ_CHUNK_BYTES];
                let count = stdout.read(&mut chunk).await?;
                pcm.extend_from_slice(&chunk[..count]);
                Ok(count > 0)
            }
            Self::Owner(held) => {
                let is_open = held.changed().await.is_ok();
                let held = held.borrow_and_update();
                pcm.extend_from_slice(&held.pcm[pcm.len()..]);
                Ok(is_open && held.end.is_none())
            }
        }
    }

    /// Ends the recording's use of the recorder. `has_ended` says that the
    /// recorder ended by itself, so that how it ended counts.
    async fn finish(self, has_ended: bool) -> Result<(), CaptureError> {
        match self {
            Self::Own { mut child, .. } => {
                if has_ended {
                    let status = child.wait().await.map_err(CaptureError::Stop)?;
                    if !status.success() {
                        return Err(CaptureError::Failed(status));
                    }
                } else {
                    // We are ending it, so its killed exit status is expected.
                    child.kill().await.map_err(CaptureError::Stop)?;
                }
                Ok(())
            }
            Self::Owner(held) => {
                let end = held.borrow().end.clone();
                match end {
                    Some(end) if has_ended => end.into_result(),
                    Some(_) | None => Ok(()),
                }
            }
        }
    }
}

impl Recorder {
    /// `program` is `"arecord"` in production; tests pass a fake script.
    pub(crate) fn new(device: impl Into<String>, program: impl Into<String>) -> Self {
        Self {
            device: device.into(),
            program: program.into(),
            max_wait: MAX_RECORDING_WAIT,
            tap: broadcast::channel(TAP_CAPACITY_CHUNKS).0,
            microphone: watch::Sender::new(Microphone::new()),
            observers: broadcast::channel(TAP_CAPACITY_CHUNKS).0,
            backoff: Backoff::standard(),
            stall_wait: RECORDER_STALL_WAIT,
        }
    }

    /// A new observer of the recorded audio, such as a level meter or a
    /// voice-activity detector. Each call is an independent observer, so any
    /// number can watch one recording without `record` knowing about them.
    ///
    /// It sees every chunk of every later recording, in order, and nothing that
    /// the owner hears outside one (that is `observe`). A recording from the
    /// past sends its past part first. Observers can never slow or end a
    /// recording: the tap is a bounded broadcast, so one that falls
    /// `TAP_CAPACITY_CHUNKS` behind loses the oldest chunks (its next `recv`
    /// reports `Lagged`), and a dropped one is just not sent to. Chunks are
    /// sample-aligned: each holds a whole number of samples, so one never starts
    /// or ends mid-sample, even when a read does (the half sample joins the next
    /// chunk), and a lone byte at the end of a recording is never sent. The last
    /// chunk may carry bytes past `MAX_RECORDING_BYTES` that `Recording`
    /// discards. An observer that subscribes mid-recording starts at the next
    /// sample boundary; one that lags loses whole chunks, so it stays aligned.
    pub(crate) fn tap(&self) -> broadcast::Receiver<AudioChunk> {
        self.tap.subscribe()
    }

    /// A recording that begins now; see `record_from`.
    pub(crate) async fn record(
        &self,
        stop: impl Future<Output = ()>,
        recording_started: oneshot::Sender<()>,
    ) -> Result<Recording, CaptureError> {
        self.record_from(Duration::ZERO, stop, recording_started)
            .await
    }

    /// Records, beginning up to `past` ago: as far back as the owner heard, at
    /// most `MAX_PAST_SECONDS`. Without a running owner there is no past, and
    /// the recording starts its own recorder. With a running owner, "now" is
    /// the sound not yet read, so it may hold a moment from just before the
    /// call, such as the end of a cue.
    ///
    /// `recording_started` is sent when the first audio arrives, the earliest moment
    /// that speaking is certain to be captured; it is dropped unsent when no audio
    /// ever arrives.
    ///
    /// Records until `stop` completes, the recorder exits,
    /// `MAX_RECORDING_BYTES` have been read (the excess is never returned; the
    /// past part counts), or `MAX_RECORDING_WAIT` elapses. The deadline is
    /// handled like an early stop: its own child is killed and what was read is
    /// returned under the same min/max rules, so a recorder that never sends
    /// audio gives `TooShort`.
    ///
    /// Safe to drop or race in `select!` at any `.await`: its own child is spawned
    /// with `kill_on_drop`, and the normal stop path kills and reaps it
    /// explicitly, so no `arecord` process is left running or zombied. The
    /// owner's recorder is not touched. A trailing odd byte (half a sample) is
    /// discarded.
    pub(crate) async fn record_from(
        &self,
        past: Duration,
        stop: impl Future<Output = ()>,
        recording_started: oneshot::Sender<()>,
    ) -> Result<Recording, CaptureError> {
        let (mut source, mut pcm) = match self.claim(past_bytes(past)) {
            Claim::Owner(mut held) => {
                let pcm = held.borrow_and_update().pcm.clone();
                (Source::Owner(held), pcm)
            }
            Claim::Own(lent) => {
                let (child, stdout) = self.spawn_recorder()?;
                let source = Source::Own {
                    child,
                    stdout,
                    _lent: lent,
                };
                (source, Vec::new())
            }
        };

        // How much of `pcm` has been offered to the tap: always a whole number of samples.
        let mut tapped = 0usize;
        let mut recorder_ended = false;
        let mut recording_started = Some(recording_started);
        let deadline = tokio::time::sleep_until(Instant::now() + self.max_wait);
        tokio::pin!(stop, deadline);
        loop {
            // Tap only whole samples: a read can end mid-sample, and the half
            // sample waits in `pcm` for the next read. `tapped` advances even
            // when nobody watches, so an observer that subscribes mid-recording
            // starts on a sample boundary and is never sent old audio. A final
            // lone byte is never tapped. `send` never waits; it fails only
            // without receivers, which is fine, and the copy is skipped then.
            let aligned = pcm.len() & !1;
            if aligned > tapped && self.tap.receiver_count() > 0 {
                let _ = self.tap.send(Arc::from(&pcm[tapped..aligned]));
            }
            tapped = aligned;
            // A receiver that is gone just means nobody is showing the stage.
            if !pcm.is_empty()
                && let Some(started) = recording_started.take()
            {
                let _ = started.send(());
            }
            if recorder_ended || pcm.len() >= MAX_RECORDING_BYTES {
                break;
            }
            let read = tokio::select! {
                biased;
                () = &mut stop => break,
                () = &mut deadline => break,
                read = source.read_into(&mut pcm) => read,
            };
            match read {
                Ok(is_more) => recorder_ended = !is_more,
                Err(error) => {
                    let _ = source.finish(false).await;
                    return Err(CaptureError::Read(error));
                }
            }
        }
        source.finish(recorder_ended).await?;

        pcm.truncate(MAX_RECORDING_BYTES.min(pcm.len() & !1));
        if pcm.len() < MIN_RECORDING_BYTES {
            return Err(CaptureError::TooShort { bytes: pcm.len() });
        }
        Ok(Recording { pcm })
    }

    /// Starts the recorder program writing raw PCM to the returned pipe.
    fn spawn_recorder(&self) -> Result<(Child, ChildStdout), CaptureError> {
        let mut child = Command::new(&self.program)
            .args(["-q", "-D", &self.device])
            .args(["-f", "S16_LE"])
            .args(["-r", &SAMPLE_RATE_HZ.to_string()])
            .args(["-c", &CHANNELS.to_string()])
            .args(["-t", "raw"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(CaptureError::Spawn)?;
        let stdout = child.stdout.take().ok_or(CaptureError::MissingStdout)?;
        Ok((child, stdout))
    }
}

/// The bytes of whole samples that `past` covers, at most `PAST_BYTES`.
fn past_bytes(past: Duration) -> usize {
    let samples = past.as_micros().saturating_mul(u128::from(SAMPLE_RATE_HZ))
        / u128::from(MICROSECONDS_PER_SECOND);
    let bytes = samples.saturating_mul(u128::from(BYTES_PER_SAMPLE));
    usize::try_from(bytes).map_or(PAST_BYTES, |bytes| bytes.min(PAST_BYTES))
}

#[cfg(test)]
#[path = "../../../tests/unit/features/listening/listening_tests.rs"]
mod tests;
