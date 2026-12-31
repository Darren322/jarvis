use futures_util::StreamExt as _;
use rig_agent::{
    AgentBuilder,
    agent::{MultiTurnStreamItem, PromptResponse, StreamingError},
    prelude::{CompletionError, CompletionModel},
    streaming::StreamedAssistantContent,
    tool::Tool,
};
use rig_core::{
    completion::{CompletionRequest, CompletionResponse, Document, Usage},
    message::{AssistantContent, DocumentMediaType, Message, Text, UserContent},
    streaming::StreamingCompletionResponse,
    test_utils::{MockCompletionModel, MockStreamEvent},
};
use serde_json::{Value, json};
use std::{collections::HashMap, time::Duration};
use tokio::sync::{mpsc, oneshot};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use crate::{
    clients::local_llm::LocalLlm,
    config::LocalLlmConfig,
    features::assistant::{
        Assistant,
        error::AssistantError,
        run_observer::RunObserver,
        run_report::{
            AssistantRun, AssistantRunError, CallUsage, ModelStage, RunOutcome, ToolStageOutcome,
        },
    },
    features::{panel::ShownPanel, stats::machine::SystemMachine},
    tools::system_status_tool::SystemStatusTool,
};

use super::{
    MAX_TEXT_DELTA_BYTES, RECALL_NOTE, RECALL_NOTE_FOR_ONE, REMARK_NOTE, ToolUse, UNASKED_NOTE,
    UNASKED_NOTE_FOR_ONE, consume_stream, send_text_deltas,
};

impl Assistant {
    /// Runs the production streaming path and drains visible deltas, as the
    /// CLI does. Tests that inspect individual deltas call `respond_stream`.
    pub(crate) async fn respond(
        &self,
        prompt: &str,
        history: &[Message],
    ) -> Result<AssistantRun, Box<AssistantRunError>> {
        self.respond_with_recall(prompt, history, &[], &[]).await
    }

    /// Same as `respond`, with the history split and recalled memories supplied
    /// as the session does.
    async fn respond_with_recall(
        &self,
        prompt: &str,
        earlier_history: &[Message],
        latest_exchange: &[Message],
        documents: &[Document],
    ) -> Result<AssistantRun, Box<AssistantRunError>> {
        self.respond_with_facts(prompt, None, earlier_history, latest_exchange, documents)
            .await
    }

    /// Same, with the facts message the session reads for the request.
    async fn respond_with_facts(
        &self,
        prompt: &str,
        facts: Option<&Message>,
        earlier_history: &[Message],
        latest_exchange: &[Message],
        documents: &[Document],
    ) -> Result<AssistantRun, Box<AssistantRunError>> {
        let (deltas, mut receiver) = mpsc::channel(16);
        let drain = async { while receiver.recv().await.is_some() {} };
        let (result, ()) = tokio::join!(
            self.respond_stream(
                prompt,
                ToolUse::Offered,
                None,
                facts,
                earlier_history,
                latest_exchange,
                documents,
                deltas
            ),
            drain
        );
        result
    }
}

/// One scripted streamed model turn: visible text, then the final event.
pub(crate) fn streamed_text(text: &str, usage: Usage) -> Vec<MockStreamEvent> {
    vec![
        MockStreamEvent::text(text),
        MockStreamEvent::final_response(usage),
    ]
}

#[derive(Clone)]
struct PendingCompletionModel;

impl CompletionModel for PendingCompletionModel {
    async fn completion(
        &self,
        _request: CompletionRequest,
    ) -> Result<CompletionResponse, CompletionError> {
        // The assistant only streams; this path is never used.
        unreachable!("Assistant uses the streaming path")
    }

    async fn stream(
        &self,
        _request: CompletionRequest,
    ) -> Result<StreamingCompletionResponse, CompletionError> {
        // Simulate a provider that accepts the request but never streams.
        std::future::pending().await
    }
}

fn assert_incomplete_model(stage: &ModelStage, turn: usize) {
    assert_eq!(stage.turn, turn);
    assert!(!stage.completed);
    assert!(stage.elapsed.is_none());
    assert!(matches!(&stage.usage, CallUsage::Unavailable));
}

#[tokio::test]
async fn assistant_text_run_returns_success_report_without_tools() {
    let model =
        MockCompletionModel::from_stream_turns([streamed_text("JARVIS ONLINE", Usage::new())]);
    let agent = crate::tools::register(
        AgentBuilder::new(model),
        crate::features::panel::channel().0,
        crate::features::timers::channel().0,
        Default::default(),
    )
    .build();
    let assistant = Assistant::new(agent);

    let run = assistant
        .respond("Reply with exactly: JARVIS ONLINE", &[])
        .await
        .expect("assistant should return a text response");

    assert_eq!(run.response.output, "JARVIS ONLINE");
    assert!(matches!(run.report.outcome, RunOutcome::Success));
    assert!(run.report.observations_available);
    assert!(run.report.tool_stages.is_empty());
    assert_eq!(run.report.model_stages.len(), 1);
    let stage = &run.report.model_stages[0];
    assert_eq!(stage.turn, 1);
    assert!(stage.completed);
    assert!(stage.elapsed.is_some());
    assert!(matches!(&stage.usage, CallUsage::Unavailable));
}

#[tokio::test]
async fn assistant_reports_usage_per_run_and_marks_missing_usage_unavailable() {
    let expected = Usage {
        input_tokens: 17,
        output_tokens: 9,
        total_tokens: 26,
        cached_input_tokens: 3,
        cache_creation_input_tokens: 4,
        tool_use_prompt_tokens: 5,
        reasoning_tokens: 6,
    };
    let model = MockCompletionModel::from_stream_turns([
        streamed_text("usage reported", expected),
        streamed_text("usage omitted", Usage::new()),
    ]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );

    let first = assistant
        .respond("first run", &[])
        .await
        .expect("first run succeeds");
    let second = assistant
        .respond("independent second run", &[])
        .await
        .expect("second run succeeds");

    assert_eq!(model_handle.request_count(), 2);
    assert!(first.report.observations_available);
    assert!(second.report.observations_available);
    assert_eq!(first.report.model_stages.len(), 1);
    assert_eq!(second.report.model_stages.len(), 1);
    assert_eq!(first.report.model_stages[0].turn, 1);
    assert_eq!(second.report.model_stages[0].turn, 1);

    match &first.report.model_stages[0].usage {
        CallUsage::Normalized(actual) => assert_eq!(actual, &expected),
        CallUsage::Unavailable => panic!("reported usage must be preserved"),
    }
    assert!(matches!(
        &second.report.model_stages[0].usage,
        CallUsage::Unavailable
    ));
}

