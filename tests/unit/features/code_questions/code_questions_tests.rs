use std::{fs, path::Path, process::Command, sync::atomic::Ordering, time::Duration};

use serde_json::{Value, json};
use tempfile::TempDir;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use super::{CodeQuestionError, CodeQuestions, OFF, State, UNUSABLE, run::INSTRUCTIONS};
use crate::{
    clients::{internet::Reach, openrouter::OpenRouter},
    config::{ApiKey, CodeQuestionsConfig},
    features::internet::InternetHandle,
};

/// The models of a test, so no test depends on what `code-models.json` holds.
const TEST_MODELS: &str = r#"{"models": [
    {"name": "first", "id": "vendor/first-1"},
    {"name": "second", "id": "vendor/second-2"}
]}"#;

/// A git repository of its own, whose `origin/dev` is its first commit.
pub(crate) struct TestCheckout {
    directory: TempDir,
}

impl TestCheckout {
    /// The day every commit here is made.
    pub(crate) const DATE: &str = "2026-11-21";

    pub(crate) fn new(published: &[(&str, &str)]) -> Self {
        let checkout = Self {
            directory: tempfile::tempdir().expect("a temporary directory"),
        };
        checkout.git(&["init", "--quiet"]);
        for (path, content) in published {
            checkout.write(path, content);
            checkout.git(&["add", "-f", path]);
        }
        checkout.git(&["commit", "--quiet", "--allow-empty", "-m", "published"]);
        checkout.publish();
        checkout
    }

    pub(crate) fn path(&self) -> &Path {
        self.directory.path()
    }

    pub(crate) fn write(&self, path: &str, content: &str) {
        let path = self.path().join(path);
        fs::create_dir_all(path.parent().expect("a file has a folder")).expect("the folder");
        fs::write(path, content).expect("the file is written");
    }

    /// Makes what is committed the published revision.
    pub(crate) fn publish(&self) {
        self.git(&["update-ref", "refs/remotes/origin/dev", "HEAD"]);
    }

    pub(crate) fn git(&self, args: &[&str]) -> String {
        let mut command = Command::new("git");
        command.arg("-C").arg(self.path()).args(args);
        for (name, _) in std::env::vars_os() {
            if name.to_str().is_some_and(|name| name.starts_with("GIT_")) {
                command.env_remove(name);
            }
        }
        // Nothing of whoever runs the tests: no signing, hooks or name.
        command
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
            .env("GIT_COMMITTER_DATE", format!("{}T10:00:00Z", Self::DATE));
        let output = command.output().expect("git runs");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).expect("git prints text")
    }
}

/// A stand-in for OpenRouter. Replies are given in the order they were queued.
pub(crate) struct FakeCloud {
    server: MockServer,
}

impl CodeQuestions {
    pub(crate) async fn fake_cloud() -> FakeCloud {
        FakeCloud {
            server: MockServer::start().await,
        }
    }

    /// Code questions as with no internet: nothing answers at the address.
    pub(crate) fn offline(checkout: &TestCheckout) -> Self {
        let mut code = open_for_tests(checkout);
        let State::Ready(ready) = &mut code.0 else {
            panic!("it is on");
        };
        // Port 1 refuses the connection.
        ready.cloud = OpenRouter::against("http://127.0.0.1:1");
        code
    }

    /// A published checkout with a little code about timers.
    pub(crate) fn test_checkout() -> TestCheckout {
        TestCheckout::new(&[
            ("src/features/timers.rs", "fn set_timer() {}\n"),
            ("docs/specs/timers.md", "A timer is confirmed first.\n"),
        ])
    }
}

/// One `chat.completion.chunk` of a streamed reply.
fn chunk(delta: Value, finish_reason: Option<&str>) -> Value {
    json!({
        "id": "gen-test",
        "object": "chat.completion.chunk",
        "created": 0,
        "model": "vendor/first-1",
        "choices": [{"index": 0, "delta": delta, "finish_reason": finish_reason}],
    })
}

