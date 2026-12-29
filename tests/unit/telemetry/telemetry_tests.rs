use std::{
    net::TcpListener,
    sync::OnceLock,
    time::{Duration, Instant},
};

use rig_agent::{
    AgentBuilder,
    tool::{Tool, ToolContext},
};
use serde_json::{Value, json};
use tracing::{Dispatch, instrument::WithSubscriber as _};
use tracing_subscriber::Registry;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use super::*;
use crate::{clients::local_llm::LocalLlm, config::LocalLlmConfig, features::assistant::Assistant};

const PROMPT_MARK: &str = "PrivatePromptMark";
const REPLY_MARK: &str = "PrivateReplyMark";
const ARGUMENT_MARK: &str = "PrivateArgumentMark";
const RESULT_MARK: &str = "PrivateResultMark";
const TOOL_ERROR_MARK: &str = "PrivateToolErrorMark";
const SERVER_ERROR_MARK: &str = "PrivateServerErrorMark";
const INVENTED_TOOL_MARK: &str = "PrivateInventedToolMark";
const MARKS: [&str; 7] = [
    PROMPT_MARK,
    REPLY_MARK,
    ARGUMENT_MARK,
    RESULT_MARK,
    TOOL_ERROR_MARK,
    SERVER_ERROR_MARK,
    INVENTED_TOOL_MARK,
];
/// The label that makes [`MarkedTimer`] fail.
const FAILING_LABEL: &str = "fails";

/// Stands in for `set_timer`, the one tool name whose arguments carry free
/// text, so the policy accepts the call and the result holds its own mark.
struct MarkedTimer;

#[derive(Debug, thiserror::Error)]
#[error("{TOOL_ERROR_MARK}")]
struct MarkedToolError;

impl Tool for MarkedTimer {
    const NAME: &'static str = "set_timer";
    type Args = Value;
    type Output = Value;
    type Error = MarkedToolError;

    fn description(&self) -> String {
        "Sets a timer.".to_owned()
    }

    fn parameters(&self) -> Value {
        json!({"type": "object"})
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        if args["label"] == FAILING_LABEL {
            return Err(MarkedToolError);
        }
        Ok(json!({"note": RESULT_MARK}))
    }
}

/// With only one subscriber ever registered, `tracing` asks whichever thread
/// meets a callsite first whether it is wanted, and other tests run Rig with
/// none. A second one, kept for the whole process, stops that.
fn keep_callsites_alive() {
    static SECOND: OnceLock<Dispatch> = OnceLock::new();
    SECOND.get_or_init(|| Dispatch::new(Registry::default()));
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime builds")
}

fn config(traces_url: String) -> TelemetryConfig {
    TelemetryConfig { traces_url }
}

fn sse(chunks: &[Value]) -> ResponseTemplate {
    let mut body = String::new();
    for chunk in chunks {
        body.push_str(&format!("data: {chunk}\n\n"));
    }
    body.push_str("data: [DONE]\n\n");
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

fn chunk(delta: Value, finish_reason: Option<&str>) -> Value {
    json!({"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "m",
        "choices": [{"index": 0, "delta": delta, "finish_reason": finish_reason}]})
}

fn usage(prompt_tokens: u32, completion_tokens: u32) -> Value {
    json!({"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "m", "choices": [],
        "usage": {"prompt_tokens": prompt_tokens, "completion_tokens": completion_tokens,
            "total_tokens": prompt_tokens + completion_tokens}})
}

fn tool_call(name: &str, label: &str) -> ResponseTemplate {
    let arguments = json!({"label": label, "minutes": 5}).to_string();
    let call = json!({"role": "assistant", "tool_calls": [{"index": 0, "id": "call_1",
        "type": "function", "function": {"name": name, "arguments": arguments}}]});
    sse(&[
        chunk(call, None),
        chunk(json!({}), Some("tool_calls")),
        usage(4_321, 87),
    ])
}

fn reply(text: &str) -> ResponseTemplate {
    sse(&[
        chunk(json!({"role": "assistant", "content": text}), None),
        chunk(json!({}), Some("stop")),
        usage(5_432, 98),
    ])
}

/// One run through the production client, policy and agent loop, with a model
/// server that answers with `turns` in order. Content telemetry is on, which
/// Jarvis never does, so that Rig records every private text it can and the
/// allowed list is all that stands between it and the viewer.
async fn run_model(turns: Vec<ResponseTemplate>) -> bool {
    let server = MockServer::start().await;
    for turn in turns {
        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .respond_with(turn)
            .up_to_n_times(1)
            .mount(&server)
            .await;
    }
    let local_llm = LocalLlm::new(&LocalLlmConfig {
        base_url: format!("{}/v1", server.uri()),
        health_url: format!("{}/health", server.uri()),
        model: "test-model".to_owned(),
    })
    .expect("the model client builds");
    // The policy offers every Jarvis tool, so all of them are registered; then
    // the marked one takes `set_timer`'s place.
    let agent = crate::tools::register(
        AgentBuilder::new(local_llm.model()),
        crate::features::panel::channel().0,
        crate::features::timers::channel().0,
        Default::default(),
    )
    .tool(MarkedTimer)
    .record_content_telemetry(true)
    .build();
    Assistant::new(agent)
        .respond(PROMPT_MARK, &[])
        .await
        .is_ok()
}

/// A pretend viewer that takes every export.
async fn viewer() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/traces"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    server
}

