use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, method, path, query_param},
};

use super::PromptStore;

#[tokio::test]
async fn a_slot_is_saved_and_loaded_by_name_at_the_root_of_the_server() {
    let server = MockServer::start().await;
    for (action, slot) in [("save", "/slots/1"), ("restore", "/slots/0")] {
        Mock::given(method("POST"))
            .and(path(slot))
            .and(query_param("action", action))
            .and(body_json(json!({"filename": "start.bin"})))
            .respond_with(ResponseTemplate::new(200))
            .expect(1)
            .mount(&server)
            .await;
    }
    let store = PromptStore::new(&format!("{}/v1", server.uri())).expect("a local URL");
    store.save(1, "start.bin").await.expect("saved");
    store.load(0, "start.bin").await.expect("loaded");
}

#[tokio::test]
async fn a_server_that_saves_nothing_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(501))
        .mount(&server)
        .await;
    let store = PromptStore::new(&server.uri()).expect("a local URL");
    assert!(store.save(1, "start.bin").await.is_err());
    assert!(store.load(1, "start.bin").await.is_err());
}

#[test]
fn only_a_local_server_is_allowed() {
    assert!(PromptStore::new("https://example.com/v1").is_err());
}
