use std::{future::Future, pin::pin, time::Duration};

use tokio::time::{sleep, timeout};

use super::*;
use crate::{
    clients::speech_to_text::SpeechToText,
    config::SpeechToTextConfig,
    features::listening::{Listener, Observer, Sound},
    features::wake_word::pretend::{Asked, Log, MarkDetector, PretendMic, breakage, name, quiet},
};

const WAIT: Duration = Duration::from_secs(10);
/// For showing that something does not happen.
const A_WHILE: Duration = Duration::from_millis(200);

fn listener(mic: &PretendMic) -> Listener {
    let config = SpeechToTextConfig {
        base_url: "http://127.0.0.1:1/v1".to_owned(),
        model: "whisper-test".to_owned(),
        capture_device: "test-device".to_owned(),
    };
    Listener::new(
        mic.recorder(),
        SpeechToText::new(&config).expect("a localhost URL is allowed"),
    )
}

/// Runs `body` beside the service with a scripted detector.
async fn with_service(listener: &Listener, body: impl AsyncFnOnce(&mut Calls, &Log)) {
    let (mut calls, service) = calls();
    let (detector, log) = MarkDetector::new();
    let serving = async {
        service
            .run(async { Ok::<_, WakeWordError>(detector) }, listener)
            .await;
        std::future::pending::<()>().await;
    };
    timeout(WAIT, async {
        tokio::select! {
            () = serving => {}
            () = body(&mut calls, &log) => {}
        }
    })
    .await
    .expect("the test should end");
}

/// Whether `call` completes soon.
async fn comes(call: impl Future<Output = NameHeard>) -> bool {
    timeout(A_WHILE, call).await.is_ok()
}

/// Waits until the open microphone has passed on a chunk that `is_it` accepts.
async fn heard(observer: &mut Observer, is_it: impl Fn(&Sound) -> bool) {
    loop {
        let sound = observer.next().await.expect("the recorder is alive");
        if is_it(&sound) {
            return;
        }
    }
}

fn asked(log: &Log) -> Vec<Asked> {
    log.lock().unwrap().clone()
}

async fn until(mut is_so: impl FnMut() -> bool) {
    while !is_so() {
        sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn the_detector_is_fed_only_while_somebody_waits_and_begins_afresh_each_time() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    with_service(&listener, async |calls, log| {
        let mut observer = listener.observe();
        mic.play(&name()).await;
        heard(&mut observer, |_| true).await;
        sleep(A_WHILE).await;
        assert_eq!(asked(log), [], "nobody waits yet");

        // The name said before is not heard now.
        assert!(!comes(calls.next()).await);
        assert_eq!(asked(log), [Asked::BeginAfresh]);

        let mut call = pin!(calls.next());
        assert!(!comes(&mut call).await);
        mic.play(&name()).await;
        assert!(comes(&mut call).await);
        let so_far = asked(log);
        assert_eq!(so_far[..2], [Asked::BeginAfresh, Asked::BeginAfresh]);

        // Taken: nobody waits, so nothing more is fed.
        sleep(A_WHILE).await;
        let fed = asked(log).len();
        mic.play(&quiet(200)).await;
        heard(&mut observer, |_| true).await;
        sleep(A_WHILE).await;
        assert_eq!(asked(log).len(), fed);
    })
    .await;
}

#[tokio::test]
async fn the_feeding_goes_on_while_the_waiter_is_not_polled() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    with_service(&listener, async |calls, log| {
        let mut call = pin!(calls.next());
        // Polled once, so that it waits, and then left alone.
        assert!(!comes(&mut call).await);

        for _ in 0..100 {
            mic.play(&quiet(100)).await;
        }
        mic.play(&name()).await;
        until(|| asked(log).contains(&Asked::Fed { has_name: true })).await;

        assert!(comes(&mut call).await, "the call was kept for it");
    })
    .await;
}

#[tokio::test]
async fn lost_sound_begins_the_detector_afresh() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    with_service(&listener, async |calls, log| {
        let mut observer = listener.observe();
        let mut call = pin!(calls.next());
        assert!(!comes(&mut call).await);
        mic.play(&quiet(100)).await;
        until(|| asked(log).len() > 1).await;

        mic.unplug();
        heard(&mut observer, |sound| matches!(sound, Sound::Lost)).await;

        until(|| asked(log).last() == Some(&Asked::BeginAfresh)).await;
    })
    .await;
}

#[tokio::test]
async fn a_detector_that_fails_closes_the_microphone_and_no_call_comes() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    with_service(&listener, async |calls, _log| {
        {
            let mut call = pin!(calls.next());
            assert!(!comes(&mut call).await);
            mic.play(&breakage()).await;

            // Sooner than the owner would give up on a silent recorder by itself.
            timeout(Duration::from_secs(2), until(|| !listener.is_open()))
                .await
                .expect("the microphone is closed at once");

            assert!(!comes(&mut call).await);
        }
        assert!(!comes(calls.next()).await, "nor later");
        assert_eq!(mic.starts(), 1, "the recorder is not started again");
    })
    .await;
}

#[tokio::test]
async fn a_detector_that_cannot_be_loaded_never_opens_the_microphone() {
    let mic = PretendMic::new();
    let listener = listener(&mic);
    let (mut calls, service) = calls();
    let failed = async { Err::<MarkDetector, _>(WakeWordError::Stopped) };

    timeout(WAIT, service.run(failed, &listener))
        .await
        .expect("it gives up at once");

    assert!(!comes(calls.next()).await);
    assert_eq!(mic.starts(), 0);
}

#[tokio::test]
async fn without_the_setting_no_call_ever_comes() {
    assert!(!comes(Calls::none().next()).await);
}

#[tokio::test]
async fn a_call_is_logged_with_its_score_alone() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    with_service(&listener, async |calls, _log| {
        let mut call = pin!(calls.next());
        assert!(!comes(&mut call).await);
        mic.play(&name()).await;

        // The scripted detector scores 0.9.
        assert_eq!(call.await.to_string(), "Heard the name, score 0.900.");
    })
    .await;
}