fn sse(chunks: &[Value]) -> ResponseTemplate {
    let mut body = String::new();
    for chunk in chunks {
        body.push_str(&format!("data: {chunk}\n\n"));
    }
    body.push_str("data: [DONE]\n\n");
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

fn usage_chunk() -> Value {
    json!({
        "id": "gen-test",
        "object": "chat.completion.chunk",
        "created": 0,
        "model": "vendor/first-1",
        "choices": [],
        "usage": {"prompt_tokens": 100, "completion_tokens": 10, "total_tokens": 110},
    })
}

fn text_reply(text: &str) -> ResponseTemplate {
    sse(&[
        chunk(json!({"role": "assistant", "content": text}), None),
        chunk(json!({}), Some("stop")),
        usage_chunk(),
    ])
}

fn tool_reply(name: &str, arguments: &Value) -> ResponseTemplate {
    sse(&[
        chunk(
            json!({"role": "assistant", "tool_calls": [{
                "index": 0,
                "id": "call_1",
                "type": "function",
                "function": {"name": name, "arguments": arguments.to_string()},
            }]}),
            None,
        ),
        chunk(json!({}), Some("tool_calls")),
        usage_chunk(),
    ])
}

impl FakeCloud {
    async fn reply(&self, reply: ResponseTemplate) {
        Mock::given(method("POST"))
            .and(path("/api/v1/chat/completions"))
            .respond_with(reply)
            .up_to_n_times(1)
            .mount(&self.server)
            .await;
    }

    pub(crate) async fn says(&self, text: &str) {
        self.reply(text_reply(text)).await;
    }

    /// Says `text` only after `delay`.
    pub(crate) async fn says_after(&self, delay: Duration, text: &str) {
        self.reply(text_reply(text).set_delay(delay)).await;
    }

    pub(crate) async fn calls(&self, name: &str, arguments: Value) {
        self.reply(tool_reply(name, &arguments)).await;
    }

    pub(crate) async fn fails(&self, status: u16, body: Value) {
        self.reply(ResponseTemplate::new(status).set_body_json(body))
            .await;
    }

    /// Waits until `count` requests have arrived.
    pub(crate) async fn wait_for_requests(&self, count: usize) {
        for _ in 0..500 {
            if self.bodies().await.len() >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{count} requests never arrived");
    }

    /// The body of every request received, in order.
    pub(crate) async fn bodies(&self) -> Vec<Value> {
        self.server
            .received_requests()
            .await
            .expect("recording is on")
            .iter()
            .map(|request| request.body_json().expect("a JSON body"))
            .collect()
    }

    /// Code questions as production opens them, over `checkout`, with this
    /// server in place of OpenRouter.
    pub(crate) fn code_questions(&self, checkout: &TestCheckout) -> CodeQuestions {
        let mut code = open_for_tests(checkout);
        let State::Ready(ready) = &mut code.0 else {
            panic!("a key and a good list switch code questions on");
        };
        ready.cloud = OpenRouter::against(&self.server.uri());
        code
    }
}

/// Code questions as production opens them, with the test's list of models. The
/// caller puts a test client in place of the real one before anything is asked.
fn open_for_tests(checkout: &TestCheckout) -> CodeQuestions {
    let models_file = checkout.path().join("test-models.json");
    fs::write(&models_file, TEST_MODELS).expect("the list is written");
    CodeQuestions::open(Some(&CodeQuestionsConfig {
        api_key: ApiKey::for_test("test-key"),
        checkout: checkout.path().to_path_buf(),
        models_file,
    }))
}

/// Asks and waits; the answer and the line under it.
async fn ask(code: &CodeQuestions, question: &str) -> (Result<String, CodeQuestionError>, String) {
    let (record, answer) = code.ask(question).expect("code questions are on");
    let answer = answer.await;
    (answer, record.summary())
}

const QUESTION: &str = "How does your code handle timers?";

#[tokio::test]
async fn a_request_holds_the_instructions_the_question_and_the_two_tools_alone() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud
        .calls("search_code", json!({"words": "set_timer"}))
        .await;
    cloud.says("It is in src/features/timers.rs.").await;
    let code = cloud.code_questions(&checkout);

    let (answer, _) = ask(&code, QUESTION).await;

    assert_eq!(
        answer.expect("answered"),
        "It is in src/features/timers.rs."
    );
    let bodies = cloud.bodies().await;
    assert_eq!(bodies.len(), 2);

    // Every key of the body is here: nothing else is sent.
    let search = json!({"type": "function", "function": {
        "name": "search_code",
        "description": "Search every file of the published repository for fixed words, in any \
            letter case. It returns at most 50 lines, each as path:line: text. Use it to find \
            where something is.",
        "parameters": {
            "type": "object",
            "properties": {"words": {
                "type": "string",
                "description": "The exact words to find, on one line. Not a pattern.",
            }},
            "required": ["words"],
            "additionalProperties": false,
        },
    }});
    let read = json!({"type": "function", "function": {
        "name": "read_code",
        "description": "Read 100 lines of one file of the published repository, starting at a \
            line you choose.",
        "parameters": {
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "description": "The file as search_code writes it, such as src/main.rs.",
                },
                "first_line": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "The first line to read. Leave it out to start at line 1.",
                },
            },
            "required": ["path"],
            "additionalProperties": false,
        },
    }});
    let system = json!({"role": "system", "content": [{"type": "text", "text": INSTRUCTIONS}]});
    let user = json!({"role": "user", "content": QUESTION});
    let first = json!({
        "model": "vendor/first-1",
        "messages": [system, user],
        "max_tokens": 2048,
        "tools": [search, read],
        "stream": true,
        "provider": {"data_collection": "deny", "zdr": true, "require_parameters": true},
        "plugins": [{"id": "web", "enabled": false}],
    });
    assert_eq!(bodies[0], first, "{:#}", bodies[0]);

    let mut second = first;
    second["messages"] = json!([
        system,
        user,
        {"role": "assistant", "tool_calls": [{
            "id": "call_1",
            "type": "function",
            "function": {"name": "search_code", "arguments": "{\"words\":\"set_timer\"}"},
        }]},
        {"role": "tool", "tool_call_id": "call_1",
         "content": "src/features/timers.rs:1: fn set_timer() {}\n"},
    ]);
    assert_eq!(bodies[1], second, "{:#}", bodies[1]);
}

