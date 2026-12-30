use std::{fs, path::PathBuf, sync::mpsc as std_mpsc, time::Duration};

use tokio::time::timeout;

use super::{frames::FRAME_SAMPLES, *};
use crate::error_chain::error_chain;

/// Real time: the detector runs on its own thread, which a paused clock ignores.
const PATIENCE: Duration = Duration::from_secs(5);

/// What the fake models were asked to do.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    /// Score a frame that began with this sample.
    Frame(i16),
    Reset,
}

/// Stands in for the models: a frame's score is its first sample in thousandths,
/// and a negative sample makes them fail.
struct Fake {
    asked: std_mpsc::Sender<Asked>,
    /// When given, each score waits for one message, or for the sender to go.
    gate: Option<std_mpsc::Receiver<()>>,
}

impl ScoreFrames for Fake {
    fn score(&mut self, frame: &Frame) -> Result<f32, WakeWordError> {
        let _ = self.asked.send(Asked::Frame(frame[0]));
        if let Some(gate) = &self.gate {
            let _ = gate.recv();
        }
        if frame[0] < 0 {
            return Err(WakeWordError::Unusable {
                model: "fake",
                values: 0,
            });
        }
        Ok(f32::from(frame[0]) / 1000.0)
    }

    fn reset(&mut self) {
        let _ = self.asked.send(Asked::Reset);
    }
}

fn detector(gate: Option<std_mpsc::Receiver<()>>) -> (WakeWord, std_mpsc::Receiver<Asked>) {
    let (asked, told) = std_mpsc::channel();
    (WakeWord::start(Fake { asked, gate }).unwrap(), told)
}

/// `samples` samples, all `value`.
fn sound(value: i16, samples: usize) -> AudioChunk {
    value.to_le_bytes().repeat(samples).into()
}

fn frame(value: i16) -> AudioChunk {
    sound(value, FRAME_SAMPLES)
}

fn next(told: &std_mpsc::Receiver<Asked>) -> Asked {
    told.recv_timeout(PATIENCE).expect("the models were asked")
}

/// Waits for a wake that is due, however busy the machine is.
async fn wakes(wake_word: &mut WakeWord) {
    timeout(PATIENCE, wake_word.wake())
        .await
        .expect("a wake")
        .expect("the detector runs");
}

/// Whether a wake is waiting or arrives at once. For showing that none does.
async fn woke(wake_word: &mut WakeWord) -> bool {
    match timeout(Duration::from_millis(100), wake_word.wake()).await {
        Ok(result) => {
            result.expect("the detector runs");
            true
        }
        Err(_) => false,
    }
}

#[tokio::test]
async fn frames_are_scored_one_at_a_time_in_the_order_heard() {
    let (wake_word, told) = detector(None);

    wake_word.feed(sound(1, FRAME_SAMPLES + 10));
    wake_word.feed(sound(2, 2 * FRAME_SAMPLES - 10));
    wake_word.feed(frame(3));

    let asked: Vec<Asked> = (0..4).map(|_| next(&told)).collect();
    assert_eq!(
        asked,
        [
            Asked::Frame(1),
            Asked::Frame(1),
            Asked::Frame(2),
            Asked::Frame(3)
        ]
    );
}

#[tokio::test]
async fn a_wake_nobody_waited_for_is_kept_and_a_dropped_wait_loses_nothing() {
    let (mut wake_word, told) = detector(None);

    assert!(!woke(&mut wake_word).await, "nothing was said");
    wake_word.feed(frame(900));
    wake_word.feed(frame(1));
    // The second frame is asked for only once the first one's wake was sent.
    assert_eq!(next(&told), Asked::Frame(900));
    assert_eq!(next(&told), Asked::Frame(1));

    wakes(&mut wake_word).await;
    assert!(!woke(&mut wake_word).await, "one call is one wake");
}

#[tokio::test]
async fn beginning_afresh_drops_queued_sound_the_part_frame_and_the_score_under_way() {
    let (gate, permits) = std_mpsc::channel();
    let (mut wake_word, told) = detector(Some(permits));
    wake_word.feed(sound(900, FRAME_SAMPLES + FRAME_SAMPLES / 2));
    assert_eq!(next(&told), Asked::Frame(900));
    wake_word.feed(frame(2));

    wake_word.begin_afresh();
    wake_word.feed(frame(3));
    drop(gate);

    assert_eq!(next(&told), Asked::Reset);
    assert_eq!(
        next(&told),
        Asked::Frame(3),
        "not 900, the part frame, or 2"
    );
    assert!(!woke(&mut wake_word).await, "the score of 900 was too late");
}

