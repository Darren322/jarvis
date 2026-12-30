use std::{
    cell::{Cell, RefCell},
    future::Future,
    path::PathBuf,
    pin::pin,
    sync::Arc,
    time::Duration,
};

use tempfile::TempDir;
use tokio::{
    sync::oneshot,
    time::{sleep, timeout},
};

use super::*;
use crate::{
    clients::speech_to_text::SpeechToText,
    config::SpeechToTextConfig,
    features::listening::{Listener, Observer, Recorder, Sound},
    features::wake_word::pretend::{Asked, Log, MarkDetector, PretendMic, breakage, name, quiet},
    storage::ConversationArchive,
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

/// What a test sets of the service beside it, and reads from it.
#[derive(Default)]
struct Pretence {
    log: Log,
    loads: Cell<usize>,
    load_fails: Cell<bool>,
    load_hangs: Cell<bool>,
    warnings: RefCell<Vec<String>>,
}

impl Pretence {
    fn warnings(&self) -> usize {
        self.warnings.borrow().len()
    }
}

/// An archive of its own, where the choice is kept.
struct Archive(TempDir);

impl Archive {
    fn new() -> Self {
        Self(tempfile::tempdir().expect("temporary directory should open"))
    }

    fn path(&self) -> PathBuf {
        self.0.path().join("jarvis.sqlite3")
    }

    async fn repository(&self) -> WakeWordRepository {
        ConversationArchive::open(self.path())
            .await
            .expect("the archive opens")
            .wake_word_repository()
    }

    async fn stored(&self) -> WakeWordSwitch {
        self.repository().await.stored().await.expect("it reads")
    }

    fn break_the_table(&self) {
        rusqlite::Connection::open(self.path())
            .expect("the archive opens")
            .execute_batch("DROP TABLE wake_word_switch")
            .expect("the table goes");
    }
}

/// What the test asks and reads, beside the loop's `Calls`.
struct Switch {
    handle: SwitchHandle,
    status: watch::Receiver<Option<WakeWordStatus>>,
}

impl Switch {
    async fn set(&self, wanted: WakeWordSwitch) -> Answer {
        self.handle.set(wanted).await.expect("the service answers")
    }

    async fn is(&mut self, status: WakeWordStatus) {
        self.status
            .wait_for(|now| *now == Some(status))
            .await
            .expect("the service is alive");
    }
}

/// Runs `body` beside the service, with a scripted detector.
async fn serve(
    pretence: &Pretence,
    listener: &Listener,
    repository: Option<WakeWordRepository>,
    first_sound_wait: Duration,
    body: impl AsyncFnOnce(&mut Calls, &mut Switch),
) {
    let (mut calls, mut service) = calls();
    service.first_sound_wait = first_sound_wait;
    let handle = calls.switch_handle().expect("there is a wake word");
    let mut switch = Switch {
        status: handle.status(),
        handle,
    };
    let load = async || {
        pretence.loads.set(pretence.loads.get() + 1);
        if pretence.load_hangs.get() {
            std::future::pending::<()>().await;
        }
        if pretence.load_fails.get() {
            Err(WakeWordError::Stopped)
        } else {
            Ok(MarkDetector::noting_in(&pretence.log))
        }
    };
    let serving = async {
        let warn = |line| pretence.warnings.borrow_mut().push(line);
        service.run(load, listener, repository, warn).await;
        std::future::pending::<()>().await;
    };
    timeout(WAIT, async {
        tokio::select! {
            () = serving => {}
            () = body(&mut calls, &mut switch) => {}
        }
    })
    .await
    .expect("the test should end");
}

/// [`serve`], with a new archive and nothing that fails.
async fn with_service(listener: &Listener, body: impl AsyncFnOnce(&mut Calls, &Log)) {
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    serve(
        &pretence,
        listener,
        repository,
        FIRST_SOUND_WAIT,
        async |calls, _| body(calls, &pretence.log).await,
    )
    .await;
}

/// Switches on and gives the microphone its first sound.
async fn switch_on(switch: &Switch, mic: &mut PretendMic) -> Answer {
    let sound = quiet(100);
    tokio::join!(switch.set(WakeWordSwitch::On), mic.play(&sound)).0
}

const fn answer(was: WakeWordStatus, now: WakeWordStatus) -> Answer {
    Answer {
        was: Some(was),
        now,
    }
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
async fn without_the_setting_no_call_ever_comes() {
    let mut calls = Calls::none();

    assert!(!comes(calls.next()).await);
    assert!(calls.switch_handle().is_none());
    assert!(calls.hold_the_microphone().is_none());
    assert_eq!(calls.switch(WakeWordSwitch::On).await, Switched::NotSetUp);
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

/// Off closes the microphone, and the wait the loop was already in hears the
/// name once it is on again.
#[tokio::test]
async fn off_leaves_no_recorder_and_the_same_wait_hears_him_again_once_on() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    serve(
        &pretence,
        &listener,
        repository,
        FIRST_SOUND_WAIT,
        async |calls, switch| {
            let mut call = pin!(calls.next());
            assert!(!comes(&mut call).await);
            mic.play(&quiet(100)).await;
            switch.is(WakeWordStatus::On).await;
            assert_eq!(mic.running(), 1);

            assert_eq!(
                switch.set(WakeWordSwitch::Off).await,
                answer(WakeWordStatus::On, WakeWordStatus::Off)
            );
            assert_eq!(mic.running(), 0, "the recorder has ended");
            assert!(!listener.is_open());
            assert_eq!(archive.stored().await, WakeWordSwitch::Off);
            mic.unplug();
            assert!(!comes(&mut call).await);
            assert_eq!(mic.starts(), 1);

            assert_eq!(
                switch_on(switch, &mut mic).await,
                answer(WakeWordStatus::Off, WakeWordStatus::On)
            );
            assert_eq!(archive.stored().await, WakeWordSwitch::On);
            mic.play(&name()).await;
            assert!(comes(&mut call).await);
        },
    )
    .await;
    assert_eq!(
        pretence.loads.get(),
        2,
        "the detector went with the microphone"
    );
    assert_eq!(pretence.warnings(), 0);
}

#[tokio::test]
async fn asked_for_what_is_so_the_status_is_published_again() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    serve(
        &pretence,
        &listener,
        repository,
        FIRST_SOUND_WAIT,
        async |_, switch| {
            mic.play(&quiet(100)).await;
            switch.is(WakeWordStatus::On).await;
            for (wanted, status) in [
                (WakeWordSwitch::On, WakeWordStatus::On),
                (WakeWordSwitch::Off, WakeWordStatus::Off),
            ] {
                switch.set(wanted).await;
                switch.status.mark_unchanged();

                assert_eq!(switch.set(wanted).await, answer(status, status));
                assert!(switch.status.has_changed().expect("alive"), "{wanted:?}");
            }
        },
    )
    .await;
    assert_eq!(mic.starts(), 1);
}

#[tokio::test]
async fn switched_off_before_a_restart_nothing_is_loaded_or_opened() {
    let mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = archive.repository().await;
    repository
        .store(WakeWordSwitch::Off)
        .await
        .expect("it is stored");

    serve(
        &pretence,
        &listener,
        Some(repository),
        FIRST_SOUND_WAIT,
        async |calls, switch| {
            switch.is(WakeWordStatus::Off).await;
            assert!(!comes(calls.next()).await);
        },
    )
    .await;

    assert_eq!((pretence.loads.get(), mic.starts()), (0, 0));
}

#[tokio::test]
async fn a_detector_that_cannot_be_loaded_is_tried_again_at_each_switch_with_one_warning() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    pretence.load_fails.set(true);
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    serve(
        &pretence,
        &listener,
        repository,
        FIRST_SOUND_WAIT,
        async |_, switch| {
            switch.is(WakeWordStatus::Failed).await;
            assert_eq!((pretence.loads.get(), pretence.warnings()), (1, 1));

            for tries in 2..=3 {
                assert_eq!(
                    switch.set(WakeWordSwitch::On).await,
                    answer(WakeWordStatus::Failed, WakeWordStatus::Failed)
                );
                assert_eq!((pretence.loads.get(), pretence.warnings()), (tries, tries));
            }
            assert_eq!(mic.starts(), 0, "the microphone never opened");

            pretence.load_fails.set(false);
            assert_eq!(
                switch_on(switch, &mut mic).await,
                answer(WakeWordStatus::Failed, WakeWordStatus::On)
            );
            assert_eq!(pretence.warnings(), 3);
        },
    )
    .await;
}