#[tokio::test(start_paused = true)]
async fn streaming_run_times_out_while_waiting_for_the_provider_stream() {
    let agent = crate::tools::register(
        AgentBuilder::new(PendingCompletionModel),
        crate::features::panel::channel().0,
        crate::features::timers::channel().0,
        Default::default(),
    )
    .build();
    let assistant = Assistant::new(agent);
    let (delta_tx, _delta_rx) = mpsc::channel(2);

    let error = assistant
        .respond_stream(
            "Hello",
            ToolUse::Offered,
            None,
            None,
            &[],
            &[],
            &[],
            delta_tx,
        )
        .await
        .expect_err("pending provider stream should hit the Assistant deadline");

    assert!(matches!(&error.error, AssistantError::RunTimeout));
    assert!(matches!(&error.report.outcome, RunOutcome::TimedOut));
    assert_eq!(error.report.model_stages.len(), 1);
    assert_incomplete_model(&error.report.model_stages[0], 1);
}

#[tokio::test]
async fn provider_prompt_failure_reports_incomplete_model_stage_and_keeps_error_chain() {
    let model =
        MockCompletionModel::from_stream_turns([vec![MockStreamEvent::error("provider failed")]]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );

    let error = assistant
        .respond("Hello", &[])
        .await
        .expect_err("provider failure must be returned");

    assert!(matches!(&error.error, AssistantError::Stream(_)));
    assert!(matches!(&error.report.outcome, RunOutcome::PromptFailed));
    assert!(error.report.observations_available);
    assert_eq!(error.report.model_stages.len(), 1);
    assert_incomplete_model(&error.report.model_stages[0], 1);

    let mut source: &(dyn std::error::Error + 'static) = error.as_ref();
    let completion_error = loop {
        if let Some(completion_error) = source.downcast_ref::<CompletionError>() {
            break completion_error;
        }
        source = source
            .source()
            .expect("completion error source chain continues");
    };
    assert!(matches!(
        completion_error,
        CompletionError::ProviderError(message) if message == "provider failed"
    ));
    assert_eq!(model_handle.request_count(), 1);
}

#[test]
fn empty_final_response_is_classified_as_invalid_response() {
    let result = super::finalize_response(
        PromptResponse::new(" \n\t", Usage::new()),
        RunObserver::default(),
        Duration::ZERO,
    );

    let error = result.expect_err("blank final response must be rejected");
    assert!(matches!(&error.error, AssistantError::InvalidResponse));
    assert!(matches!(&error.report.outcome, RunOutcome::InvalidResponse));
}

#[tokio::test]
async fn visible_text_arrives_before_final_and_is_split_at_utf8_boundaries() {
    let expected_text = format!("🙂{}", "a".repeat(MAX_TEXT_DELTA_BYTES * 2));
    let stream_prefix = futures_util::stream::iter([
        Ok::<_, StreamingError>(MultiTurnStreamItem::StreamAssistantItem(
            StreamedAssistantContent::ReasoningDelta {
                id: "reasoning-1".to_string(),
                provider_id: None,
                reasoning: "private reasoning".to_string(),
            },
        )),
        Ok(MultiTurnStreamItem::StreamAssistantItem(
            StreamedAssistantContent::Text(Text::new(expected_text.clone())),
        )),
    ]);
    let (release_final, final_gate) = oneshot::channel();
    let stream_final = futures_util::stream::once(async move {
        let _ = final_gate.await;
        Ok(MultiTurnStreamItem::FinalResponse(PromptResponse::new(
            "canonical final response",
            Usage::new(),
        )))
    });
    let stream = stream_prefix.chain(stream_final);
    let (delta_tx, mut delta_rx) = mpsc::channel(4);
    let consume = tokio::spawn(consume_stream(Box::pin(stream), delta_tx));

    let mut chunks = vec![
        delta_rx
            .recv()
            .await
            .expect("the first visible delta should arrive before the final response"),
    ];
    while let Ok(delta) = delta_rx.try_recv() {
        chunks.push(delta);
    }
    assert!(
        !consume.is_finished(),
        "consumer is still waiting for the gated native final response"
    );
    assert!(
        chunks
            .iter()
            .all(|delta| delta.text.len() <= MAX_TEXT_DELTA_BYTES)
    );
    assert_eq!(
        chunks
            .iter()
            .map(|delta| delta.text.as_str())
            .collect::<String>(),
        expected_text
    );

    let _ = release_final.send(());
    let response = consume
        .await
        .expect("consumer task should settle")
        .expect("gated stream should finish");
    assert_eq!(response.output, "canonical final response");
}

#[tokio::test]
async fn stream_protocol_errors_are_typed_and_do_not_claim_success() {
    let missing_final_stream = futures_util::stream::iter([Ok::<_, StreamingError>(
        MultiTurnStreamItem::StreamAssistantItem(StreamedAssistantContent::Text(Text::new(
            "partial output",
        ))),
    )]);
    let (delta_tx, mut delta_rx) = mpsc::channel(2);
    let error = consume_stream(Box::pin(missing_final_stream), delta_tx)
        .await
        .expect_err("stream without FinalResponse must fail");
    assert!(matches!(error, AssistantError::MissingFinalResponse));
    assert_eq!(
        delta_rx
            .recv()
            .await
            .expect("partial text was streamed")
            .text,
        "partial output"
    );

    let closed_stream = futures_util::stream::iter([Ok::<_, StreamingError>(
        MultiTurnStreamItem::StreamAssistantItem(StreamedAssistantContent::Text(Text::new(
            "not deliverable",
        ))),
    )]);
    let (delta_tx, delta_rx) = mpsc::channel(1);
    drop(delta_rx);
    let error = consume_stream(Box::pin(closed_stream), delta_tx)
        .await
        .expect_err("closed delta receiver must stop stream consumption");
    assert!(matches!(error, AssistantError::DeltaReceiverClosed));
}

#[tokio::test]
async fn assistant_stream_keeps_documents_out_of_history_and_preserves_tool_report() {
    let first_usage = Usage {
        input_tokens: 11,
        output_tokens: 4,
        total_tokens: 15,
        cached_input_tokens: 0,
        cache_creation_input_tokens: 0,
        tool_use_prompt_tokens: 0,
        reasoning_tokens: 0,
    };
    let document = Document {
        id: "memory-1".to_string(),
        text: "retrieved context should not become conversation history".to_string(),
        additional_props: HashMap::new(),
    };
    let model = MockCompletionModel::from_stream_turns(vec![
        vec![
            MockStreamEvent::tool_call(
                "tool-1",
                SystemStatusTool::<SystemMachine>::NAME,
                serde_json::json!({}),
            )
            .with_call_id("provider-call-1"),
            MockStreamEvent::final_response(first_usage),
        ],
        vec![
            MockStreamEvent::reasoning_delta("private reasoning"),
            MockStreamEvent::text("The system is online."),
            MockStreamEvent::final_response(Usage::new()),
        ],
    ]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let earlier_history = vec![
        Message::user("older question"),
        Message::assistant("older answer"),
    ];
    let latest_exchange = vec![
        Message::user("latest question"),
        Message::assistant("latest answer"),
    ];
    let (delta_tx, mut delta_rx) = mpsc::channel(8);

    let run = assistant
        .respond_stream(
            "Check the system status.",
            ToolUse::Offered,
            None,
            None,
            &earlier_history,
            &latest_exchange,
            std::slice::from_ref(&document),
            delta_tx,
        )
        .await
        .expect("native stream with a valid tool roundtrip should succeed");
    let mut streamed_text = String::new();
    while let Some(delta) = delta_rx.recv().await {
        streamed_text.push_str(&delta.text);
    }

    assert_eq!(run.response.output, "The system is online.");
    assert_eq!(streamed_text, "The system is online.");
    assert_eq!(run.report.model_stages.len(), 2);
    assert!(run.report.model_stages[0].completed);
    assert_eq!(run.report.model_stages[0].turn, 1);
    assert_eq!(
        run.report.model_stages[0].usage,
        CallUsage::Normalized(first_usage)
    );
    assert!(run.report.model_stages[1].completed);
    assert_eq!(run.report.model_stages[1].turn, 2);
    assert_eq!(run.report.model_stages[1].usage, CallUsage::Unavailable);
    assert_eq!(run.report.tool_stages.len(), 1);
    assert_eq!(run.report.tool_stages[0].turn, 1);
    assert!(!run.report.tool_stages[0].internal_call_id.is_empty());
    assert_eq!(run.report.tool_stages[0].outcome, ToolStageOutcome::Success);

    let requests = model_handle.requests();
    assert_eq!(requests.len(), 2);
    // Recall travels in the message history, never in Rig's `documents`
    // field, so it cannot move in front of the earlier conversation.
    assert!(requests[0].documents.is_empty());
    assert!(requests[1].documents.is_empty());
    assert_eq!(requests[0].max_tokens, Some(1024));
    assert_eq!(requests[0].tools.len(), 8);
    assert_eq!(requests[1].tools.len(), 8);
    let memory_message = Message::User {
        content: vec![UserContent::document(
            document.to_string(),
            Some(DocumentMediaType::TXT),
        )],
    };
    let prompt_message = Message::user("Check the system status.");
    let noted_prompt = Message::user(format!("Check the system status.{RECALL_NOTE_FOR_ONE}"));
    // Turn 1: earlier history, memory, latest exchange, prompt. Turn 2 keeps
    // that order and appends the native tool call and its correlated result.
    let turn_one: Vec<Message> = requests[0].chat_history.to_vec();
    assert_eq!(
        turn_one,
        vec![
            earlier_history[0].clone(),
            earlier_history[1].clone(),
            memory_message.clone(),
            latest_exchange[0].clone(),
            latest_exchange[1].clone(),
            noted_prompt
        ]
    );
    let turn_two: Vec<Message> = requests[1].chat_history.to_vec();
    assert_eq!(turn_two.len(), 8);
    assert_eq!(turn_two[..6], turn_one[..]);
    assert!(matches!(
        &turn_two[6],
        Message::Assistant { content, .. }
            if matches!(content.first(), Some(AssistantContent::ToolCall(_)))
    ));
    assert!(matches!(
        &turn_two[7],
        Message::User { content }
            if matches!(content.first(), Some(UserContent::ToolResult(_)))
    ));

    let messages = run
        .response
        .messages()
        .expect("native streamed response includes the Rig transcript");
    assert!(!format!("{messages:?}").contains(&document.text));
    // Rig returns the prompt and everything after it, never the input history
    // the recall message rode in on.
    assert_eq!(messages.first(), Some(&prompt_message));
    assert!(!messages.contains(&memory_message));
    let assistant_tool_call = messages.iter().find_map(|message| {
        let Message::Assistant { content, .. } = message else {
            return None;
        };
        content.iter().find_map(|content| match content {
            AssistantContent::ToolCall(tool_call) => Some(tool_call),
            _ => None,
        })
    });
    let tool_result = messages.iter().find_map(|message| {
        let Message::User { content } = message else {
            return None;
        };
        content.iter().find_map(|content| match content {
            UserContent::ToolResult(result) => Some(result),
            _ => None,
        })
    });
    assert_eq!(
        assistant_tool_call
            .expect("Rig transcript retains native tool call")
            .id,
        tool_result
            .expect("Rig transcript retains correlated tool result")
            .call
    );
}

#[tokio::test]
async fn streaming_policy_rejection_still_records_the_completed_model_call() {
    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::tool_call(
            "tool-1",
            SystemStatusTool::<SystemMachine>::NAME,
            serde_json::json!({}),
        ),
        MockStreamEvent::tool_call(
            "tool-2",
            SystemStatusTool::<SystemMachine>::NAME,
            serde_json::json!({}),
        ),
        MockStreamEvent::final_response(Usage::new()),
    ]]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let (delta_tx, _delta_rx) = mpsc::channel(4);

    let error = assistant
        .respond_stream(
            "Call status twice",
            ToolUse::Offered,
            None,
            None,
            &[],
            &[],
            &[],
            delta_tx,
        )
        .await
        .expect_err("policy must reject multiple tool calls");

    assert!(matches!(
        &error.error,
        AssistantError::Stream(StreamingError::Prompt(_))
    ));
    assert!(matches!(&error.report.outcome, RunOutcome::PromptFailed));
    assert_eq!(model_handle.request_count(), 1);
    assert_eq!(error.report.model_stages.len(), 1);
    assert_eq!(error.report.model_stages[0].turn, 1);
    assert!(error.report.model_stages[0].completed);
    assert_eq!(error.report.model_stages[0].usage, CallUsage::Unavailable);
    assert!(error.report.tool_stages.is_empty());
}

