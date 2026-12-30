//! A microphone the test speaks into, and a detector that hears a marked sample
//! as the name. Shared by the tests of the calls and of the REPL.

use std::{
    fs,
    io::ErrorKind,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use tempfile::TempDir;
use tokio::{io::AsyncWriteExt, net::unix::pipe, sync::watch, time::sleep};

use crate::features::{
    listening::{AudioChunk, Recorder},
    wake_word::{Detector, WakeWordError},
};

/// The sample that stands for the name: louder than anything in the speech
/// fixture, and one sample is far too short for the speech detector to count.
const NAME: i16 = -32_767;
/// The sample that makes the detector fail.
const BROKEN: i16 = -32_766;
/// 32 ms of 16 kHz sound.
const CLICK_BYTES: usize = 1024;

/// Silence with one marked sample at its start.
fn marked(sample: i16) -> Vec<u8> {
    let mut pcm = vec![0; CLICK_BYTES];
    pcm[..2].copy_from_slice(&sample.to_le_bytes());
    pcm
}

/// Whether the name is in a WAV file's samples.
pub(crate) fn is_name_in_wav(body: &[u8]) -> bool {
    let data = body
        .windows(4)
        .position(|window| window == b"data")
        .expect("a WAV file has its samples after `data`");
    // The tag, then four bytes of length.
    has(&body[data + 8..], NAME)
}

pub(crate) fn name() -> Vec<u8> {
    marked(NAME)
}

pub(crate) fn breakage() -> Vec<u8> {
    marked(BROKEN)
}

fn has(pcm: &[u8], marker: i16) -> bool {
    pcm.as_chunks::<2>()
        .0
        .iter()
        .any(|&sample| i16::from_le_bytes(sample) == marker)
}

pub(crate) fn quiet(milliseconds: usize) -> Vec<u8> {
    vec![0; milliseconds * 32]
}

/// A recorder program that passes on what the test writes, and nothing else.
pub(crate) struct PretendMic {
    dir: TempDir,
    pipe: Option<pipe::Sender>,
}

impl PretendMic {
    pub(crate) fn new() -> Self {
        let dir = tempfile::tempdir().expect("temporary directory should open");
        let mic = Self { dir, pipe: None };
        let made = std::process::Command::new("mkfifo")
            .arg(mic.path(".pipe"))
            .status()
            .expect("mkfifo should run");
        assert!(made.success());
        let program = mic.path("");
        fs::write(
            &program,
            "#!/bin/sh\necho $$ >> \"$0.starts\"\nexec cat \"$0.pipe\"\n",
        )
        .expect("script should write");
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755))
            .expect("script is runnable");
        mic
    }

    fn path(&self, suffix: &str) -> PathBuf {
        self.dir.path().join(format!("fake-arecord{suffix}"))
    }

    pub(crate) fn recorder(&self) -> Recorder {
        Recorder::new(
            "test-device",
            self.path("").to_str().expect("path is UTF-8"),
        )
    }

    /// How many of the recorders started are still there, a killed one that
    /// nobody waited for included.
    pub(crate) fn running(&self) -> usize {
        fs::read_to_string(self.path(".starts"))
            .unwrap_or_default()
            .lines()
            .filter(|pid| {
                std::process::Command::new("kill")
                    .args(["-0", pid])
                    .stderr(std::process::Stdio::null())
                    .status()
                    .expect("kill should run")
                    .success()
            })
            .count()
    }

    /// How often a recorder was started.
    pub(crate) fn starts(&self) -> usize {
        fs::read_to_string(self.path(".starts"))
            .unwrap_or_default()
            .lines()
            .count()
    }

    /// Writes to the recorder, waiting for one to run.
    pub(crate) async fn play(&mut self, pcm: &[u8]) {
        if self.pipe.is_none() {
            let path = self.path(".pipe");
            self.pipe = Some(loop {
                match pipe::OpenOptions::new().open_sender(&path) {
                    Ok(sender) => break sender,
                    // No recorder has opened its end yet.
                    Err(_) => sleep(Duration::from_millis(5)).await,
                }
            });
        }
        let pipe = self.pipe.as_mut().expect("opened above");
        match pipe.write_all(pcm).await {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::BrokenPipe => self.pipe = None,
            Err(error) => panic!("the pretend microphone failed: {error}"),
        }
    }

    /// Ends the recorder, as unplugging the microphone would.
    pub(crate) fn unplug(&mut self) {
        self.pipe = None;
    }

    /// Plays `pcm` again and again until `is_so`.
    pub(crate) async fn repeat_until(&mut self, pcm: &[u8], mut is_so: impl FnMut() -> bool) {
        tokio::time::timeout(Duration::from_secs(10), async {
            while !is_so() {
                self.play(pcm).await;
                sleep(Duration::from_millis(25)).await;
            }
        })
        .await
        .expect("it should happen while the sound plays");
    }
}

/// What the detector was asked.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Asked {
    Fed { has_name: bool },
    BeginAfresh,
}

pub(crate) type Log = Arc<Mutex<Vec<Asked>>>;

/// Wakes on a chunk with the marked sample, until it is told to begin afresh.
pub(crate) struct MarkDetector {
    generation: AtomicU64,
    /// The generation of the latest wake, and whether it is a failure.
    woke: watch::Sender<Option<(u64, bool)>>,
    wakes: watch::Receiver<Option<(u64, bool)>>,
    log: Log,
}

impl MarkDetector {
    /// A detector as loaded once more: it goes on with the same log.
    pub(crate) fn noting_in(log: &Log) -> Self {
        let (woke, wakes) = watch::channel(None);
        Self {
            generation: AtomicU64::new(0),
            woke,
            wakes,
            log: Arc::clone(log),
        }
    }

    fn note(&self, asked: Asked) {
        self.log
            .lock()
            .expect("the log is not poisoned")
            .push(asked);
    }
}

impl Detector for MarkDetector {
    fn feed(&self, chunk: AudioChunk) {
        let generation = self.generation.load(Ordering::SeqCst);
        self.note(Asked::Fed {
            has_name: has(&chunk, NAME),
        });
        if has(&chunk, BROKEN) {
            self.woke.send_replace(Some((generation, true)));
        } else if has(&chunk, NAME) {
            self.woke.send_replace(Some((generation, false)));
        }
    }

    fn begin_afresh(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.note(Asked::BeginAfresh);
    }

    async fn wake(&mut self) -> Result<f32, WakeWordError> {
        while self.wakes.changed().await.is_ok() {
            let current = self.generation.load(Ordering::SeqCst);
            match *self.wakes.borrow_and_update() {
                Some((generation, true)) if generation == current => break,
                Some((generation, false)) if generation == current => return Ok(0.9),
                _ => {}
            }
        }
        Err(WakeWordError::Stopped)
    }
}
