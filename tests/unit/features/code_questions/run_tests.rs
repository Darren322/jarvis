use std::time::Duration;

use rig_agent::prelude::{CompletionError, CompletionModel};
use rig_core::{
    completion::{CompletionRequest, CompletionResponse, FinishReason, Usage},
    message::Message,
    streaming::{StreamFinal, StreamingCompletionResponse},
    test_utils::{MockCompletionModel, MockStreamEvent},
};
use serde_json::json;

use super::{INSTRUCTIONS, MAX_ANSWER_BYTES, MAX_MODEL_TURNS, answer};
use crate::clients::openrouter::OpenRouter;
use crate::features::code_questions::{
    error::CodeQuestionError, record::RunRecord, repo::PublishedRepo, tests::TestCheckout,
};

type Turn = Vec<MockStreamEvent>;

const QUESTION: &str = "How does your code handle timers?";

fn says(text: &str) -> Turn {
    vec![
        MockStreamEvent::text(text),
        MockStreamEvent::final_response(Usage::new()),
    ]
}

fn calls(name: &str, arguments: serde_json::Value) -> Turn {
    vec![
        MockStreamEvent::tool_call("call_1", name, arguments),
        MockStreamEvent::final_response(Usage::new()),
    ]
}

fn searches() -> Turn {
    calls("search_code", json!({"words": "timer"}))
}

fn checkout() -> TestCheckout {
    TestCheckout::new(&[("src/a.rs", "fn set_timer() {}\n")])
}

async fn run<M: CompletionModel + 'static>(
    model: M,
    checkout: &TestCheckout,
) -> Result<String, CodeQuestionError> {
    let repo = PublishedRepo::new(checkout.path().to_path_buf());
    answer(model, &repo, QUESTION, &RunRecord::new("small")).await
}

async fn run_turns(turns: Vec<Turn>) -> (Result<String, CodeQuestionError>, MockCompletionModel) {
    let model = MockCompletionModel::from_stream_turns(turns);
    let checkout = checkout();
    (run(model.clone(), &checkout).await, model)
}

#[tokio::test]
async fn every_request_has_the_instructions_the_two_tools_and_a_cap_on_the_reply() {
    let (result, model) = run_turns(vec![searches(), says("Done.")]).await;

    result.expect("answered");
    let requests = model.requests();
    assert_eq!(requests.len(), 2);
    for request in requests {
        let mut tools: Vec<&str> = request.tools.iter().map(|tool| &*tool.name).collect();
        tools.sort_unstable();
        assert_eq!(tools, ["read_code", "search_code"]);
        assert_eq!(request.max_tokens, Some(2_048));
        let history = format!("{:?}", request.chat_history);
        assert!(history.contains(QUESTION), "{history}");
        assert_eq!(
            request.chat_history.first(),
            Some(&Message::System {
                content: INSTRUCTIONS.to_owned()
            })
        );
    }
}

#[tokio::test]
async fn a_question_takes_ten_requests_and_never_an_eleventh() {
    assert_eq!(MAX_MODEL_TURNS, 10);
    for (searching, answered) in [(9, true), (10, false)] {
        let mut turns: Vec<Turn> = (0..searching).map(|_| searches()).collect();
        turns.push(says("Done."));

        let (result, model) = run_turns(turns).await;

        assert_eq!(model.request_count(), 10, "{searching}");
        match result {
            Ok(answer) => assert!(answered, "{answer}"),
            Err(error) => {
                assert!(!answered, "{error:?}");
                assert!(
                    matches!(error, CodeQuestionError::TooManySteps),
                    "{error:?}"
                );
            }
        }
    }
}

/// A model that answers only after `delay`, on tokio's paused clock. The clock is
/// paused here, after `git` has run, because a paused clock does not wait for a
/// process.
struct SlowModel {
    answer: MockCompletionModel,
    delay: Duration,
}

