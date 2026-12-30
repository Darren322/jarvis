use super::*;
// Through the module's re-export, the path ticket 07 will use.
use crate::features::listening::speech_ended;
use std::{pin::pin, time::Duration};
use tokio::time::timeout;

/// Real synthetic speech (macOS `say`, not a person): 2 s of 16 kHz mono S16_LE.
const SPEECH: &[u8] = include_bytes!("fixtures/speech_16k_mono_s16le.raw");
const WAIT: Duration = Duration::from_secs(1);

fn silence(milliseconds: usize) -> Vec<u8> {
    vec![0; milliseconds * 32]
}

/// Feeds `frames` and returns the index of the frame that ended it, if any.
fn first_end(frames: &[bool]) -> Option<usize> {
    let mut state = SpeechEnd::new();
    frames.iter().position(|&is_speech| state.push(is_speech))
}

fn frames(speech: u32, silent: u32) -> Vec<bool> {
    let mut all = vec![true; speech as usize];
    all.extend(vec![false; silent as usize]);
    all
}

#[test]
fn the_silence_length_ends_the_recording_at_its_first_frame_and_not_before() {
    // 1000 ms is 62.5 frames of 16 ms, rounded up to 63 (1008 ms).
    // (name, speech frames, silent frames, expected ending frame index)
    let cases = [
        ("62 silent frames", 6, 62, None),
        ("63 silent frames", 6, 63, Some(68)),
    ];
    for (name, speech, silent, expected) in cases {
        assert_eq!(first_end(&frames(speech, silent)), expected, "{name}");
    }
}

#[test]
fn the_minimum_speech_length_arms_the_stop_at_its_first_frame_and_not_before() {
    // Plenty of silence after, so only whether speech counted decides the result.
    // (name, speech frames, whether the recording ends)
    let cases = [
        ("5 speech frames (80 ms)", 5, false),
        ("6 speech frames (96 ms)", 6, true),
    ];
    for (name, speech, ends) in cases {
        let end = first_end(&frames(speech, 200));
        assert_eq!(end.is_some(), ends, "{name}");
    }
}

#[test]
fn silence_only_never_ends_the_recording() {
    assert_eq!(first_end(&frames(0, 630)), None);
}

#[test]
fn speech_then_silence_ends_the_recording() {
    assert!(first_end(&frames(50, 63)).is_some());
}

#[test]
fn speech_a_short_pause_then_speech_does_not_end_the_recording() {
    let mut all = frames(20, 62);
    all.extend(frames(20, 62));
    assert_eq!(first_end(&all), None);
}

#[test]
fn a_blip_before_real_speech_does_not_arm_the_stop() {
    // Short bursts separated by silence, each under the minimum, then a long silence.
    let mut all = Vec::new();
    for _ in 0..5 {
        all.extend(frames(5, 1));
    }
    all.extend(frames(0, 126));
    assert_eq!(first_end(&all), None);
}

fn send_all(tx: &broadcast::Sender<AudioChunk>, pcm: &[u8], chunk_bytes: usize) {
    for chunk in pcm.chunks(chunk_bytes) {
        tx.send(chunk.into()).unwrap();
    }
}

/// Runs the real future over `pcm` cut into `chunk_bytes` pieces; true if it completed.
async fn completes(pcm: &[u8], chunk_bytes: usize) -> bool {
    let (tx, rx) = broadcast::channel(1024);
    send_all(&tx, pcm, chunk_bytes);
    timeout(WAIT, speech_ended(rx)).await.is_ok()
}

#[test]
fn the_speech_fixture_is_two_seconds_of_whole_samples() {
    assert_eq!(SPEECH.len(), 64_000);
}

#[tokio::test(start_paused = true)]
async fn digital_silence_never_completes() {
    assert!(!completes(&silence(5_000), 4096).await);
}

#[tokio::test(start_paused = true)]
async fn speech_then_silence_completes() {
    let pcm = [SPEECH, &silence(1_500)].concat();
    assert!(completes(&pcm, 4096).await);
}

#[tokio::test(start_paused = true)]
async fn speech_then_less_than_the_silence_length_does_not_complete() {
    let pcm = [SPEECH, &silence(900)].concat();
    assert!(!completes(&pcm, 4096).await);
}

#[tokio::test(start_paused = true)]
async fn speech_a_short_pause_then_speech_does_not_complete() {
    let pcm = [SPEECH, &silence(500), SPEECH, &silence(500)].concat();
    assert!(!completes(&pcm, 4096).await);
}