#[tokio::test]
async fn a_detector_that_stops_working_closes_the_microphone_until_switched_on() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    serve(
        &pretence,
        &listener,
        repository,
        FIRST_SOUND_WAIT,
        async |calls, switch| {
            let mut call = pin!(calls.next());
            assert!(!comes(&mut call).await);
            mic.play(&breakage()).await;

            switch.is(WakeWordStatus::Failed).await;
            assert!(!listener.is_open());
            assert_eq!(mic.running(), 0);
            assert_eq!(pretence.warnings(), 1);
            assert!(!comes(&mut call).await);
            assert_eq!(mic.starts(), 1, "the recorder is not started again");

            mic.unplug();
            switch_on(switch, &mut mic).await;
            mic.play(&name()).await;
            assert!(comes(&mut call).await);
        },
    )
    .await;
}

#[tokio::test]
async fn a_recorder_that_goes_down_is_failed_until_it_gives_sound_again() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    serve(
        &pretence,
        &listener,
        repository,
        FIRST_SOUND_WAIT,
        async |_, switch| {
            mic.play(&quiet(100)).await;
            switch.is(WakeWordStatus::On).await;

            mic.unplug();
            switch.is(WakeWordStatus::Failed).await;

            mic.play(&quiet(100)).await;
            switch.is(WakeWordStatus::On).await;
        },
    )
    .await;
    assert_eq!((pretence.loads.get(), pretence.warnings()), (1, 0));
}