#[tokio::test]
async fn nothing_that_stayed_at_home_is_in_any_request_of_a_whole_run() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    checkout.write(".env", "OPENROUTER_API_KEY=CANARY-env\n");
    checkout.write("notes/private.md", "CANARY-note\n");
    checkout.write("data/jarvis.sqlite3", "CANARY-database\n");
    checkout.write("unpushed.rs", "CANARY-unpushed\n");
    checkout.git(&["add", "unpushed.rs"]);
    checkout.git(&["commit", "--quiet", "-m", "not pushed"]);
    checkout.write(
        "src/features/timers.rs",
        "fn set_timer() {} // CANARY-edit\n",
    );
    // A model that goes looking.
    cloud.calls("search_code", json!({"words": "CANARY"})).await;
    cloud.calls("read_code", json!({"path": ".env"})).await;
    cloud
        .calls("read_code", json!({"path": "notes/private.md"}))
        .await;
    cloud
        .calls("read_code", json!({"path": "data/jarvis.sqlite3"}))
        .await;
    cloud
        .calls("read_code", json!({"path": "unpushed.rs"}))
        .await;
    cloud
        .calls("read_code", json!({"path": "src/features/timers.rs"}))
        .await;
    cloud.says("Done.").await;
    let code = cloud.code_questions(&checkout);

    let (answer, summary) = ask(&code, QUESTION).await;

    assert_eq!(answer.expect("answered"), "Done.");
    let bodies = cloud.bodies().await;
    assert_eq!(bodies.len(), 7);
    for (at, body) in bodies.iter().enumerate() {
        assert_eq!(
            body["provider"],
            json!({"data_collection": "deny", "zdr": true, "require_parameters": true}),
            "request {at}"
        );
        assert_eq!(body["plugins"], json!([{"id": "web", "enabled": false}]));
        let body = body.to_string();
        // The search words are the model's own, and come back with its call.
        let body = body.replace(r#"{\"words\":\"CANARY\"}"#, "");
        assert!(!body.contains("CANARY"), "request {at}: {body}");
        assert!(!body.contains("test-key"), "request {at}");
    }
    assert!(
        summary.starts_with("first: 7 steps, 700 tokens in and 70 out, published code "),
        "{summary}"
    );
    assert!(
        summary.ends_with(" of 2026-11-21. Files read: src/features/timers.rs."),
        "{summary}"
    );
}

