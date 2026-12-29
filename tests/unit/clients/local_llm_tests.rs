use rig_agent::AgentBuilder;
use rig_core::{
    message::{Message, UserContent},
    serde_json::{Value, json},
};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use crate::{
    clients::local_llm::LocalLlm,
    config::LocalLlmConfig,
    features::assistant::{Assistant, CallUsage},
    tools::calendar::{CalendarAccess, CalendarFailure},
};

async fn request_bodies(server: &MockServer) -> Vec<Value> {
    let requests = server
        .received_requests()
        .await
        .expect("request recording should be enabled");

    requests
        .iter()
        .filter(|request| request.method.as_str() == "POST")
        .map(|request| {
            assert_eq!(request.url.path(), "/v1/chat/completions");
            request
                .body_json()
                .expect("completion request should contain JSON")
        })
        .collect()
}

/// One OpenAI `chat.completion.chunk` carrying `delta`.
fn chunk(delta: Value, finish_reason: Option<&str>) -> Value {
    json!({
        "id": "chatcmpl-test",
        "object": "chat.completion.chunk",
        "created": 0,
        "model": "test-model",
        "choices": [{"index": 0, "delta": delta, "finish_reason": finish_reason}],
    })
}

/// The trailing usage-only chunk llama.cpp sends when usage is requested.
fn usage_chunk() -> Value {
    json!({
        "id": "chatcmpl-test",
        "object": "chat.completion.chunk",
        "created": 0,
        "model": "test-model",
        "choices": [],
        "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2},
    })
}

/// A server-sent-events body, as a streaming OpenAI-compatible server returns.
fn sse(chunks: &[Value]) -> ResponseTemplate {
    let mut body = String::new();
    for chunk in chunks {
        body.push_str(&format!("data: {chunk}\n\n"));
    }
    body.push_str("data: [DONE]\n\n");
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

fn text_stream(text: &str) -> ResponseTemplate {
    sse(&[
        chunk(json!({"role": "assistant", "content": text}), None),
        chunk(json!({}), Some("stop")),
        usage_chunk(),
    ])
}

/// Builds the production client against `origin` (scheme, host and port).
fn local_assistant(origin: &str) -> (LocalLlm, Assistant) {
    let config = LocalLlmConfig {
        base_url: format!("{origin}/v1"),
        health_url: format!("{origin}/health"),
        model: "test-model".to_string(),
    };
    let local_llm = LocalLlm::new(&config).expect("LocalLlm should build");
    let assistant = Assistant::new(
        crate::tools::register(
            AgentBuilder::new(local_llm.model()),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        )
        .build(),
    );
    (local_llm, assistant)
}

#[tokio::test]
async fn streams_text_from_a_localhost_endpoint_and_health_uses_its_own_url() {
    let server = MockServer::start().await;
    let port = reqwest::Url::parse(&server.uri())
        .expect("WireMock URI should be valid")
        .port()
        .expect("WireMock should use a random port");
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse(&[
            chunk(json!({"role": "assistant", "content": "JARVIS "}), None),
            chunk(json!({"content": "ONLINE"}), None),
            chunk(json!({}), Some("stop")),
            usage_chunk(),
        ]))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/health"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;

    // `localhost` exercises the local-only DNS resolver end to end.
    let (local_llm, assistant) = local_assistant(&format!("http://localhost:{port}"));
    let run = assistant
        .respond("Reply with exactly: JARVIS ONLINE", &[])
        .await
        .expect("a streamed text answer succeeds");
    assert_eq!(run.response.output, "JARVIS ONLINE");

    let bodies = request_bodies(&server).await;
    assert_eq!(bodies.len(), 1);
    assert_eq!(bodies[0]["stream"], true);
    assert_eq!(bodies[0]["max_tokens"], 1024);

    local_llm
        .health_check()
        .await
        .expect("health check reaches its configured path");
    let requests = server
        .received_requests()
        .await
        .expect("WireMock records requests");
    let expected_host = format!("localhost:{port}");
    for request in &requests {
        assert_eq!(
            request
                .headers
                .get("host")
                .and_then(|value| value.to_str().ok()),
            Some(expected_host.as_str())
        );
    }
    assert!(
        requests
            .iter()
            .any(|request| request.method.as_str() == "GET" && request.url.path() == "/health")
    );
}