#[tokio::test]
async fn midstream_provider_failure_returns_stream_error_and_partial_text_only() {
    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("partial output"),
        MockStreamEvent::error("stream broke"),
    ]]);
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let (delta_tx, mut delta_rx) = mpsc::channel(4);

    let error = assistant
        .respond_stream(
            "Hello",
            ToolUse::Offered,
            None,
            None,
            &[],
            &[],
            &[],
            delta_tx,
        )
        .await
        .expect_err("midstream provider failure must not produce success");

    assert!(matches!(&error.error, AssistantError::Stream(_)));
    assert!(matches!(&error.report.outcome, RunOutcome::PromptFailed));
    assert_eq!(
        delta_rx
            .recv()
            .await
            .expect("visible partial text was sent")
            .text,
        "partial output"
    );
    assert_eq!(error.report.model_stages.len(), 1);
    assert_incomplete_model(&error.report.model_stages[0], 1);
}

#[tokio::test]
async fn text_deltas_split_at_the_byte_cap_and_never_inside_a_character() {
    async fn chunk_lengths(text: &str) -> Vec<usize> {
        let (deltas, mut receiver) = mpsc::channel(8);
        send_text_deltas(&deltas, text)
            .await
            .expect("receiver is open");
        drop(deltas);
        let mut lengths = Vec::new();
        while let Some(delta) = receiver.recv().await {
            lengths.push(delta.text.len());
        }
        lengths
    }
    let cap = MAX_TEXT_DELTA_BYTES;

    assert_eq!(chunk_lengths("").await, Vec::<usize>::new());
    assert_eq!(chunk_lengths(&"a".repeat(cap)).await, vec![cap]);
    assert_eq!(chunk_lengths(&"a".repeat(cap + 1)).await, vec![cap, 1]);
    // A 4-byte character that would straddle the cap moves whole to the next chunk.
    let straddling = format!("{}🙂", "a".repeat(cap - 1));
    assert_eq!(chunk_lengths(&straddling).await, vec![cap - 1, 4]);
}