#[tokio::test]
async fn nothing_is_said_before_the_first_sound_and_failed_when_none_comes() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    let wait = Duration::from_millis(600);
    serve(&pretence, &listener, repository, wait, async |_, switch| {
        sleep(wait / 3).await;
        assert_eq!(*switch.status.borrow(), None);

        switch.is(WakeWordStatus::Failed).await;
        mic.play(&quiet(100)).await;
        switch.is(WakeWordStatus::On).await;
    })
    .await;
}

#[tokio::test]
async fn switched_on_while_the_recorder_is_down_he_tries_again_at_once() {
    let mic = PretendMic::new();
    let config = SpeechToTextConfig {
        base_url: "http://127.0.0.1:1/v1".to_owned(),
        model: "whisper-test".to_owned(),
        capture_device: "test-device".to_owned(),
    };
    let listener = Listener::new(
        Recorder::new("test-device", "/nonexistent/arecord"),
        SpeechToText::new(&config).expect("a localhost URL is allowed"),
    );
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    serve(
        &pretence,
        &listener,
        repository,
        A_WHILE,
        async |_, switch| {
            switch.is(WakeWordStatus::Failed).await;

            assert_eq!(
                switch.set(WakeWordSwitch::On).await,
                answer(WakeWordStatus::Failed, WakeWordStatus::Failed)
            );
            assert_eq!(pretence.loads.get(), 2);
        },
    )
    .await;
    drop(mic);
}

#[tokio::test]
async fn switched_off_while_the_detector_loads_the_microphone_never_opens() {
    let mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    pretence.load_hangs.set(true);
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    serve(
        &pretence,
        &listener,
        repository,
        FIRST_SOUND_WAIT,
        async |_, switch| {
            let off = switch.set(WakeWordSwitch::Off).await;
            assert_eq!(off.now, WakeWordStatus::Off);
        },
    )
    .await;
    assert_eq!(mic.starts(), 0);
}

/// What can hold the microphone: a call that was taken, a call that was sent
/// and not yet taken, and a recording the loop started itself.
#[derive(Clone, Copy, Debug)]
enum Holder {
    CallTaken,
    CallNotYetTaken,
    Recording,
}

#[tokio::test]
async fn off_closes_the_microphone_only_once_nothing_records_from_it() {
    for holder in [
        Holder::CallTaken,
        Holder::CallNotYetTaken,
        Holder::Recording,
    ] {
        let mut mic = PretendMic::new();
        let listener = listener(&mic);
        let pretence = Pretence::default();
        let archive = Archive::new();
        let repository = Some(archive.repository().await);
        serve(
            &pretence,
            &listener,
            repository,
            FIRST_SOUND_WAIT,
            async |calls, switch| {
                mic.play(&quiet(100)).await;
                switch.is(WakeWordStatus::On).await;
                let hold = match holder {
                    Holder::Recording => calls.hold_the_microphone(),
                    Holder::CallTaken | Holder::CallNotYetTaken => None,
                };
                let mut call = Box::pin(calls.next());
                let mut heard = None;
                if !matches!(holder, Holder::Recording) {
                    assert!(!comes(&mut call).await);
                    mic.play(&name()).await;
                    until(|| {
                        pretence
                            .log
                            .lock()
                            .unwrap()
                            .contains(&Asked::Fed { has_name: true })
                    })
                    .await;
                    sleep(A_WHILE).await;
                }
                if matches!(holder, Holder::CallTaken) {
                    heard = Some(call.as_mut().await);
                }

                let mut off = pin!(switch.set(WakeWordSwitch::Off));
                assert!(timeout(A_WHILE, &mut off).await.is_err(), "{holder:?}");
                assert_eq!(*switch.status.borrow(), Some(WakeWordStatus::On));
                assert_eq!(mic.running(), 1, "{holder:?}");

                if matches!(holder, Holder::CallNotYetTaken) {
                    heard = Some(call.as_mut().await);
                }
                drop((hold, heard));
                assert_eq!(off.await.now, WakeWordStatus::Off, "{holder:?}");
                assert_eq!(mic.running(), 0, "{holder:?}");
            },
        )
        .await;
    }
}

