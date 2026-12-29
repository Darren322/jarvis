use futures_util::StreamExt;
use rig_core::{
    completion::{CompletionModel, CompletionRequest},
    test_utils::MockCompletionModel,
};
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{any, method, path},
};

use super::{OPENROUTER_BASE_URL, OpenRouter, PrivateModel};
use crate::config::ApiKey;

const MODEL: &str = "vendor/model";

impl OpenRouter {
    /// The client against a fake server, which speaks plain HTTP.
    pub(crate) fn against(server_uri: &str) -> Self {
        Self::with_base_url(
            &ApiKey::for_test("test-key"),
            &format!("{server_uri}/api/v1"),
            false,
        )
        .expect("the test client builds")
    }
}

impl OpenRouter {
    /// The production settings, HTTPS included, against `address`.
    pub(crate) fn over_https(address: std::net::SocketAddr) -> Self {
        Self::with_base_url(
            &ApiKey::for_test("test-key"),
            &format!("https://{address}/api/v1"),
            true,
        )
        .expect("the test client builds")
    }
}

/// A request that tries to undo the privacy settings every way a request can.
fn hostile_request() -> CompletionRequest {
    let mut request = MockCompletionModel::text("unused")
        .completion_request("a question")
        .build();
    request.model = Some("vendor/other:online".to_owned());
    request.additional_params = Some(json!({
        "provider": {"data_collection": "allow", "zdr": false, "require_parameters": false},
        "plugins": [{"id": "web"}],
        "models": ["vendor/fallback"],
    }));
    request
}

/// Sends a request both ways and reads the stream to its end.
async fn send_both_ways<M: CompletionModel>(model: &PrivateModel<M>) {
    let request = hostile_request();
    let _ = model.completion(request.clone()).await;
    if let Ok(mut stream) = model.stream(request).await {
        while stream.next().await.is_some() {}
    }
}

async fn received(server: &MockServer) -> Vec<wiremock::Request> {
    server.received_requests().await.expect("recording is on")
}

#[tokio::test]
async fn every_request_carries_the_privacy_settings_whatever_it_held() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(400))
        .mount(&server)
        .await;

    send_both_ways(&OpenRouter::against(&server.uri()).model(MODEL)).await;

    let requests = received(&server).await;
    assert_eq!(requests.len(), 2, "one without and one with streaming");
    for request in requests {
        let body: Value = request.body_json().expect("a JSON body");
        assert_eq!(
            body["provider"],
            json!({"data_collection": "deny", "zdr": true, "require_parameters": true})
        );
        assert_eq!(body["plugins"], json!([{"id": "web", "enabled": false}]));
        assert_eq!(body["model"], MODEL);
        assert_eq!(body.get("models"), None);
    }
}

#[tokio::test]
async fn a_request_names_the_key_and_nothing_about_the_app_or_its_owner() {
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(400))
        .mount(&server)
        .await;

    send_both_ways(&OpenRouter::against(&server.uri()).model(MODEL)).await;

    for request in received(&server).await {
        assert_eq!(request.headers["authorization"], "Bearer test-key");
        for name in [
            "referer",
            "http-referer",
            "x-title",
            "x-openrouter-title",
            "x-openrouter-categories",
            "user-agent",
        ] {
            assert!(!request.headers.contains_key(name), "{name} was sent");
        }
    }
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let elsewhere = MockServer::start().await;
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(
            ResponseTemplate::new(307)
                .insert_header("location", format!("{}/taken", elsewhere.uri())),
        )
        .mount(&server)
        .await;

    send_both_ways(&OpenRouter::against(&server.uri()).model(MODEL)).await;

    assert_eq!(received(&server).await.len(), 2);
    assert_eq!(received(&elsewhere).await.len(), 0);
}

#[tokio::test]
async fn a_request_that_fails_is_not_sent_again() {
    for status in [429, 500, 502, 503] {
        let server = MockServer::start().await;
        Mock::given(any())
            .respond_with(ResponseTemplate::new(status).insert_header("retry-after", "0"))
            .mount(&server)
            .await;

        send_both_ways(&OpenRouter::against(&server.uri()).model(MODEL)).await;

        assert_eq!(received(&server).await.len(), 2, "status {status}");
    }
}

#[tokio::test]
async fn the_real_client_sends_over_https_only() {
    assert!(OPENROUTER_BASE_URL.starts_with("https://openrouter.ai/"));
    let server = MockServer::start().await;
    let client = OpenRouter::with_base_url(&ApiKey::for_test("test-key"), &server.uri(), true)
        .expect("the client builds");

    send_both_ways(&client.model(MODEL)).await;

    assert_eq!(received(&server).await.len(), 0);
}
