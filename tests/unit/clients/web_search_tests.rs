use std::{error::Error as _, time::Duration};

use rig_core::serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use super::*;

const SENTENCE: &str = "What can I do in Korea & Japan? #2 100%";

fn client(url: &str) -> Result<WebSearch, WebSearchError> {
    WebSearch::new(&SearchConfig {
        url: url.to_owned(),
    })
}

async fn server(reply: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/search"))
        .respond_with(reply)
        .mount(&server)
        .await;
    server
}

async fn search_against(reply: ResponseTemplate) -> Result<Vec<SearchResult>, WebSearchError> {
    let server = server(reply).await;
    client(&server.uri())
        .expect("a loopback address")
        .search(SENTENCE)
        .await
}

fn reply(body: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

/// (title, site, text)
fn fields(results: &[SearchResult]) -> Vec<(&str, &str, &str)> {
    results
        .iter()
        .map(|result| (&*result.title, &*result.site, &*result.text))
        .collect()
}

#[tokio::test]
async fn it_asks_for_the_sentence_as_json_and_nothing_else() {
    for base in ["", "/", "/searxng", "/searxng/"] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(reply(json!({"results": []})))
            .mount(&server)
            .await;

        client(&format!("{}{base}", server.uri()))
            .expect("a loopback address")
            .search(SENTENCE)
            .await
            .expect("an empty result list");

        let requests = server.received_requests().await.expect("recorded");
        let [request] = requests.as_slice() else {
            panic!("expected one request");
        };
        let expected = format!("{}/search", base.trim_end_matches('/'));
        assert_eq!(request.url.path(), expected, "base {base:?}");
        let query: Vec<(String, String)> = request.url.query_pairs().into_owned().collect();
        assert_eq!(
            query,
            [
                ("q".to_owned(), SENTENCE.to_owned()),
                ("format".to_owned(), "json".to_owned())
            ]
        );
        assert!(request.body.is_empty());
    }
}

#[tokio::test]
async fn it_reads_title_site_and_text_and_skips_a_result_without_a_title_or_a_web_address() {
    let results = search_against(reply(json!({
        "results": [
            {"title": "Seoul", "url": "https://www.visitkorea.or.kr/a?b=1", "content": "Palaces."},
            {"title": "No text", "url": "http://example.org/"},
            {"title": "Null text", "url": "https://example.net/", "content": null, "score": 3},
            {"url": "https://example.com/", "content": "no title"},
            {"title": null, "url": "https://example.com/"},
            {"title": "   ", "url": "https://example.com/"},
            {"title": "no address", "content": "x"},
            {"title": "null address", "url": null},
            {"title": "not an address", "url": "nonsense"},
            {"title": "not the web", "url": "ftp://example.com/file"},
            {"title": "script", "url": "javascript:alert(1)"},
        ],
        "answers": [],
        "unresponsive_engines": [["google", "timeout"]],
    })))
    .await
    .expect("results");

    assert_eq!(
        fields(&results),
        [
            ("Seoul", "visitkorea.or.kr", "Palaces."),
            ("No text", "example.org", ""),
            ("Null text", "example.net", ""),
        ]
    );
}

#[tokio::test]
async fn googles_picture_is_read_and_any_other_is_no_picture_and_no_error() {
    let google = "https://encrypted-tbn0.gstatic.com/images?q=tbn:a";
    let thumbnails = [
        json!(google),
        json!("https://example.com/a.jpg"),
        json!(""),
        json!(null),
        json!(7),
        json!({"src": google}),
    ];
    let results: Vec<Value> = thumbnails
        .iter()
        .map(|thumbnail| json!({"title": "a", "url": "https://a.example/", "thumbnail": thumbnail}))
        .collect();

    let results = search_against(reply(json!({"results": results})))
        .await
        .expect("results");

    let pictures: Vec<_> = results.into_iter().map(|result| result.picture).collect();
    let first = PictureAddress::parse(google);
    assert!(first.is_some());
    assert_eq!(pictures, [first, None, None, None, None, None]);
}

