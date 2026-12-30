use std::{
    fs,
    future::{pending, ready},
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    process::Stdio,
    time::Duration,
};

use tempfile::TempDir;
use tokio::{sync::oneshot, time::Instant};

use super::*;
// Through the module's re-export, the path ticket 04 will use.
use crate::features::listening::{Observer, Sound, TAP_CAPACITY_CHUNKS, speech_ended};

/// Longer than any step here takes, and shorter than a recording's own limit.
const WAIT: Duration = Duration::from_secs(10);

/// Sends 100 ms of silence about every 10 ms, for ever.
const STREAM: &str = "while :; do head -c 3200 /dev/zero; sleep 0.01; done";

/// A fake recorder: a shell script in its own directory, where the files it
/// writes are named after it (`$0.starts`, `$0.go`, ...).
struct Fake {
    dir: TempDir,
}

impl Fake {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().expect("temporary directory should open"),
        }
    }

    fn path(&self, suffix: &str) -> PathBuf {
        self.dir.path().join(format!("fake-arecord{suffix}"))
    }

    /// Every start adds its pid as a line to `.starts`.
    fn install(&self, body: &str) {
        let script = format!("#!/bin/sh\necho $$ >> \"$0.starts\"\n{body}\n");
        let draft = self.path(".draft");
        fs::write(&draft, script).expect("script should write");
        fs::set_permissions(&draft, fs::Permissions::from_mode(0o755)).expect("script is runnable");
        fs::rename(draft, self.path("")).expect("script should be put in place");
    }

    fn recorder(&self) -> Recorder {
        let program = self.path("");
        Recorder::new("test-device", program.to_str().expect("path is UTF-8"))
    }

    fn running(body: &str) -> (Self, Recorder) {
        let fake = Self::new();
        fake.install(body);
        let recorder = fake.recorder();
        (fake, recorder)
    }

    /// The pids of the starts so far, oldest first; only whole lines count.
    fn pids(&self) -> Vec<String> {
        let starts = fs::read_to_string(self.path(".starts")).unwrap_or_default();
        starts
            .split_inclusive('\n')
            .filter_map(|line| line.strip_suffix('\n'))
            .map(str::to_owned)
            .collect()
    }

    fn starts(&self) -> usize {
        self.pids().len()
    }

    fn last_pid(&self) -> String {
        self.pids().pop().expect("the recorder started")
    }

    /// Lets a script that waits in `wait_for_go` go on.
    fn go(&self) {
        fs::write(self.path(".go"), "").expect("marker should write");
    }
}

const fn wait_for_go() -> &'static str {
    "while [ ! -e \"$0.go\" ]; do sleep 0.01; done"
}

fn process_is_alive(pid: &str) -> bool {
    std::process::Command::new("kill")
        .args(["-0", pid])
        .stderr(Stdio::null())
        .status()
        .expect("kill should run")
        .success()
}

