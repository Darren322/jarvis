use std::time::Duration;

use tokio::time::timeout;

use super::*;
use crate::{
    clients::speech_to_text::SpeechToText,
    config::SpeechToTextConfig,
    features::listening::{Listener, Recorder},
    features::wake_word::{self, WakeWordError, pretend::MarkDetector},
    storage::ConversationArchive,
};

const WAIT: Duration = Duration::from_secs(5);
/// For showing that nothing more is sent.
const A_WHILE: Duration = Duration::from_millis(50);

#[tokio::test(start_paused = true)]
async fn nothing_is_sent_before_the_first_status_and_each_publication_is_sent() {
    let (published, status) = watch::channel(None);
    let (to_orb, mut sent) = mpsc::channel(8);
    let publishing = tokio::spawn(publish_status(status, to_orb));
    let said = |status| Some(ToOrb::WakeWord { status });

    assert!(timeout(A_WHILE, sent.recv()).await.is_err());
    for (now, wire) in [
        (WakeWordStatus::On, OnWire::On),
        // The same again is the answer to a request that changed nothing.
        (WakeWordStatus::On, OnWire::On),
        (WakeWordStatus::Off, OnWire::Off),
        (WakeWordStatus::Failed, OnWire::Failed),
    ] {
        published.send_replace(Some(now));
        assert_eq!(timeout(WAIT, sent.recv()).await, Ok(said(wire)));
    }
    assert!(timeout(A_WHILE, sent.recv()).await.is_err());

    drop(published);
    timeout(WAIT, publishing)
        .await
        .expect("it ends with the service")
        .expect("it does not panic");
}

/// "Failed, a tap, failed again", as the screen sees it: through the real
/// service, with a detector that cannot be loaded.
#[tokio::test]
async fn a_tap_reaches_the_service_and_is_answered_even_when_nothing_changes() {
    let dir = tempfile::tempdir().expect("temporary directory should open");
    let repository = ConversationArchive::open(dir.path().join("jarvis.sqlite3"))
        .await
        .expect("the archive opens")
        .wake_word_repository();
    let config = SpeechToTextConfig {
        base_url: "http://127.0.0.1:1/v1".to_owned(),
        model: "whisper-test".to_owned(),
        capture_device: "test-device".to_owned(),
    };
    let listener = Listener::new(
        Recorder::new("test-device", "/nonexistent/arecord"),
        SpeechToText::new(&config).expect("a localhost URL is allowed"),
    );
    let (calls, service) = wake_word::calls();
    let switch = calls.switch_handle().expect("there is a wake word");
    let (tap, taps) = mpsc::channel(1);
    let (to_orb, mut sent) = mpsc::channel(8);
    let warnings = std::cell::Cell::new(0);
    let load = async || Err::<MarkDetector, _>(WakeWordError::Stopped);
    let failed = Some(ToOrb::WakeWord {
        status: OnWire::Failed,
    });

    let screen = async {
        assert_eq!(sent.recv().await, failed);
        tap.send(WakeWordSwitch::On)
            .await
            .expect("taps are passed on");
        assert_eq!(sent.recv().await, failed);
        assert_eq!(warnings.get(), 2, "one warning a try");
    };
    let serving = async {
        tokio::join!(
            service.run(load, &listener, Some(repository), |_| {
                warnings.set(warnings.get() + 1);
            }),
            serve_wake_word(taps, switch, to_orb),
        );
    };
    timeout(WAIT, async {
        tokio::select! {
            () = serving => {}
            () = screen => {}
        }
    })
    .await
    .expect("the test should end");
}