#[tokio::test]
async fn no_result_is_an_empty_list_unless_an_engine_did_not_answer() {
    for body in [
        json!({}),
        json!({"results": null, "unresponsive_engines": null}),
        json!({"results": [], "unresponsive_engines": []}),
    ] {
        let results = search_against(reply(body.clone()))
            .await
            .expect("an empty list");

        assert!(results.is_empty(), "{body}");
    }
    let error = search_against(reply(json!({
        "results": [],
        "unresponsive_engines": [["google", "timeout"]],
    })))
    .await
    .expect_err("the search did not happen");

    assert!(matches!(error, WebSearchError::NoEngineAnswered));
}

#[tokio::test]
async fn each_bad_reply_has_its_own_error() {
    let forbidden = search_against(ResponseTemplate::new(403)).await.err();
    assert!(matches!(forbidden, Some(WebSearchError::JsonDisabled)));

    let failed = search_against(ResponseTemplate::new(500)).await.err();
    assert!(matches!(
        failed,
        Some(WebSearchError::Status(status)) if status.as_u16() == 500
    ));

    let page = ResponseTemplate::new(200).set_body_string("<html>a private reply</html>");
    let malformed = search_against(page).await.expect_err("not JSON");
    assert!(matches!(malformed, WebSearchError::MalformedReply { .. }));
    assert!(!format!("{malformed} {malformed:?}").contains("private"));
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let elsewhere = server(reply(json!({"results": []}))).await;
    let target = format!("{}/search", elsewhere.uri());
    let redirect = ResponseTemplate::new(302).insert_header("location", target.as_str());

    let error = search_against(redirect).await.err();

    assert!(matches!(
        error,
        Some(WebSearchError::Status(status)) if status.as_u16() == 302
    ));
    assert!(
        elsewhere
            .received_requests()
            .await
            .expect("recorded")
            .is_empty()
    );
}

#[tokio::test]
async fn a_reply_at_the_size_limit_is_read_and_one_byte_more_is_refused() {
    let frame = r#"{"results":[],"padding":""}"#.len();
    for (size, fits) in [(MAX_RESPONSE_BYTES, true), (MAX_RESPONSE_BYTES + 1, false)] {
        let body = format!(
            r#"{{"results":[],"padding":"{}"}}"#,
            "x".repeat(size - frame)
        );
        assert_eq!(body.len(), size);

        let result = search_against(ResponseTemplate::new(200).set_body_string(body)).await;

        match result {
            Ok(_) => assert!(fits, "{size} bytes"),
            Err(WebSearchError::TooLarge) => assert!(!fits, "{size} bytes"),
            Err(error) => panic!("{size} bytes: {error}"),
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_server_that_does_not_answer_is_given_up_on_and_the_error_holds_no_sentence() {
    let slow = reply(json!({"results": []})).set_delay(Duration::from_secs(3600));
    let server = server(slow).await;
    let search = client(&server.uri()).expect("a loopback address");
    let started = tokio::time::Instant::now();

    let error = search.search("my secret").await.expect_err("no answer");

    assert!(matches!(error, WebSearchError::Http(_)), "{error:?}");
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_secs(6) && waited < Duration::from_secs(7),
        "{waited:?}"
    );
    let mut said = format!("{error:?} {error}");
    let mut cause = error.source();
    while let Some(source) = cause {
        said.push_str(&format!(" {source} {source:?}"));
        cause = source.source();
    }
    assert!(!said.contains("secret"), "{said}");
}

#[test]
fn only_an_address_on_this_network_is_searched() {
    for url in [
        "http://127.0.0.1:8888",
        "http://searx.local",
        "http://192.168.1.9/x",
    ] {
        assert!(client(url).is_ok(), "{url}");
    }
    for url in [
        "https://searx.example.com",
        "http://8.8.8.8",
        "http://user:pass@127.0.0.1",
        "ftp://127.0.0.1",
        "nonsense",
    ] {
        assert!(
            matches!(client(url), Err(WebSearchError::Endpoint(_))),
            "{url}"
        );
    }
}

#[test]
fn a_result_is_not_printed() {
    let result = SearchResult {
        title: "private title".to_owned(),
        site: "private.example".to_owned(),
        text: "private text".to_owned(),
        picture: PictureAddress::parse("https://encrypted-tbn0.gstatic.com/private"),
    };

    assert!(!format!("{result:?}").contains("private"));
}