#[tokio::test]
async fn beginning_afresh_drops_a_wake_not_yet_taken_and_is_ready_to_wake_again() {
    let (mut wake_word, told) = detector(None);
    wake_word.feed(frame(900));
    wake_word.feed(frame(1));
    assert_eq!(next(&told), Asked::Frame(900));
    assert_eq!(next(&told), Asked::Frame(1));

    wake_word.begin_afresh();

    assert!(!woke(&mut wake_word).await);
    wake_word.feed(frame(900));
    // No low frames are needed first.
    wakes(&mut wake_word).await;
}

#[tokio::test]
async fn sound_that_finds_the_queue_full_is_lost_and_the_detector_begins_afresh() {
    for extra in [0, 1] {
        let (gate, permits) = std_mpsc::channel();
        let (wake_word, told) = detector(Some(permits));
        wake_word.feed(frame(1));
        assert_eq!(next(&told), Asked::Frame(1), "the queue is now empty");

        for _ in 0..QUEUED_CHUNKS + extra {
            wake_word.feed(frame(2));
        }
        drop(gate);

        if extra == 0 {
            for _ in 0..QUEUED_CHUNKS {
                assert_eq!(next(&told), Asked::Frame(2), "a full queue holds all");
            }
        } else {
            // Nothing may be fed until the thread has been through the queue,
            // or that sound could be the one that finds it full.
            assert_eq!(
                told.recv_timeout(Duration::from_millis(200)),
                Err(std_mpsc::RecvTimeoutError::Timeout),
                "one chunk too many, and all that waited is thrown away"
            );
            wake_word.feed(frame(3));
            assert_eq!(next(&told), Asked::Reset);
            assert_eq!(next(&told), Asked::Frame(3));
        }
    }
}

#[tokio::test]
async fn models_that_fail_are_told_once_and_then_the_detector_is_stopped() {
    let (mut wake_word, _told) = detector(None);
    wake_word.feed(frame(-1));

    let first = timeout(PATIENCE, wake_word.wake()).await.unwrap();
    let second = timeout(PATIENCE, wake_word.wake()).await.unwrap();
    wake_word.feed(frame(900));

    assert!(matches!(first, Err(WakeWordError::Unusable { .. })));
    assert!(matches!(second, Err(WakeWordError::Stopped)));
}

#[tokio::test]
async fn dropping_the_detector_ends_its_thread() {
    let (wake_word, told) = detector(None);

    drop(wake_word);

    // The fake, and with it this channel's sender, goes only with the thread.
    assert_eq!(
        told.recv_timeout(PATIENCE),
        Err(std_mpsc::RecvTimeoutError::Disconnected)
    );
}

#[tokio::test]
async fn a_missing_file_and_a_file_that_is_no_model_are_one_error_of_one_line() {
    let cases: [(&str, Option<&[u8]>); 4] = [
        ("missing", None),
        ("empty", Some(b"")),
        ("a web page", Some(b"<html><body>Not Found</body></html>\n")),
        (
            "half a download",
            Some(&[0x08, 0x07, 0x12, 0x07, 0x70, 0x79]),
        ),
    ];

    for (case, contents) in cases {
        let dir = tempfile::tempdir().unwrap();
        if let Some(contents) = contents {
            fs::write(dir.path().join("melspectrogram.onnx"), contents).unwrap();
        }

        let Err(error) = WakeWord::load(dir.path()).await else {
            panic!("{case}: loaded");
        };

        let line = error_chain(&error);
        assert!(
            matches!(&error, WakeWordError::Load { path, .. } if path.ends_with("melspectrogram.onnx")),
            "{case}: {line}"
        );
        assert!(!line.contains('\n'), "{case}: {line:?}");
    }
}

/// openWakeWord repeats itself only from here on: before it, the Python
/// reference holds random noise.
const WARM_UP_FRAMES: usize = 16;

fn setting(name: &str) -> PathBuf {
    std::env::var_os(name)
        .unwrap_or_else(|| panic!("set {name}"))
        .into()
}

