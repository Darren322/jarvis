//! "Hey Jarvis" in the loop (wake-word 04): the real owner of the microphone and
//! the real unit that feeds the detector, with a microphone the test speaks into
//! and a detector that hears a marked sample as the name. Registered by
//! `repl_tests.rs`, whose harness it uses.

use super::*;
use crate::features::listening::{Observer, Sound};
use crate::features::wake_word::{
    self, SwitchHandle, WakeWordError, WakeWordStatus,
    pretend::{Asked, Log, MarkDetector, PretendMic, breakage, is_name_in_wav, name, quiet},
};
use crate::storage::WakeWordSwitch;

/// Two seconds of speech.
const SPEECH: &[u8] =
    include_bytes!("../../../features/listening/fixtures/speech_16k_mono_s16le.raw");
const QUESTION: &str = "what's the time?";
const ONE_BREATH: &str = "Hey Jarvis, what's the time?";
/// How long a script may take before the test fails.
const TEST_LIMIT: Duration = Duration::from_secs(30);

/// No voice settings yet, a microphone, and speech-to-text that answers with
/// `transcripts`, one a request.
async fn calling(transcripts: &[&str]) -> (Harness, PretendMic) {
    let mut harness = harness().await;
    for transcript in transcripts {
        Mock::given(method("POST"))
            .and(path("/v1/audio/transcriptions"))
            .respond_with(transcript_reply(transcript))
            .up_to_n_times(1)
            .mount(&harness.stt)
            .await;
    }
    let mic = PretendMic::new();
    let config = SpeechToTextConfig {
        base_url: format!("{}/v1", harness.stt.uri()),
        model: "whisper-test".to_owned(),
        capture_device: "test-device".to_owned(),
    };
    harness.listener = Some(Listener::new(
        mic.recorder(),
        SpeechToText::new(&config).expect("a localhost URL is allowed"),
    ));
    (harness, mic)
}

/// What a test can do while the loop runs.
struct User<'a> {
    driver: &'a mut Driver,
    mic: &'a mut PretendMic,
    log: &'a Log,
    /// Everything the open microphone passes on.
    observer: Observer,
    /// What the screen's button asks through, and reads.
    switch: SwitchHandle,
}

impl User<'_> {
    fn states(&self) -> Vec<AssistantState> {
        states(&self.driver.screen.shown.borrow())
    }

    fn listenings(&self) -> usize {
        let listening = AssistantState::Listening;
        self.states().iter().filter(|&&s| s == listening).count()
    }

    /// Says the name until he shows that he listens.
    async fn call(&mut self) {
        let shown = self.driver.screen.shown.clone();
        let cursor = self.driver.cursor;
        self.mic
            .repeat_until(&name(), || {
                shown.borrow()[cursor..].contains(&Shown::State(AssistantState::Listening))
            })
            .await;
        self.driver.wait_for(AssistantState::Listening).await;
    }

    /// Says nothing until the recording of the question has sound, which is when
    /// it has begun.
    async fn until_the_question_is_recorded(&mut self, listenings: usize) {
        let shown = self.driver.screen.shown.clone();
        self.mic
            .repeat_until(&quiet(32), || {
                states(&shown.borrow())
                    .iter()
                    .filter(|&&s| s == AssistantState::Listening)
                    .count()
                    >= listenings
            })
            .await;
    }

    /// Two seconds of speech and the silence that ends a recording.
    async fn say_something(&mut self) {
        self.mic.play(SPEECH).await;
        self.mic.play(&quiet(1_500)).await;
    }

    async fn heard_by_the_microphone(&mut self, sample_of: &[u8]) {
        loop {
            match self.observer.next().await.expect("the recorder is alive") {
                Sound::Chunk(chunk) if chunk.windows(2).any(|w| w == &sample_of[..2]) => return,
                Sound::Chunk(_) | Sound::Lost => {}
            }
        }
    }
}