#[tokio::test(start_paused = true)]
async fn chunk_sizes_that_do_not_divide_into_frames_give_the_same_result() {
    let pcm = [SPEECH, &silence(1_500)].concat();
    for chunk_bytes in [130, 666, 1000, 4098] {
        assert!(completes(&pcm, chunk_bytes).await, "{chunk_bytes}");
        let short = [SPEECH, &silence(900)].concat();
        assert!(!completes(&short, chunk_bytes).await, "{chunk_bytes}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_lagged_tap_does_not_end_it_and_it_keeps_listening() {
    let (tx, rx) = broadcast::channel(4);
    let stop = speech_ended(rx);
    let mut stop = pin!(stop);
    // Ten chunks into a four-chunk channel: the receiver lags.
    send_all(&tx, &silence(1_000), 3200);
    assert!(timeout(WAIT, &mut stop).await.is_err());
    send_all(&tx, SPEECH, SPEECH.len());
    send_all(&tx, &silence(1_500), 48_000);
    assert!(timeout(WAIT, &mut stop).await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn a_closed_tap_never_completes_it() {
    let (tx, rx) = broadcast::channel(1024);
    send_all(&tx, SPEECH, 4096);
    send_all(&tx, &silence(500), 4096);
    drop(tx);
    assert!(
        timeout(Duration::from_secs(60), speech_ended(rx))
            .await
            .is_err()
    );
}

const fn ms(milliseconds: u64) -> Duration {
    Duration::from_millis(milliseconds)
}

#[test]
fn speech_is_in_time_only_when_it_starts_before_the_limit() {
    // (when speech started, or how far it has not, the limit, too late)
    let cases = [
        (ms(699), ms(700), false),
        (ms(700), ms(700), true),
        (ms(4_999), ms(5_000), false),
        (ms(5_000), ms(5_000), true),
    ];
    for (onset, within, too_late) in cases {
        assert_eq!(is_too_late(onset, within), too_late, "{onset:?} {within:?}");
    }
}

/// What the watcher makes of `chunks`; `None` while it still waits.
async fn watched(
    chunks: &[&[u8]],
    within: Duration,
    name_tail: Option<Duration>,
) -> Option<Speech> {
    let (tx, rx) = broadcast::channel(1024);
    for chunk in chunks {
        tx.send(AudioChunk::from(*chunk)).unwrap();
    }
    timeout(WAIT, watch_speech(rx, Some(within), name_tail))
        .await
        .ok()
}

#[tokio::test(start_paused = true)]
async fn speech_that_starts_in_time_is_heard_to_its_end_and_later_speech_is_not_waited_for() {
    // (silence before the speech, the limit, what comes of it)
    let cases = [
        (0, 700, Speech::Ended),
        (500, 700, Speech::Ended),
        (900, 700, Speech::NeverBegan),
        (4_800, 5_000, Speech::Ended),
        (5_200, 5_000, Speech::NeverBegan),
    ];
    for (before, within, expected) in cases {
        let pcm = [&silence(before), SPEECH, &silence(1_500)].concat();
        let came = watched(&[&pcm], ms(within), None).await;
        assert_eq!(came, Some(expected), "{before} ms of silence, {within}");
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_is_decided_until_the_limit_has_been_heard() {
    assert_eq!(watched(&[&silence(650)], ms(700), None).await, None);
    assert_eq!(
        watched(&[&silence(720)], ms(700), None).await,
        Some(Speech::NeverBegan)
    );
}

#[tokio::test(start_paused = true)]
async fn speech_in_the_past_part_counts_for_nothing() {
    let past = [SPEECH, &silence(200)].concat();

    let came = watched(&[&past, &silence(1_500)], ms(700), Some(ms(0))).await;

    // Counted, it would have ended the recording: speech, then a second of silence.
    assert_eq!(came, Some(Speech::NeverBegan));
}

#[tokio::test(start_paused = true)]
async fn speech_that_goes_on_past_the_past_part_is_in_time() {
    let (past, rest) = SPEECH.split_at(32_000);

    let came = watched(&[past, rest, &silence(1_500)], ms(700), Some(ms(0))).await;

    assert_eq!(came, Some(Speech::Ended));
}

/// The name can go on for a moment after the wake: that is no question.
#[tokio::test(start_paused = true)]
async fn speech_that_ends_with_the_name_is_no_question_and_speech_that_goes_on_is() {
    // The clip is speech from its first frame on.
    let bytes = |milliseconds: usize| milliseconds * 32;
    let past = &SPEECH[..bytes(1_000)];
    // (how much of the speech comes after the wake, what comes of it)
    let cases = [(288, Speech::NeverBegan), (900, Speech::Ended)];
    for (after, expected) in cases {
        let rest = &SPEECH[bytes(1_000)..bytes(1_000 + after)];
        let sound = [rest, &silence(1_500)].concat();
        let came = watched(&[past, &sound], ms(700), Some(ms(300))).await;
        assert_eq!(came, Some(expected), "{after} ms");
    }
    // Without the tail the short one would count: this is what the tail is for.
    let sound = [&SPEECH[bytes(1_000)..bytes(1_288)], &silence(1_500)].concat();
    let came = watched(&[past, &sound], ms(700), Some(ms(0))).await;
    assert_eq!(came, Some(Speech::Ended));
}
