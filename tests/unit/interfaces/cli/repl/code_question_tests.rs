//! A code question in the loop: where it goes, what ends the wait, and what is
//! kept of it. Registered by `repl_tests.rs`, whose harness it uses.

use serde_json::Value;

use super::*;
use crate::clients::internet::Reach;
use crate::features::internet::InternetHandle;
use crate::interfaces::cli::repl::code_question::{CODE_FILLER, STOPPED_ASKING};

const QUESTION: &str = "How does your code handle timers?";
const CLOUD_ANSWER: &str = "They are in src/features/timers.rs.";
/// Longer than any test waits.
const NEVER: Duration = Duration::from_secs(30);
/// How long a script may take before the test fails.
const TEST_LIMIT: Duration = Duration::from_secs(10);

/// `run_with_timers` with code questions on and no timer service.
async fn run_code<S: SpeechControl>(
    harness: &mut Harness,
    speech: &mut Option<S>,
    taps: impl Into<ScreenTaps>,
    code: &CodeQuestions,
    script: impl AsyncFnOnce(&mut Driver),
) -> Vec<Shown> {
    run_checking(harness, speech, taps, code, None, script).await
}

/// `run_code`, with something that checks for internet (offline 01).
async fn run_checking<S: SpeechControl>(
    harness: &mut Harness,
    speech: &mut Option<S>,
    taps: impl Into<ScreenTaps>,
    code: &CodeQuestions,
    internet: Option<&InternetHandle>,
    script: impl AsyncFnOnce(&mut Driver),
) -> Vec<Shown> {
    let (writer, reader) = tokio::io::duplex(8192);
    let mut input = BufReader::new(reader);
    let screen = Screen::default();
    let mut presenter = screen.clone();
    let mut driver = Driver {
        writer,
        screen: screen.clone(),
        cursor: 0,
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
        harness.listener.as_ref(),
        Calls::none(),
        &harness.panels,
        &NO_BOARD,
        None,
        None,
        code,
        internet,
        None,
    ));
    let user = async {
        script(&mut driver).await;
        driver.type_(b"/exit\n").await;
    };
    tokio::select! {
        result = &mut loop_future => panic!("the loop ended before the user was done: {result:?}"),
        () = user => {}
        () = tokio::time::sleep(TEST_LIMIT) => panic!("still waiting: {:?}", screen.shown),
    }
    loop_future.await.expect("the loop should end at /exit");
    screen.shown.take()
}

/// Speech that notes what it is given to say. With `hold`, the first speech
/// plays until something ends it.
#[derive(Default)]
struct SaidSpeech {
    said: Arc<Mutex<Vec<String>>>,
    cancelled: Arc<AtomicUsize>,
    hold: bool,
}

impl SpeechControl for SaidSpeech {
    type Error = std::io::Error;

    fn is_disabled(&self) -> bool {
        false
    }

    async fn speak(
        &mut self,
        mut chunks: mpsc::Receiver<String>,
        _playback_started: oneshot::Sender<()>,
    ) -> Result<(), Self::Error> {
        while let Some(chunk) = chunks.recv().await {
            self.said.lock().expect("the lock is free").push(chunk);
        }
        if std::mem::take(&mut self.hold) {
            std::future::pending::<()>().await;
        }
        Ok(())
    }