#[tokio::test]
async fn each_failure_is_one_request_and_one_spoken_line() {
    const LIMIT: &str = "The cloud key has reached its limit.";
    const NO_HOST: &str = "I found no host for that model that keeps nothing. Try another model.";
    const NONE: &str = "The cloud gave me no answer.";
    let named = json!({"error": {"code": 403, "message": "CANARY",
                        "metadata": {"limit_source": "openrouter_key_limit"}}});
    let plain = json!({"error": {"code": 0, "message": "CANARY"}});
    let cases = [
        (401, plain.clone(), "The cloud does not accept the key."),
        (402, plain.clone(), LIMIT),
        (403, named, LIMIT),
        (403, plain.clone(), NONE),
        (404, plain.clone(), NO_HOST),
        (503, plain.clone(), NO_HOST),
        (
            429,
            plain.clone(),
            "The cloud is busy. Try again in a moment.",
        ),
        (408, plain.clone(), "That took too long, so I stopped."),
        (500, plain.clone(), NONE),
        (400, plain.clone(), NONE),
    ];
    let checkout = CodeQuestions::test_checkout();
    for (status, body, line) in cases {
        let cloud = CodeQuestions::fake_cloud().await;
        cloud.fails(status, body).await;
        let code = cloud.code_questions(&checkout);

        let (answer, _) = ask(&code, QUESTION).await;

        let error = answer.expect_err("it failed");
        assert_eq!(error.line(), line, "status {status}: {error:?}");
        // Neither the question nor what the provider said is kept in the error.
        let kept = crate::error_chain::error_chain(&error) + &format!("{error:?}");
        assert!(
            !kept.contains("CANARY") && !kept.contains("timers"),
            "{kept}"
        );
        assert_eq!(cloud.bodies().await.len(), 1, "status {status}");
    }
}

#[tokio::test]
async fn a_failure_inside_a_started_reply_is_a_failure() {
    // OpenRouter sends the error beside an empty choice. Rig 0.42.0 reads that as
    // a reply that ended for the reason "error", so its code is lost. With no
    // choice, the code is kept.
    let cases = [
        (
            json!([{"index": 0, "delta": {}, "finish_reason": "error"}]),
            "The answer was cut off.",
        ),
        (json!([]), "The cloud key has reached its limit."),
    ];
    let checkout = CodeQuestions::test_checkout();
    for (choices, line) in cases {
        let cloud = CodeQuestions::fake_cloud().await;
        cloud
            .reply(sse(&[
                chunk(json!({"content": "It is in"}), None),
                json!({
                    "id": "gen-test",
                    "object": "chat.completion.chunk",
                    "created": 0,
                    "model": "vendor/first-1",
                    "error": {"code": 402, "message": "CANARY"},
                    "choices": choices,
                }),
            ]))
            .await;
        let code = cloud.code_questions(&checkout);

        let (answer, _) = ask(&code, QUESTION).await;

        let error = answer.expect_err("it failed");
        assert_eq!(error.line(), line, "{error:?}");
        assert_eq!(cloud.bodies().await.len(), 1);
    }
}