async fn until(what: &str, mut is_so: impl FnMut() -> bool) {
    tokio::time::timeout(WAIT, async {
        while !is_so() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("never happened: {what}"));
}

async fn next(observer: &mut Observer) -> Sound {
    tokio::time::timeout(WAIT, observer.next())
        .await
        .expect("the observer should hear something")
        .expect("the recorder is alive")
}

/// The next `bytes` or more of sound, with nothing lost on the way.
async fn hear(observer: &mut Observer, bytes: usize) -> Vec<u8> {
    let mut heard = Vec::new();
    while heard.len() < bytes {
        match next(observer).await {
            Sound::Chunk(chunk) => heard.extend_from_slice(&chunk),
            Sound::Lost => panic!("lost sound after {} bytes", heard.len()),
        }
    }
    heard
}

/// Runs `body` while the owner keeps the microphone open, then stops the owner
/// and waits for it.
async fn with_owner<T>(recorder: &Recorder, body: impl Future<Output = T>) -> T {
    let (stop, stopped) = oneshot::channel::<()>();
    let owner = recorder.keep_open(async {
        let _ = stopped.await;
    });
    let body = async {
        let result = body.await;
        let _ = stop.send(());
        result
    };
    let ((), result) = tokio::time::timeout(WAIT, async { tokio::join!(owner, body) })
        .await
        .expect("the owner and the test should end");
    result
}

/// Completes once the tap has sent `bytes` or more, and gives them.
async fn tapped(tap: &mut broadcast::Receiver<AudioChunk>, bytes: usize) -> Vec<u8> {
    let mut all = Vec::new();
    while all.len() < bytes {
        let chunk = tap.recv().await.expect("the tap should stay open");
        assert_eq!(chunk.len() % 2, 0, "half a sample was tapped");
        all.extend_from_slice(&chunk);
    }
    all
}

fn unobserved() -> oneshot::Sender<()> {
    oneshot::channel().0
}

/// Samples whose values count up, so a lost, doubled or moved one shows.
fn counted(samples: u16) -> Vec<u8> {
    (0..samples).flat_map(u16::to_le_bytes).collect()
}

#[test]
fn the_restart_pause_doubles_from_half_a_second_up_to_thirty_seconds() {
    let mut backoff = Backoff::standard();
    let mut pauses = Vec::new();
    let mut outage_starts = Vec::new();
    for _ in 0..9 {
        pauses.push(backoff.pause_after(0).as_millis());
        outage_starts.push(backoff.is_new_outage());
    }
    assert_eq!(
        pauses,
        [500, 1000, 2000, 4000, 8000, 16_000, 30_000, 30_000, 30_000]
    );
    // One warning for the whole outage.
    assert_eq!(outage_starts.iter().filter(|&&is_new| is_new).count(), 1);
    assert!(outage_starts[0]);
}

#[test]
fn only_a_run_with_two_seconds_of_sound_starts_the_pauses_again() {
    // (sound of the third run, its pause, whether it starts a new outage)
    let cases = [(63_998, 2000, false), (64_000, 500, true)];
    for (heard, pause, is_new) in cases {
        let mut backoff = Backoff::standard();
        backoff.pause_after(0);
        backoff.pause_after(0);
        assert_eq!(backoff.pause_after(heard).as_millis(), pause, "{heard}");
        assert_eq!(backoff.is_new_outage(), is_new, "{heard}");
    }
}

#[test]
fn a_silent_recorder_is_given_five_seconds() {
    assert_eq!(RECORDER_STALL_WAIT, Duration::from_secs(5));
}

#[tokio::test]
async fn a_recording_joins_the_past_to_the_present_with_no_gap_and_nothing_twice() {
    const BEFORE: usize = 70_000;
    let data = counted(50_000);
    // (how far back, the bytes of the past that gives)
    let cases = [
        (Duration::ZERO, 0),
        (Duration::from_secs(1), 32_000),
        (Duration::from_secs(2), 64_000),
        (Duration::from_secs(10), 64_000),
    ];
    for (past, past_length) in cases {
        let (fake, recorder) = Fake::running(&format!(
            "head -c {BEFORE} \"$0.data\"\n{}\ntail -c +{} \"$0.data\"\nexec sleep 30",
            wait_for_go(),
            BEFORE + 1
        ));
        fs::write(fake.path(".data"), &data).expect("data should write");
        let expected = &data[BEFORE - past_length..];
        let mut observer = recorder.observe();

        with_owner(&recorder, async {
            hear(&mut observer, BEFORE).await;
            let mut tap = recorder.tap();
            let mut taps = Vec::new();
            let recording = recorder.record_from(
                past,
                async { taps = tapped(&mut tap, expected.len()).await },
                unobserved(),
            );
            // `join!` polls the recording first, so it has joined by now.
            let (recording, ()) = tokio::join!(recording, async { fake.go() });

            let recording = recording.expect("the recording succeeds");
            assert_eq!(recording.pcm, expected, "{past:?}");
            // The silence detector and the level meter get both parts.
            assert_eq!(taps, expected, "{past:?}");
        })
        .await;
    }
}

#[tokio::test]
async fn the_past_part_counts_for_the_longest_recording() {
    let (fake, recorder) = Fake::running(&format!(
        "head -c 64000 /dev/zero | tr '\\000' '\\001'\n{}\n\
         head -c 480000 /dev/zero\nexec sleep 30",
        wait_for_go()
    ));
    let mut observer = recorder.observe();

    with_owner(&recorder, async {
        hear(&mut observer, 64_000).await;
        let recording = recorder.record_from(Duration::from_secs(2), pending(), unobserved());
        let (recording, ()) = tokio::join!(recording, async { fake.go() });

        let pcm = recording.expect("the cap ends the recording").pcm;
        assert_eq!(pcm.len(), MAX_RECORDING_BYTES);
        assert!(pcm[..64_000].iter().all(|&byte| byte == 1));
        assert!(pcm[64_000..].iter().all(|&byte| byte == 0));
    })
    .await;
}

#[tokio::test]
async fn the_tap_is_silent_and_the_observer_hears_whole_samples_outside_a_recording() {
    // Odd-sized writes with a pause after each, so reads usually split a sample.
    let (fake, recorder) = Fake::running(
        "w() { head -c \"$1\" /dev/urandom | tee -a \"$0.sent\"; sleep 0.05; }\n\
         w 4097; w 3; w 4097; w 3; w 4096\nexec sleep 30",
    );
    let mut observer = recorder.observe();
    let mut tap = recorder.tap();

    let heard = with_owner(&recorder, async {
        let mut heard = Vec::new();
        while heard.len() < 12_296 {
            let Sound::Chunk(chunk) = next(&mut observer).await else {
                panic!("lost sound after {} bytes", heard.len());
            };
            assert_eq!(chunk.len() % 2, 0, "half a sample was heard");
            heard.extend_from_slice(&chunk);
        }
        heard
    })
    .await;

    let sent = fs::read(fake.path(".sent")).expect("the script kept what it sent");
    assert_eq!(heard, sent);
    assert!(matches!(
        tap.try_recv(),
        Err(broadcast::error::TryRecvError::Empty)
    ));
}

#[tokio::test]
async fn an_observer_that_falls_behind_slows_nothing_and_is_told() {
    // Twice what the observer's channel holds, however the reads split.
    let bytes = 2 * TAP_CAPACITY_CHUNKS * READ_CHUNK_BYTES;
    let (fake, recorder) = Fake::running(&format!(
        "head -c {bytes} /dev/zero\ntouch \"$0.emitted\"\nexec sleep 30"
    ));
    let mut slow = recorder.observe();

    with_owner(&recorder, async {
        // The script gets this far only if the reading went on.
        until("everything was read", || fake.path(".emitted").exists()).await;
        assert!(matches!(next(&mut slow).await, Sound::Lost));
        assert!(matches!(next(&mut slow).await, Sound::Chunk(_)));
    })
    .await;
}

#[tokio::test]
async fn a_recording_while_the_owner_runs_starts_no_second_recorder() {
    let (fake, recorder) = Fake::running(STREAM);
    let mut observer = recorder.observe();

    with_owner(&recorder, async {
        hear(&mut observer, 2).await;
        let mut tap = recorder.tap();
        recorder
            .record(
                async {
                    tapped(&mut tap, 20_000).await;
                },
                unobserved(),
            )
            .await
            .expect("the recording succeeds");
        assert_eq!(fake.starts(), 1);
    })
    .await;

    // Without the owner it starts one.
    let mut tap = recorder.tap();
    recorder
        .record(
            async {
                tapped(&mut tap, 20_000).await;
            },
            unobserved(),
        )
        .await
        .expect("the recording succeeds");
    assert_eq!(fake.starts(), 2);
}

#[tokio::test]
async fn a_stopped_or_dropped_owner_leaves_no_recorder_and_can_be_started_again() {
    let (fake, recorder) = Fake::running(STREAM);
    let mut observer = recorder.observe();

    with_owner(&recorder, hear(&mut observer, 2)).await;
    // Stopped: no live recorder is left when `keep_open` returns.
    assert!(!process_is_alive(&fake.last_pid()));

    let mut observer = recorder.observe();
    tokio::select! {
        () = recorder.keep_open(pending()) => panic!("the owner never ends by itself"),
        _ = hear(&mut observer, 2) => {}
    }
    let pid = fake.last_pid();
    until("the dropped owner's recorder ended", || {
        !process_is_alive(&pid)
    })
    .await;
    assert_eq!(fake.starts(), 2);

    // The ring of a recorder that is gone is gone too.
    let mut tap = recorder.tap();
    let result = recorder
        .record_from(Duration::from_secs(2), ready(()), unobserved())
        .await;
    assert!(
        matches!(result, Err(CaptureError::TooShort { bytes: 0 })),
        "{result:?}"
    );
    assert!(tap.try_recv().is_err());
}

#[tokio::test]
async fn a_recorder_that_dies_is_started_again_after_growing_pauses() {
    // Three starts fail after a little sound, the fourth works.
    let (fake, recorder) = Fake::running(&format!(
        "if [ \"$(wc -l < \"$0.starts\")\" -le 3 ]; then head -c 640 /dev/zero; exit 1; fi\n{STREAM}"
    ));
    let recorder = Recorder {
        backoff: Backoff::new(Duration::from_millis(100), Duration::from_secs(10)),
        ..recorder
    };
    let mut observer = recorder.observe();

    with_owner(&recorder, async {
        let mut pauses = Vec::new();
        let mut lost_at = None;
        while pauses.len() < 3 {
            match next(&mut observer).await {
                Sound::Lost => lost_at = Some(Instant::now()),
                Sound::Chunk(_) => {
                    if let Some(lost) = lost_at.take() {
                        pauses.push(lost.elapsed());
                    }
                }
            }
        }
        for (pause, at_least) in pauses.iter().zip([100, 200, 400]) {
            assert!(*pause >= Duration::from_millis(at_least), "{pauses:?}");
        }

        let mut tap = recorder.tap();
        let recording = recorder
            .record(
                async {
                    tapped(&mut tap, 20_000).await;
                },
                unobserved(),
            )
            .await
            .expect("it works afterwards");
        assert!(recording.pcm.len() >= 20_000);
        assert_eq!(fake.starts(), 4);
    })
    .await;
}

#[tokio::test]
async fn a_restarted_recorder_starts_with_no_past_and_on_a_sample_boundary() {
    // The first run ends half way through a sample.
    let (fake, recorder) = Fake::running(
        "if [ \"$(wc -l < \"$0.starts\")\" -le 1 ]; then\n\
         head -c 20001 /dev/zero | tr '\\000' '\\001'; exit 1; fi\n\
         cat \"$0.data\"\nexec sleep 30",
    );
    let data = counted(5_000);
    fs::write(fake.path(".data"), &data).expect("data should write");
    let recorder = Recorder {
        backoff: Backoff::new(Duration::from_millis(10), Duration::from_millis(10)),
        ..recorder
    };
    let mut observer = recorder.observe();

    with_owner(&recorder, async {
        while !matches!(next(&mut observer).await, Sound::Lost) {}
        hear(&mut observer, data.len()).await;

        let recording = recorder
            .record_from(Duration::from_secs(2), ready(()), unobserved())
            .await
            .expect("the past alone is long enough");
        assert_eq!(recording.pcm, data);
    })
    .await;
}

#[tokio::test]
async fn a_recorder_that_sends_nothing_or_does_not_exit_is_killed_and_started_again() {
    for body in ["exec sleep 30", "exec >&-\nexec sleep 30"] {
        let (fake, recorder) = Fake::running(body);
        let recorder = Recorder {
            stall_wait: Duration::from_millis(300),
            backoff: Backoff::new(Duration::from_millis(10), Duration::from_millis(10)),
            ..recorder
        };

        with_owner(&recorder, async {
            until("a second start", || fake.starts() >= 2).await;
            let first = fake.pids().swap_remove(0);
            assert!(!process_is_alive(&first), "{body}");
        })
        .await;
    }
}

#[tokio::test]
async fn a_recorder_that_cannot_start_is_tried_until_it_can() {
    let fake = Fake::new();
    let recorder = Recorder {
        backoff: Backoff::new(Duration::from_millis(10), Duration::from_millis(50)),
        ..fake.recorder()
    };
    let mut observer = recorder.observe();

    with_owner(&recorder, async {
        // Meanwhile a tap gets its own error, as without an owner.
        let result = recorder.record(pending(), unobserved()).await;
        assert!(matches!(result, Err(CaptureError::Spawn(_))), "{result:?}");
        fake.install(STREAM);
        hear(&mut observer, 2).await;
    })
    .await;
}

#[tokio::test]
async fn a_tap_while_the_owner_waits_records_at_once_and_the_owner_waits_for_it() {
    let (fake, recorder) = Fake::running(&format!(
        "if [ \"$(wc -l < \"$0.starts\")\" -le 1 ]; then head -c 640 /dev/zero; exit 1; fi\n{STREAM}"
    ));
    let recorder = Recorder {
        // Long enough that the tap begins inside it, shorter than the recording.
        backoff: Backoff::new(Duration::from_millis(500), Duration::from_millis(500)),
        ..recorder
    };
    let mut observer = recorder.observe();

    with_owner(&recorder, async {
        while !matches!(next(&mut observer).await, Sound::Lost) {}
        let mut tap = recorder.tap();
        recorder
            .record(
                async {
                    // 100 of the stream's pieces, more than a second of them.
                    tapped(&mut tap, 320_000).await;
                    // The first run and the tap's own; the pause is over.
                    assert_eq!(fake.starts(), 2);
                },
                unobserved(),
            )
            .await
            .expect("the tap records");
        hear(&mut observer, 2).await;
        assert_eq!(fake.starts(), 3);
    })
    .await;
}

#[tokio::test]
async fn an_owner_started_during_a_recording_waits_for_it() {
    let (fake, recorder) = Fake::running(STREAM);
    let mut observer = recorder.observe();
    let mut tap = recorder.tap();
    let (stop, stopped) = oneshot::channel::<()>();
    let (started, has_started) = oneshot::channel();

    let recording = recorder.record(
        async {
            let _ = stopped.await;
        },
        started,
    );
    let owner = async {
        has_started.await.expect("the recording hears sound");
        with_owner(&recorder, async {
            tapped(&mut tap, 160_000).await;
            assert_eq!(fake.starts(), 1);
            let _ = stop.send(());
            hear(&mut observer, 2).await;
            assert_eq!(fake.starts(), 2);
        })
        .await;
    };
    let (recording, ()) = tokio::join!(recording, owner);
    recording.expect("the recording succeeds");
}

#[tokio::test]
async fn a_recording_under_way_ends_as_the_owners_recorder_does() {
    // (how the script ends, the exit code the recording reports)
    let cases = [("exit 0", None), ("exit 3", Some(3))];
    for (ending, failure) in cases {
        let (fake, recorder) = Fake::running(&format!(
            "if [ \"$(wc -l < \"$0.starts\")\" -gt 1 ]; then exec sleep 30; fi\n\
             head -c 20000 /dev/zero\n{}\n{ending}",
            wait_for_go()
        ));
        let mut observer = recorder.observe();

        let result = with_owner(&recorder, async {
            hear(&mut observer, 20_000).await;
            let recording = recorder.record_from(Duration::from_secs(2), pending(), unobserved());
            let (result, ()) = tokio::join!(recording, async { fake.go() });
            result
        })
        .await;

        match failure {
            None => assert_eq!(result.expect("success").pcm.len(), 20_000),
            Some(code) => assert!(
                matches!(&result, Err(CaptureError::Failed(status)) if status.code() == Some(code)),
                "{result:?}"
            ),
        }
    }
}

#[tokio::test]
async fn stopping_or_dropping_the_owner_ends_a_recording_with_what_it_has() {
    for is_dropped in [false, true] {
        let (_fake, recorder) = Fake::running("head -c 20000 /dev/zero\nexec sleep 30");
        let mut observer = recorder.observe();
        let (stop, stopped) = oneshot::channel::<()>();
        let (started, has_started) = oneshot::channel();

        let owner = async {
            let kept = recorder.keep_open(async {
                if !is_dropped {
                    let _ = stopped.await;
                } else {
                    pending::<()>().await;
                }
            });
            if is_dropped {
                tokio::select! {
                    () = kept => {}
                    _ = has_started => {}
                }
            } else {
                let stopper = async {
                    let _ = has_started.await;
                    let _ = stop.send(());
                };
                tokio::join!(kept, stopper);
            }
        };
        let recording = async {
            hear(&mut observer, 20_000).await;
            recorder
                .record_from(Duration::from_secs(2), pending(), started)
                .await
        };

        let ((), result) = tokio::time::timeout(WAIT, async { tokio::join!(owner, recording) })
            .await
            .expect("the recording must not wait for its own limit");

        assert_eq!(
            result.expect("success").pcm.len(),
            20_000,
            "dropped: {is_dropped}"
        );
    }
}

#[tokio::test]
async fn the_end_of_speech_stops_a_recording_that_reads_from_the_owner() {
    let (fake, recorder) = Fake::running(&format!(
        "{}\ncat \"$0.speech\"\nhead -c 64000 /dev/zero\nexec sleep 30",
        wait_for_go()
    ));
    let speech: &[u8] = include_bytes!("fixtures/speech_16k_mono_s16le.raw");
    fs::write(fake.path(".speech"), speech).expect("speech should write");

    with_owner(&recorder, async {
        until("the owner runs", || fake.starts() == 1).await;
        let silence = speech_ended(recorder.tap());
        let recording = recorder.record(silence, unobserved());
        let (recording, ()) = tokio::join!(recording, async { fake.go() });

        let length = recording.expect("success").pcm.len();
        assert!(length > speech.len() / 2, "{length}");
    })
    .await;
}

/// The end-of-speech rule skips the first chunk of a recording from the past.
#[tokio::test]
async fn the_past_part_is_tapped_first_and_as_one_chunk() {
    let (fake, recorder) = Fake::running(&format!(
        "head -c 64000 /dev/zero\n{}\n{STREAM}",
        wait_for_go()
    ));
    let mut observer = recorder.observe();

    with_owner(&recorder, async {
        hear(&mut observer, 64_000).await;
        let mut tap = recorder.tap();
        let recording = recorder.record_from(
            Duration::from_secs(2),
            async {
                let past = tap.recv().await.expect("the tap stays open");
                assert_eq!(past.len(), 64_000);
                fake.go();
                tapped(&mut tap, 2).await;
            },
            unobserved(),
        );
        recording.await.expect("the recording succeeds");
    })
    .await;
}

#[tokio::test]
async fn the_microphone_is_open_exactly_while_the_owners_recorder_runs() {
    let (_fake, recorder) = Fake::running(STREAM);
    let mut observer = recorder.observe();
    assert!(!recorder.is_open());

    with_owner(&recorder, async {
        hear(&mut observer, 2).await;
        assert!(recorder.is_open());
    })
    .await;

    assert!(!recorder.is_open());
}