    async fn cancel(&mut self) -> Result<(), Self::Error> {
        self.cancelled.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    async fn shutdown(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// The line under the answer, which holds a commit that differs on each run.
fn assert_summary(line: &str, steps_and_tokens: &str) {
    let start = format!("first: {steps_and_tokens}, published code ");
    assert!(line.starts_with(&start), "{line}");
    assert!(
        line.ends_with(" of 2026-11-21. Files read: none."),
        "{line}"
    );
}

fn answers(shown: &[Shown]) -> Vec<&str> {
    shown
        .iter()
        .filter_map(|shown| match shown {
            Shown::Answer(answer) => Some(answer.as_str()),
            Shown::State(_) | Shown::Notice(_) => None,
        })
        .collect()
}

/// The question each cloud request was sent for: the last user message.
fn asked(bodies: &[Value]) -> Vec<&str> {
    bodies
        .iter()
        .filter_map(|body| body["messages"][1]["content"].as_str())
        .collect()
}

fn archived(harness: &Harness) -> Vec<(String, String)> {
    saved_turns(harness)
        .into_iter()
        .map(|turn| (turn.prompt, turn.outcome))
        .collect()
}

fn turn(prompt: &str, outcome: &str) -> (String, String) {
    (prompt.to_owned(), outcome.to_owned())
}

/// What was kept of each question's run (observability 02): whether it has a
/// turn, its model and its requests.
fn code_runs(harness: &Harness) -> Vec<(bool, String, i64)> {
    let archive = harness._archive_dir.path().join("conversation.sqlite3");
    let connection = rusqlite::Connection::open(archive).expect("the archive opens");
    let mut statement = connection
        .prepare("SELECT turn_id IS NOT NULL, model, requests FROM code_runs ORDER BY id")
        .expect("the query prepares");
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .expect("the runs are read")
        .collect::<Result<_, _>>()
        .expect("the rows decode")
}

fn run_of(has_turn: bool) -> (bool, String, i64) {
    (has_turn, "first".to_owned(), 1)
}

#[tokio::test]
async fn a_question_that_names_the_code_goes_to_the_cloud_and_not_to_the_model_at_home() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says(CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;

    let shown = run_code(
        &mut harness,
        &mut None::<FailingSpeech>,
        Taps::none(),
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(
        states(&shown),
        [AssistantState::Thinking, AssistantState::Idle]
    );
    assert_eq!(answers(&shown), [CLOUD_ANSWER]);
    let lines = notices(&shown);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(lines[0], CODE_FILLER);
    assert_summary(lines[1], "1 step, 100 tokens in and 10 out");
    assert_eq!(asked(&cloud.bodies().await), [QUESTION]);
    assert!(harness.model.requests().is_empty());
    assert_eq!(archived(&harness), [turn(QUESTION, "completed")]);
    assert_eq!(saved_turns(&harness)[0].kind, None);
}

#[tokio::test]
async fn code_asks_the_cloud_whatever_the_question_says() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says(CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;

    run_code(
        &mut harness,
        &mut None::<FailingSpeech>,
        Taps::none(),
        &code,
        async |user| {
            user.type_(b"/code what happens when the speaker is unplugged?\n")
                .await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(
        asked(&cloud.bodies().await),
        ["what happens when the speaker is unplugged?"]
    );
    assert!(harness.model.requests().is_empty());
}

#[tokio::test]
async fn without_a_key_a_code_question_is_an_ordinary_one_and_code_says_off() {
    let mut harness = harness().await;
    let off = CodeQuestions::off();

    let shown = run_code(
        &mut harness,
        &mut None::<FailingSpeech>,
        Taps::none(),
        &off,
        async |user| {
            user.type_(b"/code how are timers handled?\n").await;
            user.wait_for_notice_containing("OPENROUTER_API_KEY").await;
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(
        notices(&shown),
        ["Code questions are off: set OPENROUTER_API_KEY and restart me."]
    );
    assert_user_message_reached_model(&harness, QUESTION);
}

#[tokio::test]
async fn a_spoken_code_question_goes_to_the_cloud_like_a_typed_one() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says(CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness()
        .await
        .with_voice(&self_ending_script(20_000), transcript_reply(QUESTION))
        .await;

    run_code(
        &mut harness,
        &mut None::<FailingSpeech>,
        Taps::none(),
        &code,
        async |user| {
            user.type_(b"/listen\n").await;
            user.wait_for(AssistantState::Thinking).await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(asked(&cloud.bodies().await), [QUESTION]);
    assert!(harness.model.requests().is_empty());
}

#[tokio::test]
async fn one_line_is_said_before_the_wait_and_then_the_answer() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says(CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;
    let mut speech = Some(SaidSpeech::default());
    let said = Arc::clone(&speech.as_ref().expect("speech is on").said);

    run_code(
        &mut harness,
        &mut speech,
        Taps::none(),
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    let said = said.lock().expect("the lock is free");
    assert_eq!(said.first().map(String::as_str), Some(CODE_FILLER));
    assert_eq!(said[1..].join(" "), CLOUD_ANSWER);
    assert_eq!(code_runs(&harness), [run_of(true)]);
}

#[tokio::test]
async fn stop_ends_the_wait_and_leaves_no_turn() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says_after(NEVER, CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;
    let mut speech = Some(SaidSpeech {
        hold: true,
        ..SaidSpeech::default()
    });
    let cancelled = Arc::clone(&speech.as_ref().expect("speech is on").cancelled);

    let shown = run_code(
        &mut harness,
        &mut speech,
        Taps::none(),
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            cloud.wait_for_requests(1).await;
            user.type_(b"/stop\n").await;
            user.wait_for(AssistantState::Idle).await;
            assert_eq!(cancelled.load(Ordering::SeqCst), 1, "the voice is stopped");
        },
    )
    .await;

    assert_eq!(answers(&shown), [STOPPED_ASKING]);
    assert_summary(notices(&shown)[1], "1 step, tokens unavailable");
    assert!(archived(&harness).is_empty());
    assert_eq!(code_runs(&harness), [run_of(false)]);
}

#[tokio::test]
async fn after_a_stopped_question_the_conversation_holds_nothing_of_it() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says_after(NEVER, CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;

    run_code(
        &mut harness,
        &mut None::<FailingSpeech>,
        Taps::none(),
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            cloud.wait_for_requests(1).await;
            user.type_(b"/stop\n").await;
            user.wait_for(AssistantState::Idle).await;
            user.type_(b"hello\n").await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_user_message_reached_model(&harness, "hello");
    assert_eq!(harness.model.requests()[0].chat_history.len(), 1);
    assert_eq!(archived(&harness), [turn("hello", "completed")]);
}

#[tokio::test]
async fn exit_ends_the_wait_and_the_loop() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says_after(NEVER, CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;
    let (mut writer, reader) = tokio::io::duplex(512);
    let mut input = BufReader::new(reader);
    let screen = Screen::default();
    let mut presenter = screen.clone();
    let mut speech = None::<FailingSpeech>;
    writer
        .write_all(format!("{QUESTION}\n").as_bytes())
        .await
        .expect("it fits");

    let user = async {
        cloud.wait_for_requests(1).await;
        writer.write_all(b"/exit\n").await.expect("it fits");
    };
    let (result, ()) = tokio::join!(
        run_input_loop(
            &harness.assistant,
            &mut harness.session,
            None,
            &mut speech,
            &mut input,
            Taps::none(),
            no_announcements(),
            None,
            &mut presenter,
            None,
            Calls::none(),
            &harness.panels,
            &NO_BOARD,
            None,
            None,
            &code,
            None,
            None,
        ),
        user
    );

    result.expect("the loop ends at /exit");
    assert_eq!(answers(&screen.shown.borrow()), [STOPPED_ASKING]);
    assert!(archived(&harness).is_empty());
    assert_eq!(code_runs(&harness), [run_of(false)]);
}

#[tokio::test]
async fn a_tap_ends_the_wait_and_listens() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says_after(NEVER, CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;
    let (tap, taps) = tap_queue();

    let shown = run_code(
        &mut harness,
        &mut None::<FailingSpeech>,
        taps,
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            cloud.wait_for_requests(1).await;
            tap.send(Tap).await.expect("the loop reads taps");
            user.wait_for_notice_containing(NOT_CONFIGURED).await;
        },
    )
    .await;

    assert_eq!(answers(&shown), ["Answer dropped."]);
    assert!(archived(&harness).is_empty());
    assert_eq!(code_runs(&harness), [run_of(false)]);
}

#[tokio::test]
async fn a_line_typed_while_waiting_is_handled_after_the_answer() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud
        .says_after(Duration::from_millis(500), CLOUD_ANSWER)
        .await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;
    let mut speech = Some(SaidSpeech::default());
    let said = Arc::clone(&speech.as_ref().expect("speech is on").said);

    let shown = run_code(
        &mut harness,
        &mut speech,
        Taps::none(),
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            cloud.wait_for_requests(1).await;
            user.type_(b"hello\n").await;
            wait_for_the_answer(user, REPLY).await;
        },
    )
    .await;

    assert_eq!(answers(&shown), [CLOUD_ANSWER, REPLY]);
    // The next prompt cuts off the answer's speech, as it does at home.
    let said = said.lock().expect("the lock is free");
    assert!(
        !said.iter().any(|line| line.contains("timers.rs")),
        "{said:?}"
    );
    let history = &harness.model.requests()[0].chat_history;
    assert_eq!(
        history[..],
        [
            user_message(QUESTION),
            Message::assistant(CLOUD_ANSWER),
            user_message("hello")
        ]
    );
}

#[tokio::test]
async fn piped_input_that_ends_while_waiting_still_gets_the_answer() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud
        .says_after(Duration::from_millis(200), CLOUD_ANSWER)
        .await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;
    let mut input = BufReader::new(std::io::Cursor::new(format!("{QUESTION}\n")));
    let screen = Screen::default();
    let mut presenter = screen.clone();

    run_input_loop(
        &harness.assistant,
        &mut harness.session,
        None,
        &mut None::<FailingSpeech>,
        &mut input,
        Taps::none(),
        no_announcements(),
        None,
        &mut presenter,
        None,
        Calls::none(),
        &harness.panels,
        &NO_BOARD,
        None,
        None,
        &code,
        None,
        None,
    )
    .await
    .expect("the loop ends with the input");

    assert_eq!(answers(&screen.shown.borrow()), [CLOUD_ANSWER]);
    assert_eq!(archived(&harness), [turn(QUESTION, "completed")]);
}

#[tokio::test]
async fn stop_while_the_answer_is_said_keeps_the_turn() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says(CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;
    let mut speech = Some(SaidSpeech {
        hold: true,
        ..SaidSpeech::default()
    });
    let cancelled = Arc::clone(&speech.as_ref().expect("speech is on").cancelled);

    let shown = run_code(
        &mut harness,
        &mut speech,
        Taps::none(),
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            wait_for_the_answer(user, CLOUD_ANSWER).await;
            user.type_(b"/stop\n").await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(cancelled.load(Ordering::SeqCst), 1);
    assert_eq!(answers(&shown), [CLOUD_ANSWER]);
    assert_eq!(archived(&harness), [turn(QUESTION, "completed")]);
}

#[tokio::test]
async fn a_failure_is_said_in_one_line_and_is_no_part_of_the_conversation() {
    const LINE: &str = "The cloud key has reached its limit.";
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.fails(402, serde_json::json!({})).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;
    let mut speech = Some(SaidSpeech::default());
    let said = Arc::clone(&speech.as_ref().expect("speech is on").said);

    let shown = run_code(
        &mut harness,
        &mut speech,
        Taps::none(),
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            user.wait_for(AssistantState::Idle).await;
            user.type_(b"hello\n").await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(answers(&shown), [LINE, REPLY]);
    assert_summary(notices(&shown)[1], "1 step, tokens unavailable");
    let said = said.lock().expect("the lock is free");
    assert_eq!(said[..2], [CODE_FILLER, LINE]);
    assert_eq!(harness.model.requests()[0].chat_history.len(), 1);
    assert_eq!(
        archived(&harness),
        [turn(QUESTION, "prompt_failed"), turn("hello", "completed")]
    );
    assert_eq!(code_runs(&harness), [run_of(true)]);
}

#[tokio::test]
async fn forget_that_after_a_code_question_does_not_reach_back_past_it() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says(CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;

    run_code(
        &mut harness,
        &mut None::<FailingSpeech>,
        Taps::none(),
        &code,
        async |user| {
            user.type_(b"remember that my cat is Miso\n").await;
            user.wait_for_notice_containing("Got it.").await;
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            user.wait_for(AssistantState::Idle).await;
            user.type_(b"forget that\n").await;
        },
    )
    .await;

    assert_eq!(saved_facts(&harness).await, ["my cat is Miso"]);
}

/// Code-questions 01: what the model at home is sent does not change.
#[tokio::test]
async fn an_ordinary_prompt_is_sent_the_same_with_code_questions_on() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    let on = cloud.code_questions(&checkout);
    let off = CodeQuestions::off();
    let mut sent = Vec::new();
    for code in [&off, &on] {
        let mut harness = harness().await;
        run_code(
            &mut harness,
            &mut None::<FailingSpeech>,
            Taps::none(),
            code,
            async |user| {
                user.type_(b"How do you set a timer?\n").await;
                user.wait_for(AssistantState::Idle).await;
            },
        )
        .await;
        sent.push(format!("{:?}", harness.model.requests()));
    }

    assert_eq!(sent[0], sent[1]);
    assert!(cloud.bodies().await.is_empty());
}

#[tokio::test]
async fn code_model_switches_which_model_the_next_question_asks() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says(CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;

    run_code(
        &mut harness,
        &mut None::<FailingSpeech>,
        Taps::none(),
        &code,
        async |user| {
            user.type_(b"/code-model second\n").await;
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(cloud.bodies().await[0]["model"], "vendor/second-2");
}

#[tokio::test]
async fn with_no_internet_the_next_question_to_the_model_at_home_still_runs() {
    let checkout = CodeQuestions::test_checkout();
    let code = CodeQuestions::offline(&checkout);
    let mut harness = harness().await;
    let mut speech = Some(SaidSpeech::default());
    let said = Arc::clone(&speech.as_ref().expect("speech is on").said);
    let line = "I cannot reach OpenRouter, so I cannot look into my code right now. \
                What runs at home still works.";

    let shown = run_code(
        &mut harness,
        &mut speech,
        Taps::none(),
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            user.wait_for(AssistantState::Idle).await;
            user.type_(b"How do you set a timer?\n").await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(answers(&shown), [line, REPLY]);
    let said = said.lock().expect("the lock is free");
    assert!(said.join(" ").contains(line), "{said:?}");
    assert_user_message_reached_model(&harness, "How do you set a timer?");
    assert_eq!(
        archived(&harness),
        [
            turn(QUESTION, "prompt_failed"),
            turn("How do you set a timer?", "completed")
        ]
    );
}

#[tokio::test]
async fn are_you_online_is_shown_and_said_with_no_model_request() {
    let checkout = CodeQuestions::test_checkout();
    let code = CodeQuestions::offline(&checkout);
    let (internet, _) = InternetHandle::scripted(&[Reach::Answered, Reach::Unanswered]).await;
    let mut harness = harness().await;
    let mut speech = Some(SaidSpeech::default());
    let said = Arc::clone(&speech.as_ref().expect("speech is on").said);
    let line = "No, sir. The network is there, but the internet is not. \
                Code questions must wait.";

    let shown = run_checking(
        &mut harness,
        &mut speech,
        Taps::none(),
        &code,
        Some(&internet),
        async |user| {
            user.type_(b"Hey Jarvis, are you online?\n").await;
            user.wait_for_notice_containing("No, sir.").await;
        },
    )
    .await;

    assert_eq!(notices(&shown), [line]);
    assert_eq!(*said.lock().expect("the lock is free"), [line]);
    assert!(harness.model.requests().is_empty());
    assert!(archived(&harness).is_empty());
}

/// What the terminal shows, readable while the loop writes it.
#[derive(Clone, Default)]
struct Terminal(Rc<RefCell<Vec<u8>>>);

impl std::io::Write for Terminal {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Terminal {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.borrow()).into_owned()
    }

    async fn wait_until(&self, done: impl Fn(&str) -> bool) {
        for _ in 0..300 {
            if done(&self.text()) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("the terminal never showed it: {:?}", self.text());
    }
}

/// Typing closes the terminal's prompt, so it has to be drawn again.
#[tokio::test]
async fn the_prompt_comes_back_after_typing_over_the_spoken_answer() {
    for typed in ["/stop\n", "\n"] {
        let cloud = CodeQuestions::fake_cloud().await;
        let checkout = CodeQuestions::test_checkout();
        cloud.says(CLOUD_ANSWER).await;
        let code = cloud.code_questions(&checkout);
        let mut harness = harness().await;
        let terminal = Terminal::default();
        let mut presenter = TerminalPresenter::with_writer(terminal.clone());
        let mut speech = Some(SaidSpeech {
            hold: true,
            ..SaidSpeech::default()
        });
        let (mut writer, reader) = tokio::io::duplex(512);
        let mut input = BufReader::new(reader);
        writer
            .write_all(format!("{QUESTION}\n").as_bytes())
            .await
            .expect("it fits");
        let mut loop_future = pin!(run_input_loop(
            &harness.assistant,
            &mut harness.session,
            None,
            &mut speech,
            &mut input,
            Taps::none(),
            no_announcements(),
            None,
            &mut presenter,
            None,
            Calls::none(),
            &harness.panels,
            &NO_BOARD,
            None,
            None,
            &code,
            None,
            None,
        ));
        let user = async {
            terminal
                .wait_until(|text| text.contains("Files read: none.\n") && text.ends_with("You> "))
                .await;
            let prompts = terminal.text().matches("You> ").count();
            writer.write_all(typed.as_bytes()).await.expect("it fits");
            terminal
                .wait_until(|text| {
                    text.matches("You> ").count() > prompts && text.ends_with("You> ")
                })
                .await;
        };

        tokio::select! {
            result = &mut loop_future => panic!("the loop ended early: {result:?}"),
            () = user => {}
        }
    }
}

#[tokio::test]
async fn code_with_no_key_typed_over_speech_leaves_the_screen_idle() {
    let mut harness = harness().await;
    let off = CodeQuestions::off();
    let mut speech = Some(SaidSpeech {
        hold: true,
        ..SaidSpeech::default()
    });

    let shown = run_code(
        &mut harness,
        &mut speech,
        Taps::none(),
        &off,
        async |user| {
            user.type_(b"hello\n").await;
            wait_for_the_answer(user, REPLY).await;
            user.type_(b"/code how are timers handled?\n").await;
            user.wait_for_notice_containing("OPENROUTER_API_KEY").await;
            user.wait_for(AssistantState::Idle).await;
        },
    )
    .await;

    assert_eq!(states(&shown).last(), Some(&AssistantState::Idle));
}

#[tokio::test]
async fn a_tap_ends_the_wait_and_keeps_the_line_typed_meanwhile() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says_after(NEVER, CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;
    let (tap, taps) = tap_queue();

    let shown = run_code(
        &mut harness,
        &mut None::<FailingSpeech>,
        taps,
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            cloud.wait_for_requests(1).await;
            user.type_(b"hello\n").await;
            // The loop reads the line before the tap: typed input comes first.
            tokio::time::sleep(Duration::from_millis(200)).await;
            tap.send(Tap).await.expect("the loop reads taps");
            wait_for_the_answer(user, REPLY).await;
        },
    )
    .await;

    assert_eq!(answers(&shown), ["Answer dropped.", REPLY]);
    assert!(!notices(&shown).contains(&NOT_CONFIGURED), "{shown:?}");
    assert_eq!(archived(&harness), [turn("hello", "completed")]);
}

#[tokio::test]
async fn a_new_conversation_ends_the_wait_and_goes_before_the_line_typed_meanwhile() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says_after(NEVER, CLOUD_ANSWER).await;
    let code = cloud.code_questions(&checkout);
    let mut harness = harness().await;
    let (button, pressed) = mpsc::channel(1);

    let shown = run_code(
        &mut harness,
        &mut None::<FailingSpeech>,
        ScreenTaps::new(Taps::none(), pressed, mpsc::channel(1).1),
        &code,
        async |user| {
            user.type_(format!("{QUESTION}\n").as_bytes()).await;
            cloud.wait_for_requests(1).await;
            user.type_(b"hello\n").await;
            // The loop reads the line before the button: typed input comes first.
            tokio::time::sleep(Duration::from_millis(200)).await;
            button
                .send(crate::features::control::NewConversation)
                .await
                .expect("the loop reads the button");
            wait_for_the_answer(user, REPLY).await;
        },
    )
    .await;

    assert_eq!(answers(&shown), ["Answer dropped.", REPLY]);
    let place = |wanted: &Shown| shown.iter().position(|shown| shown == wanted);
    let fresh = place(&Shown::Notice("A fresh start, sir.".to_owned()));
    assert!(fresh.is_some() && fresh < place(&Shown::Answer(REPLY.to_owned())));
    assert_eq!(archived(&harness), [turn("hello", "completed")]);
}