#[tokio::test]
async fn a_refused_connection_cannot_be_reached() {
    let checkout = CodeQuestions::test_checkout();
    let code = CodeQuestions::offline(&checkout);

    let (answer, _) = ask(&code, QUESTION).await;

    let error = answer.expect_err("it failed");
    assert!(matches!(error, CodeQuestionError::Unreachable), "{error:?}");
    assert_eq!(
        error.line(),
        "I cannot reach OpenRouter, so I cannot look into my code right now. \
         What runs at home still works."
    );
}

const NO_INTERNET: &str = "There is no internet, so I cannot reach OpenRouter.";
const NOT_ANSWERING: &str = "OpenRouter is not answering. The internet itself works.";

#[tokio::test]
async fn with_no_internet_nothing_is_sent_to_openrouter() {
    let checkout = CodeQuestions::test_checkout();
    for reached in [Reach::Unanswered, Reach::Unreachable] {
        let cloud = CodeQuestions::fake_cloud().await;
        cloud.says("unused").await;
        let (internet, checks) = InternetHandle::scripted(&[reached]).await;
        let code = cloud.code_questions(&checkout).with_internet(internet);

        let (record, answer) = code.ask(QUESTION).expect("it is on");
        let answer = answer.await;

        let error = answer.expect_err("there is no internet");
        assert_eq!(error.line(), NO_INTERNET, "{reached:?}: {error:?}");
        assert!(cloud.bodies().await.is_empty(), "{reached:?}");
        assert!(!record.sent_anything(), "{reached:?}");
        assert_eq!(
            checks.load(Ordering::SeqCst),
            2,
            "the question asked for one"
        );
    }
}

#[tokio::test]
async fn the_internet_that_is_back_is_found_by_the_question_itself() {
    let checkout = CodeQuestions::test_checkout();
    let cloud = CodeQuestions::fake_cloud().await;
    cloud.says("It is back.").await;
    let (internet, _) = InternetHandle::scripted(&[Reach::Unanswered, Reach::Answered]).await;
    let code = cloud.code_questions(&checkout).with_internet(internet);

    let (answer, _) = ask(&code, QUESTION).await;

    assert_eq!(answer.expect("it is answered"), "It is back.");
}

#[tokio::test]
async fn online_a_question_waits_for_no_check() {
    let checkout = CodeQuestions::test_checkout();
    let cloud = CodeQuestions::fake_cloud().await;
    cloud.says("Yes.").await;
    let (internet, checks) = InternetHandle::scripted(&[Reach::Answered]).await;
    let code = cloud.code_questions(&checkout).with_internet(internet);

    let (answer, _) = ask(&code, QUESTION).await;

    assert_eq!(answer.expect("it is answered"), "Yes.");
    assert_eq!(checks.load(Ordering::SeqCst), 1, "only the first one");
}

/// A check that is not running never stops a question, whatever it last found,
/// and neither does a state that is not known yet.
#[tokio::test]
async fn a_check_that_is_not_running_never_stops_a_question() {
    let checkout = CodeQuestions::test_checkout();
    let stopped = InternetHandle::without_a_monitor(Reach::Unreachable).await;
    let unknown = InternetHandle::not_yet_checked();
    for internet in [stopped, unknown] {
        let cloud = CodeQuestions::fake_cloud().await;
        cloud.says("Answered.").await;
        let code = cloud.code_questions(&checkout).with_internet(internet);

        let (answer, _) = ask(&code, QUESTION).await;

        assert_eq!(answer.expect("it is answered"), "Answered.");
    }
}

/// A question that could not reach OpenRouter tells a service that is down from
/// no internet by a check made then.
#[tokio::test]
async fn a_question_that_cannot_reach_openrouter_says_which_is_missing() {
    let cases: [(&[Reach], &str); 3] = [
        (&[Reach::Answered], NOT_ANSWERING),
        (&[Reach::Answered, Reach::Unanswered], NO_INTERNET),
        (&[Reach::Answered, Reach::Unreachable], NO_INTERNET),
    ];
    let checkout = CodeQuestions::test_checkout();
    for (answers, line) in cases {
        let (internet, checks) = InternetHandle::scripted(answers).await;
        let code = CodeQuestions::offline(&checkout).with_internet(internet);

        let (answer, _) = ask(&code, QUESTION).await;

        let error = answer.expect_err("nothing listens there");
        assert_eq!(error.line(), line, "{answers:?}: {error:?}");
        assert_eq!(checks.load(Ordering::SeqCst), 2, "{answers:?}");
    }
}