#[tokio::test]
async fn a_recording_with_its_own_recorder_does_not_make_switching_on_fail() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = archive.repository().await;
    repository
        .store(WakeWordSwitch::Off)
        .await
        .expect("it is stored");
    let wait = Duration::from_millis(300);
    serve(
        &pretence,
        &listener,
        Some(repository),
        wait,
        async |_, switch| {
            switch.is(WakeWordStatus::Off).await;
            let (started, _started) = oneshot::channel();
            let (transcribing, _transcribing) = oneshot::channel();
            // It ends when its recorder does. What it is transcribed to does not
            // matter here.
            let recording = listener.listen(std::future::pending(), started, transcribing);
            let talk = async {
                mic.play(&quiet(100)).await;
                let mut on = pin!(switch.set(WakeWordSwitch::On));
                for _ in 0..20 {
                    mic.play(&quiet(50)).await;
                    assert!(timeout(Duration::from_millis(50), &mut on).await.is_err());
                }
                assert_eq!(*switch.status.borrow(), Some(WakeWordStatus::Off));
                mic.unplug();
                // The recording's recorder is gone before the owner's is spoken to.
                sleep(Duration::from_millis(100)).await;
                let sound = quiet(100);
                let (on, ()) = tokio::join!(on, mic.play(&sound));
                assert_eq!(on, answer(WakeWordStatus::Off, WakeWordStatus::On));
            };
            let _ = tokio::join!(recording, talk);
        },
    )
    .await;
}

#[tokio::test]
async fn when_the_choice_cannot_be_read_he_stays_off_and_one_that_cannot_be_saved_still_counts() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    archive.break_the_table();
    serve(
        &pretence,
        &listener,
        repository,
        FIRST_SOUND_WAIT,
        async |_, switch| {
            switch.is(WakeWordStatus::Off).await;
            assert_eq!((mic.starts(), pretence.warnings()), (0, 1));

            let on = switch_on(switch, &mut mic).await;
            assert_eq!(on.now, WakeWordStatus::On);
            assert_eq!(pretence.warnings(), 2);
        },
    )
    .await;
}

#[tokio::test]
async fn without_an_archive_he_stays_off_until_switched_on() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    serve(
        &pretence,
        &listener,
        None,
        FIRST_SOUND_WAIT,
        async |_, switch| {
            switch.is(WakeWordStatus::Off).await;
            assert_eq!((mic.starts(), pretence.warnings()), (0, 1));

            assert_eq!(switch_on(switch, &mut mic).await.now, WakeWordStatus::On);
            assert_eq!(pretence.warnings(), 2);
        },
    )
    .await;
}

#[tokio::test(start_paused = true)]
async fn a_switch_nobody_answers_is_given_up_after_ten_seconds() {
    let (calls, _service) = calls();
    let asked = tokio::time::Instant::now();

    assert_eq!(calls.switch(WakeWordSwitch::Off).await, Switched::NoAnswer);

    assert_eq!(asked.elapsed(), Duration::from_secs(10));
}

/// W1: sound is thrown away after a short while, so nothing here may keep a
/// recording's sound alive once the recording is over.
#[tokio::test]
async fn a_recordings_sound_is_not_kept_after_it() {
    let mut mic = PretendMic::new();
    let listener = listener(&mic);
    let pretence = Pretence::default();
    let archive = Archive::new();
    let repository = Some(archive.repository().await);
    serve(
        &pretence,
        &listener,
        repository,
        FIRST_SOUND_WAIT,
        async |_, switch| {
            mic.play(&quiet(100)).await;
            switch.is(WakeWordStatus::On).await;

            let mut tap = listener.tap();
            let (stop, stopped) = oneshot::channel::<()>();
            let (started, _started) = oneshot::channel();
            let (transcribing, _transcribing) = oneshot::channel();
            let stop_at = async {
                let _ = stopped.await;
            };
            // What it is transcribed to does not matter here.
            let recording = listener.listen(stop_at, started, transcribing);
            let watching = async {
                let sound = quiet(300);
                let ((), chunk) = tokio::join!(mic.play(&sound), tap.recv());
                let held = Arc::downgrade(&chunk.expect("the recording has sound"));
                drop(tap);
                let _ = stop.send(());
                held
            };
            let (_, held) = tokio::join!(recording, watching);

            assert!(held.upgrade().is_none(), "the sound is still in memory");
        },
    )
    .await;
}