/// An OpenAI-compatible streaming answer: the text, then a stop chunk.
fn text_response(text: &str) -> ResponseTemplate {
    let chunks = [
        json!({"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "m",
            "choices": [{"index": 0, "delta": {"role": "assistant", "content": text},
                "finish_reason": null}]}),
        json!({"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "m",
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}),
    ];
    let mut body = String::new();
    for chunk in chunks {
        body.push_str(&format!("data: {chunk}\n\n"));
    }
    body.push_str("data: [DONE]\n\n");
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

/// A production assistant (system prompt included) talking to `server`.
fn wire_assistant(server: &MockServer) -> Assistant {
    let config = LocalLlmConfig {
        base_url: format!("{}/v1", server.uri()),
        health_url: format!("{}/health", server.uri()),
        model: "test-model".to_string(),
    };
    let local_llm = LocalLlm::new(&config).expect("LocalLlm should build");
    Assistant::new(
        crate::tools::register(
            AgentBuilder::new(local_llm.model()).preamble("system prompt"),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    )
}

/// Answers every chat completion with the same text.
async fn answering_server(text: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(text_response(text))
        .mount(&server)
        .await;
    server
}

/// One request's messages as `(role, text)`, in wire order.
type WireMessages = Vec<(String, String)>;

/// Every recorded request's messages.
async fn wire_messages(server: &MockServer) -> Vec<WireMessages> {
    let requests = server
        .received_requests()
        .await
        .expect("request recording should be enabled");
    requests
        .iter()
        .map(|request| {
            let body: Value = request
                .body_json()
                .expect("completion request should contain JSON");
            body["messages"]
                .as_array()
                .expect("request carries a message array")
                .iter()
                .map(|message| {
                    let role = message["role"].as_str().unwrap_or_default().to_owned();
                    let text = match &message["content"] {
                        Value::String(text) => text.clone(),
                        parts => parts
                            .as_array()
                            .map(|parts| {
                                parts
                                    .iter()
                                    .filter_map(|part| part["text"].as_str())
                                    .collect::<String>()
                            })
                            .unwrap_or_default(),
                    };
                    (role, text)
                })
                .collect()
        })
        .collect()
}

fn recalled(id: &str, text: &str) -> Document {
    Document {
        id: id.to_string(),
        text: text.to_string(),
        additional_props: HashMap::new(),
    }
}

fn wire(role: &str, text: &str) -> (String, String) {
    (role.to_owned(), text.to_owned())
}

/// A stored exchange as the session keeps it: the prompt, then the answer.
fn exchange(question: &str, answer: &str) -> Vec<Message> {
    vec![Message::user(question), Message::assistant(answer)]
}

/// A stored exchange that used a tool: four messages, one batch.
fn tool_exchange(question: &str, answer: &str) -> Vec<Message> {
    vec![
        Message::user(question),
        Message::Assistant {
            id: None,
            content: vec![AssistantContent::tool_call(
                "call-1",
                SystemStatusTool::<SystemMachine>::NAME,
                json!({}),
            )],
        },
        Message::tool_result(
            "call-1",
            SystemStatusTool::<SystemMachine>::NAME,
            "all systems nominal",
        ),
        Message::assistant(answer),
    ]
}

#[tokio::test]
async fn recalled_memories_sit_before_the_last_exchange_on_the_wire() {
    let cat = recalled("m1", "My cat is Miso.");
    let tea = recalled("m2", "I drink oolong.");
    let cat_text = "<file id: m1>\nMy cat is Miso.\n</file>\n";
    let both_text =
        "<file id: m1>\nMy cat is Miso.\n</file>\n<file id: m2>\nI drink oolong.\n</file>\n";
    let system = || wire("system", "system prompt");
    let prompt = || wire("user", "new question");
    // Memories were sent with it, so a note follows it.
    let noted_prompt = || wire("user", &format!("new question{RECALL_NOTE_FOR_ONE}"));
    let noted_for_two = || wire("user", &format!("new question{RECALL_NOTE}"));

    struct Case {
        name: &'static str,
        earlier: Vec<Message>,
        latest: Vec<Message>,
        documents: Vec<Document>,
        expected: WireMessages,
    }
    let cases = [
        Case {
            name: "no history: memories go directly before the prompt",
            earlier: vec![],
            latest: vec![],
            documents: vec![cat.clone()],
            expected: vec![system(), wire("user", cat_text), noted_prompt()],
        },
        Case {
            name: "one batch: memories go before it",
            earlier: vec![],
            latest: exchange("q1", "a1"),
            documents: vec![cat.clone()],
            expected: vec![
                system(),
                wire("user", cat_text),
                wire("user", "q1"),
                wire("assistant", "a1"),
                noted_prompt(),
            ],
        },
        Case {
            name: "two batches: only the last stays after the memories",
            earlier: exchange("q1", "a1"),
            latest: exchange("q2", "a2"),
            documents: vec![cat.clone(), tea.clone()],
            expected: vec![
                system(),
                wire("user", "q1"),
                wire("assistant", "a1"),
                wire("user", both_text),
                wire("user", "q2"),
                wire("assistant", "a2"),
                noted_for_two(),
            ],
        },
        Case {
            name: "a tool-call last batch moves as four messages",
            earlier: exchange("q1", "a1"),
            latest: tool_exchange("q2", "a2"),
            documents: vec![cat.clone()],
            expected: vec![
                system(),
                wire("user", "q1"),
                wire("assistant", "a1"),
                wire("user", cat_text),
                wire("user", "q2"),
                wire("assistant", ""),
                wire("tool", "all systems nominal"),
                wire("assistant", "a2"),
                noted_prompt(),
            ],
        },
        Case {
            name: "no recall: no memory message",
            earlier: exchange("q1", "a1"),
            latest: exchange("q2", "a2"),
            documents: vec![],
            expected: vec![
                system(),
                wire("user", "q1"),
                wire("assistant", "a1"),
                wire("user", "q2"),
                wire("assistant", "a2"),
                prompt(),
            ],
        },
    ];

    for case in cases {
        let server = answering_server("ok").await;
        let assistant = wire_assistant(&server);
        assistant
            .respond_with_recall("new question", &case.earlier, &case.latest, &case.documents)
            .await
            .expect("the run should succeed");

        let requests = wire_messages(&server).await;
        assert_eq!(requests, vec![case.expected], "{}", case.name);
    }
}

#[tokio::test]
async fn a_memory_he_did_not_ask_for_has_a_note_that_lets_it_go_unsaid() {
    let cat = recalled("m1", "My cat is Miso.");
    let tea = recalled("m2", "I drink oolong.");
    let cases = [
        (vec![cat.clone()], UNASKED_NOTE_FOR_ONE),
        (vec![cat, tea], UNASKED_NOTE),
    ];
    for (documents, note) in cases {
        let server = answering_server("ok").await;
        let assistant = wire_assistant(&server).bringing_up();
        assistant
            .respond_with_recall("new question", &[], &[], &documents)
            .await
            .expect("the run should succeed");

        let requests = wire_messages(&server).await;
        assert_eq!(
            requests[0].last(),
            Some(&wire("user", &format!("new question{note}")))
        );
    }
}

#[tokio::test]
async fn a_remark_sent_with_a_memory_keeps_only_its_own_note_in_the_conversation() {
    let server = answering_server("ok").await;
    let assistant = wire_assistant(&server);
    let (deltas, _receiver) = mpsc::channel(8);

    let run = assistant
        .respond_stream(
            "Time to sleep",
            ToolUse::Remark,
            None,
            None,
            &[],
            &[],
            &[recalled("m1", "My cat is Miso.")],
            deltas,
        )
        .await
        .expect("the run should succeed");

    let remark = ToolUse::Remark.prompt_for_model("Time to sleep");
    let sent = wire_messages(&server).await.remove(0);
    assert_eq!(
        sent.last(),
        Some(&wire("user", &format!("{remark}{RECALL_NOTE_FOR_ONE}")))
    );
    let kept = run.response.messages().expect("the transcript is there");
    assert_eq!(kept.first(), Some(&Message::user(remark)));
}

#[tokio::test]
async fn a_changed_recall_leaves_the_older_conversation_as_an_exact_prefix() {
    let server = answering_server("answer").await;
    let assistant = wire_assistant(&server);
    // What the session stores for each run: the run's own batch, no recall.
    let mut batches: Vec<Vec<Message>> = Vec::new();
    let prompts = [
        "first question",
        "second question",
        "third question",
        "fourth question",
    ];
    for (index, prompt) in prompts.iter().enumerate() {
        let (earlier, latest): (Vec<Message>, Vec<Message>) = match batches.split_last() {
            Some((last, older)) => (older.concat(), last.clone()),
            None => (vec![], vec![]),
        };
        let run = assistant
            .respond_with_recall(
                prompt,
                &earlier,
                &latest,
                &[recalled("m", &format!("Recall number {index}."))],
            )
            .await
            .expect("run should succeed");
        batches.push(
            run.response
                .messages()
                .expect("native streamed response includes the Rig transcript")
                .to_vec(),
        );
    }

    let requests = wire_messages(&server).await;
    assert_eq!(requests.len(), 4);
    let memory_index = |request: &WireMessages| {
        request
            .iter()
            .position(|(_, text)| text.starts_with("<file id: m>"))
            .expect("every request carries its recalled memory")
    };
    // Everything before a request's memory message (the system prompt and the
    // older batches) is byte-identical at the start of the next request.
    for pair in requests.windows(2) {
        let boundary = memory_index(&pair[0]);
        assert_eq!(pair[0][..boundary], pair[1][..boundary]);
    }
    // The third request's cached region is non-trivial: system, first batch.
    assert_eq!(memory_index(&requests[2]), 3);
    let fourth = &requests[3];
    assert_eq!(
        fourth[3..],
        [
            wire("user", "second question"),
            wire("assistant", "answer"),
            wire("user", "<file id: m>\nRecall number 3.\n</file>\n"),
            wire("user", "third question"),
            wire("assistant", "answer"),
            wire("user", &format!("fourth question{RECALL_NOTE_FOR_ONE}")),
        ]
    );
    assert!(
        !fourth
            .iter()
            .any(|(_, text)| text.contains("Recall number 0.")
                || text.contains("Recall number 1.")
                || text.contains("Recall number 2."))
    );
}

/// An answer cut off by the token limit, as the server sends for a warm-up.
fn truncated_response() -> ResponseTemplate {
    let chunks = [
        json!({"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "m",
            "choices": [{"index": 0, "delta": {"role": "assistant", "content": "The"},
                "finish_reason": null}]}),
        json!({"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "m",
            "choices": [{"index": 0, "delta": {}, "finish_reason": "length"}]}),
    ];
    let mut body = String::new();
    for chunk in chunks {
        body.push_str(&format!("data: {chunk}\n\n"));
    }
    body.push_str("data: [DONE]\n\n");
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

/// Every recorded request's whole JSON body.
async fn wire_bodies(server: &MockServer) -> Vec<Value> {
    server
        .received_requests()
        .await
        .expect("request recording should be enabled")
        .iter()
        .map(|request| {
            request
                .body_json()
                .expect("completion request should contain JSON")
        })
        .collect()
}

#[tokio::test]
async fn a_warm_up_is_the_exact_start_of_the_next_request_and_asks_for_one_token() {
    struct Case {
        name: &'static str,
        latest: Vec<Message>,
    }
    let cases = [
        Case {
            name: "a plain last exchange",
            latest: exchange("q3", "a3"),
        },
        Case {
            name: "a last exchange that used a tool",
            latest: tool_exchange("q3", "a3"),
        },
    ];

    for case in cases {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(truncated_response())
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(text_response("answer"))
            .mount(&server)
            .await;
        let assistant = wire_assistant(&server);
        let earlier = [exchange("q1", "a1"), exchange("q2", "a2")].concat();

        // What the session hands over after a trim: everything up to the last prompt.
        let warmup = super::CacheWarmup::new(earlier.clone(), case.latest[0].clone());
        assistant
            .warm_cache(warmup)
            .await
            .expect("a truncated answer is all a warm-up needs");
        assistant
            .respond_with_recall("new question", &earlier, &case.latest, &[])
            .await
            .expect("the run should succeed");

        let messages = wire_messages(&server).await;
        let (warm, next) = (&messages[0], &messages[1]);
        assert_eq!(
            *warm,
            [
                wire("system", "system prompt"),
                wire("user", "q1"),
                wire("assistant", "a1"),
                wire("user", "q2"),
                wire("assistant", "a2"),
                wire("user", "q3"),
            ],
            "{}",
            case.name
        );
        assert_eq!(*warm, next[..warm.len()], "{}", case.name);

        // The tools are part of the prompt the server caches, so they must match too.
        let bodies = wire_bodies(&server).await;
        assert_eq!(bodies[0]["tools"], bodies[1]["tools"], "{}", case.name);
        assert!(bodies[0]["tools"].is_array(), "{}", case.name);
        assert_eq!(bodies[0]["max_tokens"], json!(1), "{}", case.name);
    }
}

#[tokio::test(start_paused = true)]
async fn a_warm_up_stops_waiting_at_its_deadline() {
    let assistant = Assistant::new(AgentBuilder::new(PendingCompletionModel).build());
    let warmup = super::CacheWarmup::new(Vec::new(), Message::user("q1"));
    let started = tokio::time::Instant::now();

    let result = assistant.warm_cache(warmup).await;

    assert!(matches!(result, Err(AssistantError::RunTimeout)));
    assert_eq!(started.elapsed(), super::WARMUP_DEADLINE);
}

/// A facts message as the session builds it, in a short form for these tests.
fn facts_message_for_tests() -> Message {
    Message::user("Saved facts about the user.\n- My sister is called Mia.\n")
}

#[tokio::test]
async fn the_facts_message_starts_every_request_and_stays_out_of_history() {
    let model = MockCompletionModel::from_stream_turns([
        streamed_text("first answer", Usage::new()),
        streamed_text("second answer", Usage::new()),
        streamed_text("third answer", Usage::new()),
    ]);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let facts = facts_message_for_tests();

    let first = assistant
        .respond_with_facts("first question", Some(&facts), &[], &[], &[])
        .await
        .expect("the first run succeeds");
    // Two runs with the same list: the second adds history behind the same start.
    assistant
        .respond_with_facts(
            "second question",
            Some(&facts),
            &[],
            &exchange("first question", "first answer"),
            &[recalled("m1", "Miso is a cat.")],
        )
        .await
        .expect("the second run succeeds");
    // An empty list: no facts message at all.
    assistant
        .respond_with_facts("third question", None, &[], &[], &[])
        .await
        .expect("the third run succeeds");

    let requests = model_handle.requests();
    let history = |index: usize| -> Vec<Message> { requests[index].chat_history.to_vec() };
    assert_eq!(
        history(0),
        [facts.clone(), Message::user("first question")],
        "the facts message is the first message, before the prompt"
    );
    // Facts, the recalled memories (no earlier history), the last exchange, the prompt.
    assert_eq!(history(1).len(), 5);
    assert_eq!(history(1)[0], facts);
    assert_eq!(history(1)[2], Message::user("first question"));
    assert_eq!(
        history(0)[..1],
        history(1)[..1],
        "the same list sends an identical prefix"
    );
    assert_eq!(history(2), [Message::user("third question")]);

    // Rig returns the prompt and what follows it, never the input history the
    // facts rode in on, so the conversation the session stores never holds them.
    let messages = first
        .response
        .messages()
        .expect("native streamed response includes the Rig transcript");
    assert_eq!(messages.first(), Some(&Message::user("first question")));
    assert!(!messages.contains(&facts));
}

#[tokio::test]
async fn the_facts_message_sits_directly_after_the_system_prompt_on_the_wire() {
    let facts = facts_message_for_tests();
    let facts_text = "Saved facts about the user.\n- My sister is called Mia.\n";
    let system = || wire("system", "system prompt");

    struct Case {
        name: &'static str,
        facts: Option<Message>,
        earlier: Vec<Message>,
        latest: Vec<Message>,
        documents: Vec<Document>,
        expected: WireMessages,
    }
    let cases = [
        Case {
            name: "no history",
            facts: Some(facts.clone()),
            earlier: vec![],
            latest: vec![],
            documents: vec![],
            expected: vec![
                system(),
                wire("user", facts_text),
                wire("user", "new question"),
            ],
        },
        Case {
            name: "history and recalled memories: the facts still come first",
            facts: Some(facts.clone()),
            earlier: exchange("q1", "a1"),
            latest: exchange("q2", "a2"),
            documents: vec![recalled("m1", "My cat is Miso.")],
            expected: vec![
                system(),
                wire("user", facts_text),
                wire("user", "q1"),
                wire("assistant", "a1"),
                wire("user", "<file id: m1>\nMy cat is Miso.\n</file>\n"),
                wire("user", "q2"),
                wire("assistant", "a2"),
                wire("user", &format!("new question{RECALL_NOTE_FOR_ONE}")),
            ],
        },
        Case {
            name: "an empty list adds no message",
            facts: None,
            earlier: exchange("q1", "a1"),
            latest: exchange("q2", "a2"),
            documents: vec![],
            expected: vec![
                system(),
                wire("user", "q1"),
                wire("assistant", "a1"),
                wire("user", "q2"),
                wire("assistant", "a2"),
                wire("user", "new question"),
            ],
        },
    ];

    for case in cases {
        let server = answering_server("ok").await;
        let assistant = wire_assistant(&server);
        assistant
            .respond_with_facts(
                "new question",
                case.facts.as_ref(),
                &case.earlier,
                &case.latest,
                &case.documents,
            )
            .await
            .expect("the run should succeed");

        assert_eq!(
            wire_messages(&server).await,
            vec![case.expected],
            "{}",
            case.name
        );
    }
}

#[tokio::test]
async fn a_warm_up_carries_the_facts_message_so_it_begins_like_the_next_request() {
    let facts = facts_message_for_tests();
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(truncated_response())
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(text_response("answer"))
        .mount(&server)
        .await;
    let assistant = wire_assistant(&server);
    let earlier = [exchange("q1", "a1"), exchange("q2", "a2")].concat();
    let latest = tool_exchange("q3", "a3");

    // What the session hands over after a trim, with the facts it sent that turn.
    let warmup =
        super::CacheWarmup::new(earlier.clone(), latest[0].clone()).with_facts(Some(facts.clone()));
    assistant
        .warm_cache(warmup)
        .await
        .expect("a truncated answer is all a warm-up needs");
    assistant
        .respond_with_facts("new question", Some(&facts), &earlier, &latest, &[])
        .await
        .expect("the run should succeed");

    let messages = wire_messages(&server).await;
    let (warm, next) = (&messages[0], &messages[1]);
    assert_eq!(
        *warm,
        [
            wire("system", "system prompt"),
            wire(
                "user",
                "Saved facts about the user.\n- My sister is called Mia.\n"
            ),
            wire("user", "q1"),
            wire("assistant", "a1"),
            wire("user", "q2"),
            wire("assistant", "a2"),
            wire("user", "q3"),
        ]
    );
    assert_eq!(*warm, next[..warm.len()], "byte-identical, facts included");
    let bodies = wire_bodies(&server).await;
    assert_eq!(bodies[0]["tools"], bodies[1]["tools"]);
}

#[test]
fn the_model_request_timeout_outlasts_every_deadline_that_relies_on_it() {
    let backstop = crate::clients::local_llm::MODEL_REQUEST_TIMEOUT;

    assert!(backstop > super::WARMUP_DEADLINE);
    assert!(backstop > super::RUN_DEADLINE);
}

#[tokio::test]
async fn both_requests_of_a_search_name_the_tool_and_the_label_goes() {
    let turns = vec![
        vec![
            MockStreamEvent::tool_call("call_close", "close_panel", json!({})),
            MockStreamEvent::final_response(Usage::new()),
        ],
        streamed_text("Jarvis: Try Busan.", Usage::new()),
    ];
    let (run, requests) = run_with_screen(
        "Fun in Korea?",
        ToolUse::Search,
        Some(&ShownPanel::Stats),
        &[],
        turns,
    )
    .await;

    let asked = "Fun in Korea?\n\n(Call web_search for this. It also shows the results on the \
                 screen.)";
    let first = format!("{asked}\n\n(On your screen now: the stats.)");
    assert_eq!(messages(&requests[0]), [Message::user(first)]);
    assert_eq!(messages(&requests[1])[0], Message::user(asked));
    assert_eq!(run.response.output(), "Try Busan.");
    let kept = run.response.messages().expect("the run's messages");
    assert_eq!(kept[0], Message::user(asked));
    assert_eq!(kept.last(), Some(&Message::assistant("Try Busan.")));
}

/// One run with `screen` on the screen: the finished run and what the model was
/// sent. The model is scripted to answer `turns`.
async fn run_with_screen(
    prompt: &str,
    tools: ToolUse,
    screen: Option<&ShownPanel>,
    documents: &[Document],
    turns: Vec<Vec<MockStreamEvent>>,
) -> (AssistantRun, Vec<CompletionRequest>) {
    let model = MockCompletionModel::from_stream_turns(turns);
    let model_handle = model.clone();
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(model),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    let (deltas, mut receiver) = mpsc::channel(16);
    let drain = async { while receiver.recv().await.is_some() {} };
    let (run, ()) = tokio::join!(
        assistant.respond_stream(prompt, tools, screen, None, &[], &[], documents, deltas),
        drain
    );
    (run.expect("the run succeeds"), model_handle.requests())
}

fn built(title: &str) -> ShownPanel {
    ShownPanel::Built {
        title: title.to_owned(),
    }
}

fn calendar(title: &str) -> ShownPanel {
    ShownPanel::Calendar {
        title: title.to_owned(),
    }
}

/// The messages of a request, as a list.
fn messages(request: &CompletionRequest) -> Vec<Message> {
    request.chat_history.to_vec()
}

#[tokio::test]
async fn each_panel_is_named_after_the_prompt_and_no_panel_adds_nothing() {
    let cases = [
        (None, "Hello"),
        (
            Some(ShownPanel::Stats),
            "Hello\n\n(On your screen now: the stats.)",
        ),
        (
            Some(ShownPanel::Camera),
            "Hello\n\n(On your screen now: the camera.)",
        ),
        (
            Some(built("Shopping")),
            "Hello\n\n(On your screen now: a panel called Shopping.)",
        ),
        (
            Some(calendar("This week")),
            "Hello\n\n(On your screen now: the calendar, This week.)",
        ),
    ];
    for (screen, sent) in cases {
        let (run, requests) = run_with_screen(
            "Hello",
            ToolUse::Offered,
            screen.as_ref(),
            &[],
            vec![streamed_text("Hi.", Usage::new())],
        )
        .await;

        assert_eq!(messages(&requests[0]), [Message::user(sent)], "{screen:?}");
        let kept = run.response.messages().expect("the run's messages");
        assert_eq!(kept[0], Message::user("Hello"), "{screen:?}");
    }
}

#[tokio::test]
async fn only_the_first_request_of_a_run_names_the_panel() {
    let turns = vec![
        vec![
            MockStreamEvent::tool_call("call_close", "close_panel", json!({})),
            MockStreamEvent::final_response(Usage::new()),
        ],
        streamed_text("Done.", Usage::new()),
    ];
    let (run, requests) = run_with_screen(
        "Close that.",
        ToolUse::Offered,
        Some(&ShownPanel::Stats),
        &[],
        turns,
    )
    .await;

    let noted = Message::user("Close that.\n\n(On your screen now: the stats.)");
    assert_eq!(messages(&requests[0]), [noted]);
    let second = messages(&requests[1]);
    assert_eq!(second.len(), 3);
    assert_eq!(second[0], Message::user("Close that."));
    let kept = run.response.messages().expect("the run's messages");
    assert_eq!(kept[0], Message::user("Close that."));
    assert_eq!(kept[1..3], second[1..]);
}

#[tokio::test]
async fn the_screen_note_stands_between_the_remark_and_the_recall_note() {
    let document = Document {
        id: "memory".to_owned(),
        text: "Darren likes tea".to_owned(),
        additional_props: HashMap::new(),
    };
    let turns = vec![
        vec![
            MockStreamEvent::tool_call("call_time", "current_time", json!({})),
            MockStreamEvent::final_response(Usage::new()),
        ],
        streamed_text("Night.", Usage::new()),
    ];
    let (run, requests) = run_with_screen(
        "Time to sleep",
        ToolUse::Remark,
        Some(&ShownPanel::Camera),
        std::slice::from_ref(&document),
        turns,
    )
    .await;

    let screen = "\n\n(On your screen now: the camera.)";
    let sent = format!("Time to sleep{REMARK_NOTE}{screen}{RECALL_NOTE_FOR_ONE}");
    assert_eq!(messages(&requests[0])[1], Message::user(sent));
    // The second request keeps the other notes, so only this one is read again.
    let again = format!("Time to sleep{REMARK_NOTE}{RECALL_NOTE_FOR_ONE}");
    assert_eq!(messages(&requests[1])[1], Message::user(again));
    assert_eq!(messages(&requests[1])[0], messages(&requests[0])[0]);
    let kept = run.response.messages().expect("the run's messages");
    assert_eq!(
        kept[0],
        Message::user(format!("Time to sleep{REMARK_NOTE}"))
    );
}

#[tokio::test]
async fn a_run_jarvis_starts_itself_is_told_nothing_about_the_screen() {
    let (_run, requests) = run_with_screen(
        "Remind the user about the tea.",
        ToolUse::Forbidden,
        Some(&ShownPanel::Stats),
        &[],
        vec![streamed_text("Your tea.", Usage::new())],
    )
    .await;

    assert_eq!(
        messages(&requests[0]),
        [Message::user("Remind the user about the tea.")]
    );
}