#[tokio::test]
#[ignore = "needs the real models and reference clips: set JARVIS_WAKE_WORD_DIR and \
            JARVIS_WAKE_WORD_CLIPS (NAME.i16 and NAME.score), then \
            cargo test --release --locked --offline -- --ignored real_models --nocapture"]
async fn the_real_models_score_the_reference_clips_as_the_reference_does() {
    let dir = setting("JARVIS_WAKE_WORD_DIR");
    let mut clips: Vec<PathBuf> = fs::read_dir(setting("JARVIS_WAKE_WORD_CLIPS"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|x| x == "i16"))
        .collect();
    clips.sort();
    assert!(!clips.is_empty(), "no clips");

    let mut models = Models::load(&dir).unwrap();
    let (mut largest, mut largest_after_warm_up, mut frames_seen) = (0.0_f32, 0.0_f32, 0);
    let (mut wakers, mut seconds) = (0, 0.0);
    let began = std::time::Instant::now();
    let mut wakes = Vec::new();
    for clip in &clips {
        let pcm = fs::read(clip).unwrap();
        let reference: Vec<f32> = fs::read_to_string(clip.with_extension("score"))
            .unwrap()
            .lines()
            .map(|line| line.parse().unwrap())
            .collect();
        models.reset();
        let scores: Vec<f32> = Frames::default()
            .push(&pcm)
            .map(|frame| models.score(&frame).unwrap())
            .collect();

        assert_eq!(scores.len(), reference.len(), "{}", clip.display());
        assert_eq!(scores[..5], [0.0; 5], "openWakeWord says 0 after a start");
        for (at, (score, expected)) in scores.iter().zip(&reference).enumerate() {
            let difference = (score - expected).abs();
            largest = largest.max(difference);
            if at >= WARM_UP_FRAMES {
                largest_after_warm_up = largest_after_warm_up.max(difference);
            }
        }
        let peak = |scores: &[f32]| scores.iter().copied().fold(0.0_f32, f32::max);
        assert_eq!(
            peak(&scores) >= 0.5,
            peak(&reference) >= 0.5,
            "{}: {} against {}",
            clip.display(),
            peak(&scores),
            peak(&reference)
        );
        frames_seen += scores.len();
        wakers += usize::from(peak(&scores) >= 0.5);
        seconds += pcm.len() as f64 / 32_000.0;
        let mut rule = WakeRule::default();
        let rule_wakes = reference.iter().filter(|&&score| rule.hear(score)).count();
        wakes.push((clip, pcm, rule_wakes > 0));
    }
    println!(
        "{} clips, {frames_seen} frames, {wakers} at or over 0.5; largest difference {largest:.6}, \
         after warm-up {largest_after_warm_up:.6}; {:.1} ms per second of sound",
        clips.len(),
        began.elapsed().as_secs_f64() * 1000.0 / seconds
    );
    assert!(largest_after_warm_up <= 0.001);

    // The same clips through the public surface: thread, queue and wake.
    for (clip, pcm, expected) in wakes {
        let wake_word = WakeWord::load(&dir).await.unwrap();
        wake_word.feed(pcm.into());
        let WakeWord {
            sound, mut wakes, ..
        } = wake_word;
        drop(sound);
        let woke = timeout(Duration::from_secs(60), wakes.changed())
            .await
            .expect("the clip was scored")
            .is_ok();
        assert_eq!(woke, expected, "{}", clip.display());
    }

    // A real model in another's place is refused when it is loaded.
    let swapped = tempfile::tempdir().unwrap();
    for (from, to) in [
        ("melspectrogram.onnx", "melspectrogram.onnx"),
        ("hey_jarvis_v0.1.onnx", "embedding_model.onnx"),
        ("embedding_model.onnx", "hey_jarvis_v0.1.onnx"),
    ] {
        fs::copy(dir.join(from), swapped.path().join(to)).unwrap();
    }
    let Err(error) = WakeWord::load(swapped.path()).await else {
        panic!("loaded models in each other's places");
    };
    println!("swapped: {}", error_chain(&error));
}

#[tokio::test]
async fn a_wake_carries_the_score_that_woke_it() {
    let (mut wake_word, _told) = detector(None);

    wake_word.feed(frame(750));

    let score = timeout(PATIENCE, wake_word.wake()).await.unwrap().unwrap();
    assert!((score - 0.75).abs() < 1e-6, "{score}");
}