#[tokio::test]
async fn streams_a_tool_call_roundtrip_with_a_correlated_result() {
    let server = MockServer::start().await;
    // The tool call arrives as deltas: id and name first, arguments after.
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse(&[
            chunk(
                json!({"role": "assistant", "tool_calls": [{
                    "index": 0, "id": "call-1", "type": "function",
                    "function": {"name": "system_status", "arguments": ""}
                }]}),
                None,
            ),
            chunk(
                json!({"tool_calls": [{"index": 0, "function": {"arguments": "{}"}}]}),
                None,
            ),
            chunk(json!({}), Some("tool_calls")),
            usage_chunk(),
        ]))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(text_stream("System status retrieved."))
        .mount(&server)
        .await;

    let (_local_llm, assistant) = local_assistant(&server.uri());

    let response = assistant
        .respond("Check the system status.", &[])
        .await
        .expect("system status roundtrip should succeed");

    assert_eq!(response.response.output, "System status retrieved.");
    assert_eq!(response.response.requests(), 2);
    assert!(response.report.observations_available);
    assert_eq!(response.report.model_stages.len(), 2);
    let expected_usage = rig_core::completion::Usage {
        input_tokens: 1,
        output_tokens: 1,
        total_tokens: 2,
        cached_input_tokens: 0,
        cache_creation_input_tokens: 0,
        tool_use_prompt_tokens: 0,
        reasoning_tokens: 0,
    };
    for stage in &response.report.model_stages {
        assert!(stage.completed);
        match &stage.usage {
            CallUsage::Normalized(usage) => assert_eq!(usage, &expected_usage),
            CallUsage::Unavailable => panic!("OpenAI usage should reach the run report"),
        }
    }

    let request_bodies = request_bodies(&server).await;
    assert_eq!(request_bodies.len(), 2);
    let first_request = &request_bodies[0];
    assert_eq!(first_request["tool_choice"], "auto");
    assert_eq!(first_request["max_tokens"], 1024);

    let first_tools = first_request["tools"]
        .as_array()
        .expect("first request should offer the system status tool");
    assert_eq!(first_tools.len(), 8);
    assert_eq!(
        first_tools[0],
        rig_core::serde_json::json!({
            "type": "function",
            "function": {
                "name": "system_status",
                "description": "Returns this Pi's current status: storage (disk space) used and total in GB, CPU load in percent, temperature in degrees C, memory used and total in GB, uptime, hostname and how many seconds you take to answer. Use it for any question about storage, disk space, CPU, temperature, memory, RAM, uptime, or how fast you are or how long you take to answer. A figure the Pi could not read is \"unavailable\"; say so and never guess it.",
                "parameters": {
                    "type": "object",
                    "properties": {},
                    "additionalProperties": false
                }
            }
        })
    );

    let second_request = &request_bodies[1];
    // On the wire the second request lists the same tools as the first, so the
    // server's cached prompt still matches; "none" is what forbids a call.
    assert_eq!(second_request["tools"], first_request["tools"]);
    assert_eq!(second_request["tool_choice"], "none");
    assert_eq!(second_request["max_tokens"], 1024);

    let second_messages = second_request["messages"]
        .as_array()
        .expect("second request should include conversation history");
    let assistant_messages = second_messages
        .iter()
        .filter(|message| message["role"] == "assistant" && message["tool_calls"].is_array())
        .collect::<Vec<_>>();
    assert_eq!(assistant_messages.len(), 1);
    let assistant_tool_calls = assistant_messages[0]["tool_calls"]
        .as_array()
        .expect("assistant message should contain tool calls");
    assert_eq!(assistant_tool_calls.len(), 1);
    let assistant_tool_call = &assistant_tool_calls[0];
    assert_eq!(assistant_tool_call["id"], "call-1");
    assert_eq!(assistant_tool_call["function"]["name"], "system_status");
    assert_eq!(
        rig_core::serde_json::from_str::<rig_core::serde_json::Value>(
            assistant_tool_call["function"]["arguments"]
                .as_str()
                .expect("tool call arguments should be JSON text")
        )
        .expect("tool call arguments should parse as JSON"),
        rig_core::serde_json::json!({})
    );

    let tool_results = second_messages
        .iter()
        .filter(|message| message["role"] == "tool")
        .collect::<Vec<_>>();
    assert_eq!(tool_results.len(), 1);
    let tool_result = tool_results[0];
    assert_eq!(tool_result["tool_call_id"], "call-1");

    let status_json: rig_core::serde_json::Value = rig_core::serde_json::from_str(
        tool_result["content"]
            .as_str()
            .expect("system status tool result should serialize as JSON text"),
    )
    .expect("system status tool result should contain structured JSON");
    assert!(status_json.get("hostname").is_some());
    assert!(status_json["hostname"].is_null() || status_json["hostname"].is_string());
    assert!(status_json["uptime"].is_string());
    // The real machine: a memory total is always readable, and used never exceeds it.
    let total_memory_gb = status_json["memory_total_gb"]
        .as_f64()
        .expect("memory_total_gb should be a number");
    let used_memory_gb = status_json["memory_used_gb"]
        .as_f64()
        .expect("memory_used_gb should be a number");
    assert!(total_memory_gb > 0.0);
    assert!(used_memory_gb <= total_memory_gb);

    let transcript_tool_result = response
        .response
        .messages
        .as_ref()
        .expect("assistant response should retain the run transcript")
        .iter()
        .find_map(|message| match message {
            Message::User { content } => content.iter().find_map(|content| match content {
                UserContent::ToolResult(result) if result.call.as_str() == "call-1" => Some(result),
                _ => None,
            }),
            _ => None,
        })
        .expect("transcript should retain the matching tool result");
    assert_eq!(transcript_tool_result.name, "system_status");
    let transcript_status = transcript_tool_result
        .content
        .iter()
        .find_map(|content| content.as_json())
        .expect("transcript should retain structured status JSON");
    assert_eq!(transcript_status, &status_json);
}