/// Runs the loop with the wake word on while `script` plays the user, then types
/// `/exit` and returns everything the user saw, and how often he rested quietly.
async fn run_calls<S: SpeechControl>(
    harness: &mut Harness,
    mic: &mut PretendMic,
    speech: &mut Option<S>,
    taps: Taps,
    unprompted: Option<Unprompted>,
    script: impl AsyncFnOnce(&mut User<'_>),
) -> (Vec<Shown>, usize) {
    let (calls, service) = wake_word::calls();
    let log = Log::default();
    let switch = calls.switch_handle().expect("there is a wake word");
    let repository = harness.session.wake_word_repository();
    let (writer, reader) = tokio::io::duplex(8192);
    let mut input = BufReader::new(reader);
    let screen = Screen::default();
    let mut presenter = screen.clone();
    let mut driver = Driver {
        writer,
        screen: screen.clone(),
        cursor: 0,
    };
    let listener = harness.listener.as_ref().expect("a microphone");
    let observer = listener.observe();
    let load = async || Ok::<_, WakeWordError>(MarkDetector::noting_in(&log));
    let serving = async {
        service
            .run(load, listener, repository, |line| eprintln!("{line}"))
            .await;
        std::future::pending::<()>().await;
    };
    let mut loop_future = pin!(run_input_loop(
        &harness.assistant,
        &mut harness.session,
        None,
        speech,
        &mut input,
        taps,
        no_announcements(),
        None,
        &mut presenter,
        Some(listener),
        calls,
        &harness.panels,
        &harness.board,
        None,
        unprompted,
        &NO_CODE,
        None,
        None,
    ));
    let user = async {
        let mut user = User {
            driver: &mut driver,
            mic,
            log: &log,
            observer,
            switch,
        };
        script(&mut user).await;
        driver.type_(b"/exit\n").await;
    };
    let whole = async {
        let ran = async {
            tokio::select! {
                result = &mut loop_future => panic!("the loop ended before the user was done: {result:?}"),
                () = user => {}
            }
            loop_future.await.expect("the loop should end at /exit");
        };
        tokio::select! {
            () = serving => {}
            () = ran => {}
        }
    };
    tokio::time::timeout(TEST_LIMIT, whole)
        .await
        .expect("the test should end");
    (screen.shown.take(), screen.quiet_rests.get())
}

/// The states with repeats dropped, as both real front ends drop them.
fn changes(shown: &[Shown]) -> Vec<AssistantState> {
    let mut changes = states(shown);
    changes.dedup();
    changes
}

async fn uploads(harness: &Harness) -> Vec<Vec<u8>> {
    harness
        .stt
        .received_requests()
        .await
        .expect("recording is on")
        .into_iter()
        .map(|request| request.body)
        .collect()
}

const ANSWERED: [AssistantState; 4] = [
    AssistantState::Listening,
    AssistantState::Transcribing,
    AssistantState::Thinking,
    AssistantState::Idle,
];

/// K1.
#[tokio::test]
async fn a_question_in_one_breath_with_the_name_is_answered_and_the_name_is_recorded() {
    let (mut harness, mut mic) = calling(&[ONE_BREATH]).await;
    let (speech, cues) = CueSpeech::new(TEST_CUE_LENGTH, PathBuf::new());
    let mut speech = Some(speech);

    let (shown, quiet_rests) = run_calls(
        &mut harness,
        &mut mic,
        &mut speech,
        Taps::none(),
        None,
        async |user| {
            user.call().await;
            // Speech that starts well into the 700 ms is still one breath.
            user.mic.play(&quiet(500)).await;
            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(changes(&shown), ANSWERED);
    assert_eq!(quiet_rests, 0);
    assert_eq!(cues.lock().unwrap().len(), 0, "no sound into the sentence");
    assert_user_message_reached_model(&harness, QUESTION);
    let uploads = uploads(&harness).await;
    assert_eq!(uploads.len(), 1);
    assert!(is_name_in_wav(&uploads[0]), "it begins before the wake");
    assert_eq!(mic.starts(), 1, "the recording reads the open microphone");
}

/// K2, and the listening sound stays out of the recording.
#[tokio::test]
async fn after_the_name_and_a_pause_the_sound_plays_and_then_the_question_is_recorded() {
    let (mut harness, mut mic) = calling(&[QUESTION]).await;
    let (speech, cues) = CueSpeech::new(TEST_CUE_LENGTH, PathBuf::new());
    let mut speech = Some(speech);
    let mut recorded_after = None;

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut speech,
        Taps::none(),
        None,
        async |user| {
            user.call().await;
            user.mic.play(&quiet(800)).await;
            while cues.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            // Just after the sound's own length: its tail, which the microphone
            // still holds. The marked sample stands for it.
            let sounded = cues.lock().unwrap()[0].at;
            let tail = sounded + TEST_CUE_LENGTH + Duration::from_millis(30);
            tokio::time::sleep_until(tail.into()).await;
            user.mic.play(&name()).await;
            // The wake, the pause's end, and the question's own first sound.
            user.until_the_question_is_recorded(3).await;
            recorded_after = Some(cues.lock().unwrap()[0].at.elapsed());
            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(changes(&shown), ANSWERED);
    assert_eq!(cues.lock().unwrap().len(), 1);
    let tail = Duration::from_millis(300);
    assert!(recorded_after.expect("recorded") >= TEST_CUE_LENGTH + tail);
    assert_user_message_reached_model(&harness, QUESTION);
    let uploads = uploads(&harness).await;
    assert_eq!(uploads.len(), 1, "the first recording is not transcribed");
    assert!(!is_name_in_wav(&uploads[0]), "the sound is not in it");
}

#[tokio::test]
async fn a_transcript_that_is_only_the_name_asks_for_the_question() {
    let (mut harness, mut mic) = calling(&["Hey, Jarvis!", QUESTION]).await;

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        Taps::none(),
        None,
        async |user| {
            user.call().await;
            // The end of the name counts as speech.
            user.say_something().await;
            user.driver.wait_for(AssistantState::Transcribing).await;
            user.driver.wait_for(AssistantState::Listening).await;
            user.until_the_question_is_recorded(3).await;
            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(
        changes(&shown),
        [
            AssistantState::Listening,
            AssistantState::Transcribing,
            AssistantState::Listening,
            AssistantState::Transcribing,
            AssistantState::Thinking,
            AssistantState::Idle,
        ]
    );
    assert_user_message_reached_model(&harness, QUESTION);
    assert_eq!(uploads(&harness).await.len(), 2);
}

/// W4: he wakes wrongly, and what was said is neither answered nor shown.
#[tokio::test]
async fn a_recording_without_the_name_in_it_is_dropped_without_a_word() {
    let (mut harness, mut mic) = calling(&["Hey Travis, are you coming?"]).await;

    let (shown, quiet_rests) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        Taps::none(),
        None,
        async |user| {
            user.call().await;
            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(quiet_rests, 1);
    assert_eq!(notices(&shown), Vec::<&str>::new());
    assert_eq!(harness.model.requests().len(), 0);
}

#[tokio::test]
async fn what_was_said_to_somebody_else_before_the_name_is_not_shown() {
    let transcript = format!("I told her so. Hey Jarvis, {QUESTION}");
    let (mut harness, mut mic) = calling(&[&transcript]).await;

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        Taps::none(),
        None,
        async |user| {
            user.call().await;
            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(notices(&shown), [format!("You (voice)> {QUESTION}")]);
    assert_user_message_reached_model(&harness, QUESTION);
}

/// K3.
#[tokio::test]
async fn after_the_name_and_five_seconds_of_nothing_he_rests_without_a_word() {
    let (mut harness, mut mic) = calling(&[]).await;

    let (shown, quiet_rests) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        Taps::none(),
        None,
        async |user| {
            user.call().await;
            user.mic.play(&quiet(800)).await;
            user.until_the_question_is_recorded(3).await;
            user.mic.play(&quiet(4_000)).await;
            tokio::time::sleep(Duration::from_millis(400)).await;
            assert_eq!(user.states().last(), Some(&AssistantState::Listening));
            user.mic.play(&quiet(1_100)).await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(
        changes(&shown),
        [AssistantState::Listening, AssistantState::Idle]
    );
    assert_eq!(quiet_rests, 1);
    assert_eq!(notices(&shown), Vec::<&str>::new());
    assert_eq!(uploads(&harness).await.len(), 0, "nothing is transcribed");
    assert_eq!(harness.model.requests().len(), 0);
}

#[tokio::test]
async fn a_call_whose_words_come_to_nothing_rests_quietly() {
    let (mut harness, mut mic) = calling(&[""]).await;

    let (shown, quiet_rests) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        Taps::none(),
        None,
        async |user| {
            user.call().await;
            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(quiet_rests, 1);
    assert_eq!(harness.model.requests().len(), 0);
    assert_eq!(states(&shown).last(), Some(&AssistantState::Idle));
}

/// K5, and a call during an answer is not acted on after it.
#[tokio::test]
async fn the_name_said_while_he_speaks_does_nothing_then_or_afterwards() {
    let (mut harness, mut mic) = calling(&[]).await;
    let held = HeldSpeech::new();
    let mut speech = Some(held.clone());

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut speech,
        Taps::none(),
        None,
        async |user| {
            user.driver.type_(b"hello there\n").await;
            held.began.notified().await;
            user.mic.play(&name()).await;
            user.heard_by_the_microphone(&name()).await;
            held.release.add_permits(1);
            user.driver.wait_for(AssistantState::Idle).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(user.listenings(), 0);
            assert!(
                !user
                    .log
                    .lock()
                    .unwrap()
                    .contains(&Asked::Fed { has_name: true }),
                "the detector never got it"
            );
            // At rest again, he hears it.
            user.call().await;
            user.driver.type_(b"/stop\n").await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(states(&shown).last(), Some(&AssistantState::Idle));
    assert_eq!(uploads(&harness).await.len(), 0);
}

/// K8, as far as the loop goes: only the detector's wake counts, not speech.
#[tokio::test]
async fn speech_without_a_wake_leaves_him_at_rest() {
    let (mut harness, mut mic) = calling(&[]).await;

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        Taps::none(),
        None,
        async |user| {
            let log = user.log.clone();
            user.mic
                .repeat_until(&quiet(32), || !log.lock().unwrap().is_empty())
                .await;
            user.say_something().await;
            tokio::time::sleep(Duration::from_millis(300)).await;
        },
    )
    .await;

    assert_eq!(states(&shown), []);
    assert_eq!(uploads(&harness).await.len(), 0);
}

#[tokio::test]
async fn a_typed_line_while_he_waits_for_the_question_wins() {
    let (mut harness, mut mic) = calling(&[]).await;

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        Taps::none(),
        None,
        async |user| {
            user.call().await;
            user.mic.play(&quiet(800)).await;
            user.until_the_question_is_recorded(3).await;
            user.driver.type_(b"hello there\n").await;
            user.driver.wait_for(AssistantState::Thinking).await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_user_message_reached_model(&harness, "hello there");
    assert_eq!(uploads(&harness).await.len(), 0);
    assert_eq!(states(&shown).last(), Some(&AssistantState::Idle));
}

/// K7 with the wake word on: a tap reads the open microphone.
#[tokio::test]
async fn a_tap_while_he_listens_for_his_name_records_as_today() {
    let (mut harness, mut mic) = calling(&[QUESTION]).await;
    let (tap, taps) = tap_queue();

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        taps,
        None,
        async |user| {
            let log = user.log.clone();
            user.mic
                .repeat_until(&quiet(32), || !log.lock().unwrap().is_empty())
                .await;
            tap.send(Tap).await.expect("the loop reads taps");
            user.until_the_question_is_recorded(1).await;
            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(changes(&shown), ANSWERED);
    assert_user_message_reached_model(&harness, QUESTION);
    assert_eq!(mic.starts(), 1);
}

/// K7 with the wake word off: the detector gave up.
#[tokio::test]
async fn a_tap_after_the_detector_failed_starts_its_own_recorder() {
    let (mut harness, mut mic) = calling(&[QUESTION]).await;
    let (tap, taps) = tap_queue();

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        taps,
        None,
        async |user| {
            // Until the owner's recorder is gone. The sound is repeated, because
            // one heard before he listens for the name is not fed.
            let breaking = breakage();
            let observer = &mut user.observer;
            let gone = async {
                while observer
                    .next()
                    .await
                    .is_some_and(|sound| !matches!(sound, Sound::Lost))
                {}
            };
            tokio::select! {
                () = gone => {}
                () = user.mic.repeat_until(&breaking, || false) => {}
            }
            user.mic.unplug();
            tap.send(Tap).await.expect("the loop reads taps");
            user.until_the_question_is_recorded(1).await;
            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(changes(&shown), ANSWERED);
    assert_eq!(mic.starts(), 2);
}

#[tokio::test]
async fn without_the_wake_word_no_recorder_runs_at_rest() {
    let (mut harness, mic) = calling(&[]).await;

    run_script(&mut harness, async |_user| {
        tokio::time::sleep(Duration::from_millis(300)).await;
    })
    .await;

    assert_eq!(mic.starts(), 0);
}

#[tokio::test]
async fn in_one_breath_the_morning_summary_waits_for_the_next_tap() {
    let (mut harness, mut mic) = calling(&[ONE_BREATH]).await;
    let (tap, taps) = tap_queue();

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        taps,
        Some(a_morning().await),
        async |user| {
            user.call().await;
            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
            assert!(!notices(&user.driver.screen.shown.borrow()).contains(&MORNING_LINE));
            tap.send(Tap).await.expect("the loop reads taps");
            user.driver.wait_for_notice_containing(MORNING_LINE).await;
            user.driver.type_(b"/stop\n").await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    let said = notices(&shown);
    assert_eq!(said.iter().filter(|&&line| line == MORNING_LINE).count(), 1);
    assert_eq!(harness.model.requests().len(), 1);
}

#[tokio::test]
async fn in_two_breaths_the_day_is_told_before_the_question_is_heard() {
    let (mut harness, mut mic) = calling(&[QUESTION]).await;
    let held = HeldSpeech::new();
    let mut speech = Some(held.clone());

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut speech,
        Taps::none(),
        Some(a_morning().await),
        async |user| {
            user.call().await;
            user.mic.play(&quiet(800)).await;
            held.began.notified().await;
            assert_eq!(user.listenings(), 2, "nothing records while it is said");
            // The summary, and then the answer.
            held.release.add_permits(2);
            user.until_the_question_is_recorded(3).await;
            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(notices(&shown)[0], MORNING_LINE);
    assert_user_message_reached_model(&harness, QUESTION);
}

const STOP_LISTENING: &str = "Hey Jarvis, stop listening for your name.";
const VERY_WELL: &str = "Very well, sir.";

impl User<'_> {
    async fn status_is(&self, status: WakeWordStatus) {
        self.switch
            .status()
            .wait_for(|now| *now == Some(status))
            .await
            .expect("the service is alive");
    }

    /// Waits for the open microphone to have given its first sound.
    async fn until_he_listens_for_his_name(&mut self) {
        self.mic.play(&quiet(32)).await;
        self.status_is(WakeWordStatus::On).await;
    }
}

/// K6, and K7 with the wake word switched off; then the same after a restart.
#[tokio::test]
async fn told_to_stop_listening_for_his_name_he_stops_also_after_a_restart() {
    let (mut harness, mut mic) = calling(&[STOP_LISTENING, QUESTION]).await;
    let (tap, taps) = tap_queue();
    let held = HeldSpeech::new();
    held.release.add_permits(2);
    let mut speech = Some(held.clone());

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut speech,
        taps,
        None,
        async |user| {
            user.until_he_listens_for_his_name().await;
            user.call().await;
            user.say_something().await;
            user.driver.wait_for_notice_containing(VERY_WELL).await;
            user.status_is(WakeWordStatus::Off).await;
            assert_eq!(user.mic.running(), 0, "no recorder runs at rest");
            user.mic.unplug();

            // A tap to talk works as before, with a recorder of its own.
            tap.send(Tap).await.expect("the loop reads taps");
            user.until_the_question_is_recorded(2).await;
            user.say_something().await;
            user.driver.wait_for(AssistantState::Thinking).await;
            user.driver.wait_for(AssistantState::Idle).await;
            assert_eq!(user.mic.running(), 0);
        },
    )
    .await;

    assert!(notices(&shown).contains(&VERY_WELL));
    assert_eq!(held.said.lock().unwrap()[0], VERY_WELL);
    assert_user_message_reached_model(&harness, QUESTION);

    mic.unplug();
    let starts = mic.starts();
    harness.session =
        ConversationSession::new(harness._archive_dir.path().join("conversation.sqlite3"));
    assert!(harness.session.reset().await.is_ok());
    run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        Taps::none(),
        None,
        async |user| {
            user.status_is(WakeWordStatus::Off).await;
            tokio::time::sleep(Duration::from_millis(300)).await;
        },
    )
    .await;
    assert_eq!(mic.starts(), starts, "nothing was opened");
}

#[tokio::test]
async fn the_typed_switch_answers_what_came_of_it() {
    let (mut harness, mut mic) = calling(&[]).await;

    let (shown, _) = run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        Taps::none(),
        None,
        async |user| {
            user.until_he_listens_for_his_name().await;
            for line in ["/name on", "/name off", "/name off"] {
                user.driver.type_(format!("{line}\n").as_bytes()).await;
                user.driver.wait_for_notice_containing("sir").await;
            }
            user.mic.unplug();
            user.driver.type_(b"listen for your name\n").await;
            user.mic.play(&quiet(100)).await;
            user.driver.wait_for_notice_containing("sir").await;
            user.call().await;
            user.driver.type_(b"/stop\n").await;
            user.driver.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    let answers: Vec<&str> = notices(&shown)
        .into_iter()
        .filter(|line| line.ends_with("sir."))
        .collect();
    assert_eq!(
        answers,
        [
            "I am already listening for my name, sir.",
            VERY_WELL,
            "I had already stopped listening for my name, sir.",
            "I am listening for my name, sir.",
        ]
    );
    assert_eq!(harness.model.requests().len(), 0);
}

#[tokio::test]
async fn switched_off_from_the_screen_during_a_call_the_call_goes_on_to_its_end() {
    let (mut harness, mut mic) = calling(&[ONE_BREATH]).await;

    run_calls(
        &mut harness,
        &mut mic,
        &mut None::<FailingSpeech>,
        Taps::none(),
        None,
        async |user| {
            user.until_he_listens_for_his_name().await;
            user.call().await;
            user.switch.ask(WakeWordSwitch::Off).await;
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert_eq!(*user.switch.status().borrow(), Some(WakeWordStatus::On));
            assert_eq!(user.mic.running(), 1);

            user.say_something().await;
            user.driver.wait_for(AssistantState::Idle).await;
            user.status_is(WakeWordStatus::Off).await;
            assert_eq!(user.mic.running(), 0);
        },
    )
    .await;

    assert_user_message_reached_model(&harness, QUESTION);
    assert_eq!(uploads(&harness).await.len(), 1);
    assert_eq!(
        mic.starts(),
        1,
        "the recording stayed with the one recorder"
    );
}

/// A recording started by a tap, and one started by `/listen`.
#[tokio::test]
async fn switched_off_from_the_screen_during_a_recording_it_is_not_cut_short() {
    for is_tap in [true, false] {
        let (mut harness, mut mic) = calling(&[QUESTION]).await;
        let (tap, taps) = tap_queue();

        run_calls(
            &mut harness,
            &mut mic,
            &mut None::<FailingSpeech>,
            taps,
            None,
            async |user| {
                user.until_he_listens_for_his_name().await;
                if is_tap {
                    tap.send(Tap).await.expect("the loop reads taps");
                } else {
                    user.driver.type_(b"/listen\n").await;
                }
                user.until_the_question_is_recorded(1).await;
                user.switch.ask(WakeWordSwitch::Off).await;
                tokio::time::sleep(Duration::from_millis(200)).await;
                assert_eq!(user.mic.running(), 1, "tap: {is_tap}");
                assert_eq!(uploads_so_far(&user.driver.screen), 0);

                user.mic.play(SPEECH).await;
                if is_tap {
                    user.mic.play(&quiet(1_500)).await;
                } else {
                    user.driver.type_(b"\n").await;
                }
                user.driver.wait_for(AssistantState::Idle).await;
                user.status_is(WakeWordStatus::Off).await;
                assert_eq!(user.mic.running(), 0, "tap: {is_tap}");
            },
        )
        .await;

        assert_user_message_reached_model(&harness, QUESTION);
        assert_eq!(mic.starts(), 1, "tap: {is_tap}");
    }
}

/// How often a recording was sent to be transcribed, as the screen shows it.
fn uploads_so_far(screen: &Screen) -> usize {
    states(&screen.shown.borrow())
        .iter()
        .filter(|&&state| state == AssistantState::Transcribing)
        .count()
}

#[tokio::test]
async fn without_the_wake_word_he_says_it_is_not_set_up() {
    let (mut harness, mic) = calling(&[]).await;

    let shown = run_script(&mut harness, async |user| {
        user.type_(b"stop listening for your name\n").await;
        user.wait_for_notice_containing("set up").await;
    })
    .await;

    assert_eq!(
        notices(&shown),
        ["Listening for my name is not set up, sir."]
    );
    assert_eq!(mic.starts(), 0);
}