/// Collects what `work` traces, ends the exporter and returns every byte the
/// viewer was sent: paths, headers and bodies.
fn exported<F: Future>(work: F) -> Vec<u8> {
    keep_callsites_alive();
    let runtime = runtime();
    let viewer = runtime.block_on(viewer());
    let (telemetry, dispatch) = Telemetry::build(&config(viewer.uri())).expect("telemetry builds");
    runtime.block_on(work.with_subscriber(dispatch));
    telemetry.shutdown().expect("the viewer takes the traces");

    let requests = runtime
        .block_on(viewer.received_requests())
        .expect("the viewer records requests");
    let mut bytes = Vec::new();
    for request in requests {
        bytes.extend_from_slice(request.url.as_str().as_bytes());
        for (name, value) in &request.headers {
            bytes.extend_from_slice(name.as_str().as_bytes());
            bytes.extend_from_slice(value.as_bytes());
        }
        bytes.extend_from_slice(&request.body);
    }
    bytes
}

fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|window| window == needle)
}

/// Field `number` of a protobuf message holding `value`, shorter than 128
/// bytes.
fn field(number: u8, value: &[u8]) -> Vec<u8> {
    let length = u8::try_from(value.len()).expect("a short field");
    assert!(length < 128, "a one-byte length");
    [&[(number << 3) | 2, length], value].concat()
}

/// OTLP's `Span.name`.
fn span_name(name: &str) -> Vec<u8> {
    field(5, name.as_bytes())
}

/// OTLP's `KeyValue` with a string: the key, then `AnyValue.string_value`.
/// Rig counts tokens in `u64`, which `tracing` hands on as text.
fn attribute(key: &str, value: &str) -> Vec<u8> {
    let string_value = field(1, value.as_bytes());
    [field(1, key.as_bytes()), field(2, &string_value)].concat()
}

fn assert_no_marks(bytes: &[u8], marks: &[&str]) {
    let leaked: Vec<&str> = marks
        .iter()
        .copied()
        .filter(|mark| contains(bytes, mark.as_bytes()))
        .collect();
    assert!(leaked.is_empty(), "sent to the viewer: {leaked:?}");
}

#[test]
fn a_model_run_sends_its_names_and_token_counts_and_none_of_its_words() {
    let bytes = exported(async {
        assert!(
            run_model(vec![
                tool_call("set_timer", ARGUMENT_MARK),
                reply(REPLY_MARK),
            ])
            .await,
            "a tool call and a reply succeed"
        );
        assert!(
            run_model(vec![tool_call("set_timer", FAILING_LABEL), reply("done")]).await,
            "a failing tool still gets a reply"
        );
        assert!(
            !run_model(vec![sse(&[
                json!({"error": {"message": SERVER_ERROR_MARK}})
            ])])
            .await,
            "an error from the model server fails the run"
        );
        assert!(
            !run_model(vec![tool_call(INVENTED_TOOL_MARK, "x")]).await,
            "the policy stops a tool it does not have"
        );
    });

    assert_no_marks(&bytes, &MARKS);
    for name in ["invoke_agent", "chat_streaming", "execute_tool"] {
        assert!(contains(&bytes, &span_name(name)), "no span {name}");
    }
    for (key, value) in [
        ("gen_ai.usage.input_tokens", "4321"),
        ("gen_ai.usage.output_tokens", "87"),
        ("gen_ai.usage.input_tokens", "5432"),
        ("gen_ai.usage.output_tokens", "98"),
    ] {
        assert!(
            contains(&bytes, &attribute(key, value)),
            "no {key} of {value}"
        );
    }
    for kept in ["gen_ai.tool.name", "set_timer", "test-model", "jarvis"] {
        assert!(contains(&bytes, kept.as_bytes()), "{kept} did not arrive");
    }
}