/// The bodies of both model requests of one run that calls `list_timers`.
async fn tool_run_bodies(with_calendar: bool) -> Vec<Value> {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse(&[
            chunk(
                json!({"role": "assistant", "tool_calls": [{
                    "index": 0, "id": "call-1", "type": "function",
                    "function": {"name": "list_timers", "arguments": "{}"}
                }]}),
                None,
            ),
            chunk(json!({}), Some("tool_calls")),
            usage_chunk(),
        ]))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(text_stream("No timers."))
        .mount(&server)
        .await;
    let (local_llm, assistant) = local_assistant(&server.uri());
    let assistant = if with_calendar {
        let builder = crate::tools::register(
            AgentBuilder::new(local_llm.model()),
            crate::features::panel::channel().0,
            crate::features::timers::channel().0,
            Default::default(),
        );
        let access = CalendarAccess::Unusable(CalendarFailure::SignIn);
        let builder = crate::tools::register_calendar(
            builder,
            access,
            crate::features::panel::channel().0,
            tokio::sync::watch::channel(None).1,
        );
        Assistant::new(builder.build()).with_calendar()
    } else {
        assistant
    };

    assistant
        .respond("Which timers are running?", &[])
        .await
        .expect("the tool runs and the answer follows");

    request_bodies(&server).await
}

/// Without a login file the request is what it was before there was a calendar,
/// and with one only the list of tools gains an entry, at its end.
#[tokio::test]
async fn the_calendar_tool_only_adds_one_tool_at_the_end_of_the_request() {
    let without = tool_run_bodies(false).await;
    let with = tool_run_bodies(true).await;

    assert_eq!((without.len(), with.len()), (2, 2));
    for (without, mut with) in without.into_iter().zip(with) {
        let added = with["tools"]
            .as_array_mut()
            .and_then(Vec::pop)
            .expect("a list of tools");
        assert_eq!(added["function"]["name"], "calendar");
        assert_eq!(with, without);
        assert_eq!(without["tools"].as_array().map(Vec::len), Some(8));
        assert!(!without.to_string().contains("calendar"));
    }
}
