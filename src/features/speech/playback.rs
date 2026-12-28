use std::{
    any::Any,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use rodio::{
    Player, Source,
    buffer::SamplesBuffer,
    cpal::{
        self,
        traits::{DeviceTrait, HostTrait},
    },
    mixer::Mixer,
    stream::{DeviceSinkBuilder, DeviceSinkError},
};
use thiserror::Error;
use tokio::sync::watch;

use super::{
    playback_level::{LevelReceiver, PlaybackLevel},
    sample_rate::SampleRate,
};

const OUTPUT_CHANNELS: u16 = 1;
pub(crate) const WAKE_NOISE_DURATION: std::time::Duration = std::time::Duration::from_millis(700);
const WAKE_NOISE_PCM16_LIMIT: i16 = 75;
/// Rate of the keep-awake noise buffer; the mixer resamples it to the device.
const KEEP_AWAKE_SAMPLE_RATE_HZ: u32 = 16_000;
/// Length of the keep-awake noise buffer, which is repeated without end.
const KEEP_AWAKE_BUFFER_SECONDS: u32 = 1;

#[derive(Debug, Error)]
pub(crate) enum PlaybackError {
    #[error("failed to list audio output devices")]
    EnumerateDevices(#[source] cpal::Error),
    #[error("failed to open audio output device")]
    OpenDevice(#[source] DeviceSinkError),
    #[error("configured audio output device identifier or name was not found: {0}")]
    RequestedDeviceNotFound(String),
    #[error("audio samples are empty")]
    EmptySamples,
    #[error("audio output device reported an error")]
    DeviceFailed,
}

/// One persistent output stream plus the queue of the answer being played.
///
/// While the stream is open, near-silent noise plays on it continuously. The USB
/// speaker mutes itself in silence and swallows the start of the next sound
/// (measured 2026-11-15: a 420 ms cue was heard for about 290 ms after 5 s of
/// digital silence, against about 450 ms after near-silent noise).
///
/// An answer's chunks share one rodio `Player`, so rodio's own source queue plays them
/// back to back without gaps. The wake noise is queued once, when the queue is created.
pub(super) struct AudioPlayer {
    mixer: Mixer,
    /// Owns the output stream that drains `mixer`; dropping it stops all audio.
    /// After a device failure it is dropped on its own thread (see [`release_failed_output`]).
    output: Box<dyn Any + Send>,
    player: Option<Player>,
    device_failed: Arc<AtomicBool>,
    /// Loudness of what the mixer is pulling; 0 whenever nothing is playing.
    level: PlaybackLevel,
    /// Where this player's mixer is offered to the cue player while it is open.
    cue_mixer: Option<watch::Sender<Option<Mixer>>>,
}

impl AudioPlayer {
    /// Opens one persistent output stream, using an exact configured device identifier or name.
    ///
    /// This performs blocking device discovery and must run on a blocking thread.
    ///
    /// The playback loudness is published on `level`, which the caller keeps across
    /// players, so a reader's receiver survives a player being replaced. The mixer is
    /// offered on `cue_mixer` in the same way, from the moment the device is open
    /// until this player is dropped, so cues can play before the first answer.
    pub fn new(
        requested_device: Option<String>,
        level: watch::Sender<f32>,
        cue_mixer: watch::Sender<Option<Mixer>>,
    ) -> Result<Self, PlaybackError> {
        let host = cpal::default_host();
        let device = match requested_device {
            Some(requested_name) => host
                .output_devices()
                .map_err(PlaybackError::EnumerateDevices)?
                .find(|device| {
                    device.id().is_ok_and(|id| id.to_string() == requested_name)
                        || device
                            .description()
                            .is_ok_and(|description| description.name() == requested_name)
                })
                .ok_or(PlaybackError::RequestedDeviceNotFound(requested_name))?,
            None => host
                .default_output_device()
                .ok_or(PlaybackError::OpenDevice(DeviceSinkError::NoDevice))?,
        };

        let device_failed = Arc::new(AtomicBool::new(false));
        let callback_state = Arc::clone(&device_failed);
        let mut sink = DeviceSinkBuilder::from_device(device)
            .map_err(PlaybackError::OpenDevice)?
            .with_error_callback(move |error| {
                if ends_the_stream(&error) {
                    callback_state.store(true, Ordering::Release);
                }
            })
            .open_sink_or_fallback()
            .map_err(PlaybackError::OpenDevice)?;
        // rodio otherwise prints a notice to stderr, into the prompt, whenever the sink is dropped.
        sink.log_on_drop(false);

        let mixer = sink.mixer().clone();
        // The mixer owns this source, so it stops when the stream is dropped.
        mixer.add(keep_awake_noise());
        let mut player = Self::from_mixer(mixer, sink, device_failed);
        player.level = PlaybackLevel::publishing_to(level);
        player.offer_mixer_on(cue_mixer);
        Ok(player)
    }

    /// Plays through `mixer`; `output` is whatever keeps the mixer's stream alive.
    pub fn from_mixer(
        mixer: Mixer,
        output: impl Any + Send,
        device_failed: Arc<AtomicBool>,
    ) -> Self {
        Self {
            mixer,
            output: Box::new(output),
            player: None,
            device_failed,
            level: PlaybackLevel::new(),
            cue_mixer: None,
        }
    }

    /// Offers this player's mixer on `cue_mixer` until the player is dropped.
    pub fn offer_mixer_on(&mut self, cue_mixer: watch::Sender<Option<Mixer>>) {
        cue_mixer.send_replace(Some(self.mixer.clone()));
        self.cue_mixer = Some(cue_mixer);
    }

    /// Queues one chunk of speech behind whatever is already queued for this answer.
    ///
    /// The first chunk of an answer is preceded by the wake noise; later chunks follow
    /// the previous one directly. `sample_rate` is the rate `samples` were synthesized at:
    /// rodio resamples each chunk to the output device.
    ///
    /// The wake noise is generated at the first chunk's rate, so an answer never changes
    /// rate. rodio 0.22 resamples in blocks sized by a buffer's total length, not what is
    /// left of it, so a block that starts inside the noise runs into the first speech
    /// samples and would convert them at the noise's rate, squeezing the first syllable.
    pub fn append(
        &mut self,
        samples: Vec<f32>,
        sample_rate: SampleRate,
    ) -> Result<(), PlaybackError> {
        if self.has_device_failed() {
            return Err(PlaybackError::DeviceFailed);
        }
        if samples.is_empty() {
            return Err(PlaybackError::EmptySamples);
        }

        let player = self.player.get_or_insert_with(|| {
            let player = Player::connect_new(&self.mixer);
            player.append(self.level.tap(samples_buffer(
                wake_noise(sample_rate),
                sample_rate.for_rodio(),
            )));
            player
        });
        player.append(
            self.level
                .tap(samples_buffer(samples, sample_rate.for_rodio())),
        );

        Ok(())
    }

    /// Stops and drops the per-utterance player while keeping the output stream open.
    /// The level goes to 0 and stays there until the next answer is played.
    pub fn stop(&mut self) {
        if let Some(player) = self.player.take() {
            player.stop();
        }
        self.level.end();
    }

    /// Ends an answer that has played out. The level goes to 0.
    pub fn finish(&mut self) {
        self.player = None;
        self.level.end();
    }

    /// A reader of the playback loudness, 0 to 1, about 30 times a second while speech plays.
    ///
    /// It belongs to this player: production readers use `SpeechOutput::level`, which
    /// survives a player being replaced.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "production reads through SpeechOutput::level")
    )]
    pub fn level(&self) -> LevelReceiver {
        self.level.subscribe()
    }

    pub fn is_playing(&self) -> bool {
        self.player.as_ref().is_some_and(|player| !player.empty())
    }

    pub fn has_device_failed(&self) -> bool {
        self.device_failed.load(Ordering::Acquire)
    }
}

impl Drop for AudioPlayer {
    /// A player dropped mid-answer (failure, shutdown) must not leave the level lit,
    /// and its mixer leads nowhere once the output stream is gone.
    fn drop(&mut self) {
        self.level.end();
        if let Some(cue_mixer) = &self.cue_mixer {
            cue_mixer.send_replace(None);
        }
        if self.has_device_failed() {
            release_failed_output(std::mem::replace(&mut self.output, Box::new(())));
        }
    }
}

/// Whether a stream error means the device must be opened again. cpal also reports
/// things it carries on from: an underrun (the sound may glitch and plays on), a
/// stream it moved to another device, and a refused real-time priority. If recovering
/// from an underrun fails, cpal reports a second error, which does end the stream.
fn ends_the_stream(error: &cpal::Error) -> bool {
    !matches!(
        error.kind(),
        cpal::ErrorKind::Xrun | cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::RealtimeDenied
    )
}

/// Drops a failed device's output stream on its own thread, so the caller never waits on it.
///
/// The stream's `Drop` joins cpal's ALSA worker. In cpal 0.17.3 that worker never
/// stopped after the speaker dropped off, so dropping the stream on the caller's thread
/// froze Jarvis for good (seen on the Pi on 2026-11-26). Since 0.18 the worker ends when
/// the device is gone, but a driver call on a failed device may still take its time, so
/// the caller goes on and opens a new player meanwhile. If no thread can be started, the
/// stream is leaked rather than waited on.
fn release_failed_output(output: Box<dyn Any + Send>) {
    let output = std::mem::ManuallyDrop::new(output);
    // On a spawn error the closure is dropped, and `ManuallyDrop` keeps the stream alive.
    let _ = std::thread::Builder::new()
        .name("jarvis-audio-release".to_owned())
        .spawn(move || drop(std::mem::ManuallyDrop::into_inner(output)));
}

fn samples_buffer(samples: Vec<f32>, sample_rate: rodio::SampleRate) -> SamplesBuffer {
    SamplesBuffer::new(
        OUTPUT_CHANNELS.try_into().expect("nonzero channel count"),
        sample_rate,
        samples,
    )
}

/// Samples in [`WAKE_NOISE_DURATION`] at `sample_rate`.
fn wake_noise_sample_count(sample_rate: SampleRate) -> usize {
    let millis = u32::try_from(WAKE_NOISE_DURATION.as_millis()).expect("700 ms fits in u32");
    // At most 48,000 * 700 / 1,000 = 33,600, so neither step overflows a u32.
    usize::try_from(sample_rate.hz() * millis / 1_000).expect("usize is at least 32 bits")
}

/// Near-silent noise that never ends, to keep the speaker from muting itself.
///
/// It is added to the mixer directly, not through `PlaybackLevel`, so the level
/// meter stays at 0 and `is_playing` ignores it.
fn keep_awake_noise() -> impl Source + Send + 'static {
    let rate = SampleRate::new(KEEP_AWAKE_SAMPLE_RATE_HZ).expect("16,000 Hz is an accepted rate");
    let count =
        usize::try_from(rate.hz() * KEEP_AWAKE_BUFFER_SECONDS).expect("usize is at least 32 bits");
    samples_buffer(noise_samples(count), rate.for_rodio()).repeat_infinite()
}

fn wake_noise(sample_rate: SampleRate) -> Vec<f32> {
    noise_samples(wake_noise_sample_count(sample_rate))
}

fn noise_samples(count: usize) -> Vec<f32> {
    let mut samples = Vec::with_capacity(count);
    // A fixed non-cryptographic sequence is enough to produce unobtrusive audio noise.
    let mut state = 0x9E37_79B9_u32;

    for _ in 0..count {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let pcm16 =
            (state % (WAKE_NOISE_PCM16_LIMIT as u32 * 2 + 1)) as i16 - WAKE_NOISE_PCM16_LIMIT;
        samples.push(f32::from(pcm16) / 32_768.0);
    }

    samples
}

#[cfg(test)]
#[path = "../../../tests/unit/features/speech/playback_tests.rs"]
mod tests;