impl CompletionModel for SlowModel {
    async fn completion(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse, CompletionError> {
        self.answer.completion(request).await
    }

    async fn stream(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamingCompletionResponse, CompletionError> {
        tokio::time::pause();
        tokio::time::sleep(self.delay).await;
        self.answer.stream(request).await
    }
}

#[tokio::test]
async fn a_question_is_given_up_on_after_sixty_seconds() {
    for (seconds, answered) in [(59, true), (61, false)] {
        let model = SlowModel {
            answer: MockCompletionModel::from_stream_turns([says("Done.")]),
            delay: Duration::from_secs(seconds),
        };
        let checkout = checkout();

        let result = run(model, &checkout).await;
        tokio::time::resume();

        match result {
            Ok(answer) => assert!(answered, "{seconds}: {answer}"),
            Err(error) => {
                assert!(!answered, "{seconds}: {error:?}");
                assert!(matches!(error, CodeQuestionError::TooSlow), "{error:?}");
            }
        }
    }
}

#[tokio::test]
async fn only_the_last_reply_is_the_answer() {
    let mut first = vec![
        MockStreamEvent::reasoning("I should look."),
        MockStreamEvent::text("Let me look. "),
    ];
    first.extend(searches());

    let (result, _) = run_turns(vec![first, says("It is in src/a.rs.")]).await;

    assert_eq!(result.expect("answered"), "It is in src/a.rs.");
}

#[tokio::test]
async fn a_reply_the_provider_cut_off_is_no_answer() {
    for (reason, cut) in [
        (FinishReason::Stop, false),
        (FinishReason::Length, true),
        (FinishReason::ContentFilter, true),
        (FinishReason::Other("error".to_owned()), true),
    ] {
        let turn = vec![
            MockStreamEvent::text("It is in"),
            MockStreamEvent::FinalResponse(
                StreamFinal::new("mock", Usage::new()).with_finish_reason(reason.clone()),
            ),
        ];

        let (result, _) = run_turns(vec![turn]).await;

        match result {
            Ok(answer) => assert!(!cut, "{reason:?}: {answer}"),
            Err(error) => {
                assert!(cut, "{reason:?}: {error:?}");
                assert!(matches!(error, CodeQuestionError::CutOff), "{error:?}");
            }
        }
    }
}

#[tokio::test]
async fn a_tool_that_was_not_offered_ends_the_question() {
    let (result, model) = run_turns(vec![
        calls("run_shell", json!({"command": "ls"})),
        says("never"),
    ])
    .await;

    assert!(
        matches!(result, Err(CodeQuestionError::UnknownTool)),
        "{result:?}"
    );
    assert_eq!(model.request_count(), 1);
}

#[tokio::test]
async fn an_answer_is_plain_text_of_a_bounded_length() {
    assert_eq!(MAX_ANSWER_BYTES, 2_048);
    let longest = "a".repeat(2_048);
    // (said, answer)
    let cases = [
        ("  It is\u{1b}[2J here.\r\n ", "It is[2J here.".to_owned()),
        (&longest, longest.clone()),
        (&format!("{longest}b"), longest.clone()),
        // A character is never cut in half.
        (&format!("{}é", "a".repeat(2_047)), "a".repeat(2_047)),
    ];
    for (said, expected) in cases {
        let (result, _) = run_turns(vec![says(said)]).await;

        assert_eq!(result.expect("answered"), expected);
    }
    for said in ["", "  \n ", "\u{7}"] {
        let (result, _) = run_turns(vec![says(said)]).await;

        assert!(
            matches!(result, Err(CodeQuestionError::NoAnswer)),
            "{said:?}: {result:?}"
        );
    }
}

/// A connection that is made and then never answers, on the paused clock. It is
/// paused here, after `git` has run.
struct PausedModel<M>(M);

impl<M: CompletionModel> CompletionModel for PausedModel<M> {
    async fn completion(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse, CompletionError> {
        self.0.completion(request).await
    }

    async fn stream(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamingCompletionResponse, CompletionError> {
        tokio::time::pause();
        self.0.stream(request).await
    }
}

#[tokio::test]
async fn a_connection_that_never_answers_is_given_up_on_after_five_seconds() {
    // It accepts the connection and never answers the TLS greeting.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
    let cloud = OpenRouter::over_https(silent.local_addr().expect("an address"));
    let checkout = checkout();
    let started = tokio::time::Instant::now();

    let result = run(PausedModel(cloud.model("vendor/model")), &checkout).await;
    let waited = started.elapsed();
    tokio::time::resume();

    assert!(
        matches!(result, Err(CodeQuestionError::Unreachable)),
        "{result:?}"
    );
    assert!(
        (Duration::from_secs(5)..Duration::from_secs(6)).contains(&waited),
        "{waited:?}"
    );
}