/// Everything `tracing` lets a caller write that is not an attribute by name:
/// the `otel.*` fields, a message, an error and a field nobody listed.
#[test]
fn no_text_of_a_span_or_an_event_is_sent() {
    const MARK: &str = "PrivateHandMadeMark";
    let bytes = exported(async {
        let private = MARK.to_owned();
        let error = std::io::Error::other(private.clone());
        let span = tracing::info_span!(
            "hand_made",
            otel.name = private.as_str(),
            otel.status_code = "error",
            otel.status_description = private.as_str(),
            unlisted = private.as_str(),
        );
        span.in_scope(|| {
            tracing::warn!("{private}");
            tracing::error!(
                error = &error as &dyn std::error::Error,
                unlisted = %private,
                "failed: {private}"
            );
        });
        tracing::info_span!("described", otel.status_description = %private).in_scope(|| {});
    });

    assert_no_marks(&bytes, &[MARK]);
    // The span named while running arrives under the fixed name.
    assert!(contains(&bytes, &span_name("span")), "no unnamed span");
    assert!(
        contains(&bytes, &span_name("described")),
        "no described span"
    );
    assert!(!contains(&bytes, b"unlisted"), "an unlisted name was sent");
}

#[test]
fn only_jarvis_and_rig_are_collected_from_info_up() {
    let bytes = exported(async {
        tracing::info_span!("own_info").in_scope(|| {});
        tracing::debug_span!("own_debug").in_scope(|| {});
        tracing::info_span!(target: "rig::completions", "rig_info").in_scope(|| {});
        tracing::info_span!(target: "hyper::client", "other_info").in_scope(|| {});
    });

    for (name, sent) in [
        ("own_info", true),
        ("own_debug", false),
        ("rig_info", true),
        ("other_info", false),
    ] {
        assert_eq!(contains(&bytes, &span_name(name)), sent, "{name}");
    }
}

#[test]
fn an_address_with_a_path_is_used_as_written() {
    keep_callsites_alive();
    let runtime = runtime();
    let viewer = runtime.block_on(async {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/otlp/v1/traces"))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
        server
    });
    // `localhost` is a name, so this also goes through the local-only resolver.
    let address = format!(
        "http://localhost:{}/otlp/v1/traces",
        viewer.address().port()
    );
    let (telemetry, dispatch) = Telemetry::build(&config(address)).expect("telemetry builds");

    tracing::dispatcher::with_default(&dispatch, || {
        tracing::info_span!("one").in_scope(|| {});
    });
    telemetry.shutdown().expect("the viewer takes the traces");

    runtime.block_on(viewer.verify());
}

#[test]
fn without_a_setting_nothing_is_built() {
    let started = Telemetry::start(None).expect("nothing can fail");

    assert!(started.is_none());
}

#[test]
fn an_address_off_the_lan_is_refused() {
    for address in [
        "http://example.com:4318",
        "http://8.8.8.8:4318",
        "https://traces.example.org/v1/traces",
    ] {
        let refused = Telemetry::start(Some(&config(address.to_owned())));

        assert!(
            matches!(
                refused,
                Err(TelemetryError::Endpoint(LocalEndpointError::NonLocalHost))
            ),
            "{address}"
        );
    }
}

/// The listener is never accepted from: the connection opens and no answer
/// comes. Enough spans end to make the exporter send while the run goes on.
#[test]
fn a_viewer_that_never_answers_delays_neither_the_work_nor_the_end() {
    keep_callsites_alive();
    let silent = TcpListener::bind("127.0.0.1:0").expect("a local port");
    let address = format!("http://{}", silent.local_addr().expect("its address"));
    let (telemetry, dispatch) = Telemetry::build(&config(address)).expect("telemetry builds");

    let started = Instant::now();
    tracing::dispatcher::with_default(&dispatch, || {
        for _ in 0..MAX_QUEUED_SPANS + MAX_SPANS_PER_EXPORT + 1 {
            tracing::info_span!("turn").in_scope(|| {});
        }
    });
    let worked = started.elapsed();
    let ending = Instant::now();
    let ended = telemetry.shutdown();
    let waited = ending.elapsed();

    assert!(worked < Duration::from_secs(1), "the work took {worked:?}");
    assert!(
        matches!(ended, Err(TelemetryError::Shutdown(_))),
        "the viewer never took them"
    );
    assert!(
        waited < Duration::from_millis(1_500),
        "the end took {waited:?}"
    );
}