#[tokio::test]
async fn without_a_running_check_an_unreachable_openrouter_is_said_as_before() {
    let checkout = CodeQuestions::test_checkout();
    let internet = InternetHandle::without_a_monitor(Reach::Answered).await;
    let code = CodeQuestions::offline(&checkout).with_internet(internet);

    let (answer, _) = ask(&code, QUESTION).await;

    let error = answer.expect_err("nothing listens there");
    assert!(matches!(error, CodeQuestionError::Unreachable), "{error:?}");
}

/// No runtime here: anything that tried to reach the network while opening would
/// panic for want of one.
#[test]
fn opening_with_a_key_asks_nothing_of_the_network() {
    let checkout = CodeQuestions::test_checkout();

    let code = open_for_tests(&checkout);

    assert!(code.is_ready());
    assert!(code.models().is_ok());
}

#[tokio::test]
async fn without_a_published_revision_nothing_is_sent() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    checkout.git(&["update-ref", "-d", "refs/remotes/origin/dev"]);
    let code = cloud.code_questions(&checkout);

    let (record, answer) = code.ask(QUESTION).expect("it is on");
    let answer = answer.await;

    assert_eq!(
        answer.expect_err("it failed").line(),
        "I cannot find the published version of my code."
    );
    assert!(!record.sent_anything());
    assert!(cloud.bodies().await.is_empty());
}

#[tokio::test]
async fn without_a_key_nothing_can_be_asked() {
    let code = CodeQuestions::open(None);

    assert!(!code.is_ready());
    assert!(code.setup_error().is_none());
    assert_eq!(code.ask(QUESTION).err(), Some(OFF));
    assert_eq!(code.models().err(), Some(OFF));
    assert!(!code.select("first"));
}

#[tokio::test]
async fn a_bad_model_list_leaves_code_questions_off_with_one_clear_error() {
    let folder = tempfile::tempdir().expect("a temporary directory");
    let models_file = folder.path().join("code-models.json");
    for content in [None, Some("{")] {
        if let Some(content) = content {
            fs::write(&models_file, content).expect("written");
        }

        let code = CodeQuestions::open(Some(&CodeQuestionsConfig {
            api_key: ApiKey::for_test("test-key"),
            checkout: folder.path().to_path_buf(),
            models_file: models_file.clone(),
        }));

        assert!(!code.is_ready());
        let error = code.setup_error().expect("it says what is wrong");
        let line = crate::error_chain::error_chain(error);
        assert!(line.starts_with("the model list "), "{line}");
        assert!(line.contains("code-models.json cannot be used: "), "{line}");
        assert_eq!(code.ask(QUESTION).err(), Some(UNUSABLE));
    }
}

#[tokio::test]
async fn the_first_model_is_asked_until_another_is_chosen() {
    let cloud = CodeQuestions::fake_cloud().await;
    let checkout = CodeQuestions::test_checkout();
    cloud.says("one").await;
    cloud.says("two").await;
    let code = cloud.code_questions(&checkout);

    let (_, first) = ask(&code, QUESTION).await;
    assert!(code.select("SECOND"));
    assert!(!code.select("third"));
    let (_, second) = ask(&code, QUESTION).await;

    let models: Vec<Value> = cloud
        .bodies()
        .await
        .iter()
        .map(|body| body["model"].clone())
        .collect();
    assert_eq!(models, ["vendor/first-1", "vendor/second-2"]);
    assert!(first.starts_with("first: 1 step,"), "{first}");
    assert!(second.starts_with("second: 1 step,"), "{second}");
}
