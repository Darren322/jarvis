use std::{error::Error as _, fs, os::unix::fs::PermissionsExt, path::PathBuf};

use serde_json::{Value, json};
use tempfile::TempDir;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{header, method, path},
};

use super::*;

const CLIENT_ID: &str = "test-client.apps.googleusercontent.com";
const CLIENT_SECRET: &str = "canary-client-secret";
const REFRESH_TOKEN: &str = "canary-refresh-token";
const FIRST_TOKEN: &str = "canary-access-one";
const SECOND_TOKEN: &str = "canary-access-two";
const TITLE: &str = "canary-event-title";
const EVENTS_PATH: &str = "/calendar/v3/calendars/primary/events";

fn login_json() -> String {
    json!({
        "client_id": CLIENT_ID,
        "client_secret": CLIENT_SECRET,
        "refresh_token": REFRESH_TOKEN,
    })
    .to_string()
}

/// A login file with exactly `mode`, in a directory removed with the guard.
fn login_file(contents: &str, mode: u32) -> (TempDir, CalendarConfig) {
    let dir = tempfile::tempdir().expect("a temporary directory");
    let token_file = dir.path().join("google-calendar.json");
    fs::write(&token_file, contents).expect("the login file is written");
    fs::set_permissions(&token_file, fs::Permissions::from_mode(mode)).expect("the mode is set");
    (dir, CalendarConfig { token_file })
}

fn url(server: &MockServer, path: &str) -> Url {
    Url::parse(&format!("{}{path}", server.uri())).expect("a Wiremock URL")
}

/// A client with a good login that talks to `server` over plain HTTP.
fn calendar(server: &MockServer) -> GoogleCalendar {
    let (_dir, config) = login_file(&login_json(), 0o600);
    GoogleCalendar::with_endpoints(
        &config,
        url(server, "/token"),
        url(server, EVENTS_PATH),
        false,
    )
    .expect("a good login file")
}

fn time(text: &str) -> Timestamp {
    text.parse().expect("an RFC 3339 time")
}

fn date(text: &str) -> Date {
    text.parse().expect("a date")
}

impl GoogleCalendar {
    /// The production client against a fake server, for the tool's tests.
    pub(crate) fn against(server: &MockServer) -> Self {
        calendar(server)
    }
}

async fn read(calendar: &GoogleCalendar) -> Result<CalendarEvents, CalendarError> {
    calendar
        .events(time("2026-12-29T00:00:00Z"), time("2026-12-30T00:00:00Z"))
        .await
}

fn token_reply(token: &str, expires_in: u64) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({
        "access_token": token,
        "expires_in": expires_in,
        "token_type": "Bearer",
    }))
}

fn events_reply(items: &[Value]) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({ "items": items }))
}

fn timed(title: &str) -> Value {
    json!({
        "summary": title,
        "start": {"dateTime": "2026-12-29T10:00:00+08:00"},
        "end": {"dateTime": "2026-12-29T11:00:00+08:00"},
    })
}

async fn mount_token(server: &MockServer, reply: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(reply)
        .mount(server)
        .await;
}

async fn mount_events(server: &MockServer, reply: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(EVENTS_PATH))
        .respond_with(reply)
        .mount(server)
        .await;
}

async fn server_answering(token: ResponseTemplate, events: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    mount_token(&server, token).await;
    mount_events(&server, events).await;
    server
}

async fn server_listing(items: &[Value]) -> MockServer {
    server_answering(token_reply(FIRST_TOKEN, 3600), events_reply(items)).await
}

/// (token requests, event reads)
async fn request_counts(server: &MockServer) -> (usize, usize) {
    let requests = server.received_requests().await.expect("recording is on");
    let tokens = requests
        .iter()
        .filter(|request| request.url.path() == "/token")
        .count();
    (tokens, requests.len() - tokens)
}

/// The error and every cause, as `Display` and `Debug` print them.
fn everything_printed(error: &CalendarError) -> String {
    let mut printed = format!("{error} {error:?}");
    let mut source = error.source();
    while let Some(cause) = source {
        printed.push_str(&format!(" {cause} {cause:?}"));
        source = cause.source();
    }
    printed
}

#[tokio::test]
async fn a_refresh_token_is_exchanged_then_one_read_sends_only_the_times_order_limit_and_fields() {
    let server = server_listing(&[]).await;

    calendar(&server)
        .events(
            time("2026-12-29T00:00:00.987654321+08:00"),
            time("2026-12-30T12:30:00+08:00"),
        )
        .await
        .expect("the read succeeds");

    let requests = server.received_requests().await.expect("recording is on");
    let [token, events] = requests.as_slice() else {
        panic!("expected two requests, got {}", requests.len());
    };
    let header_names = |request: &wiremock::Request| {
        let mut names: Vec<_> = request
            .headers
            .keys()
            .map(|name| name.as_str().to_owned())
            .collect();
        names.sort();
        names
    };
    let pairs = |url: Url| -> Vec<(String, String)> { url.query_pairs().into_owned().collect() };
    let owned = |expected: &[(&str, &str)]| -> Vec<(String, String)> {
        expected
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    };

    assert_eq!(token.method.as_str(), "POST");
    assert_eq!(token.url.path(), "/token");
    assert_eq!(token.url.query(), None);
    assert_eq!(
        header_names(token),
        ["accept", "content-length", "content-type", "host"]
    );
    assert_eq!(
        token.headers["content-type"],
        "application/x-www-form-urlencoded"
    );
    let form = Url::parse(&format!(
        "http://form.invalid/?{}",
        String::from_utf8_lossy(&token.body)
    ))
    .expect("a form body");
    assert_eq!(
        pairs(form),
        owned(&[
            ("client_id", CLIENT_ID),
            ("client_secret", CLIENT_SECRET),
            ("refresh_token", REFRESH_TOKEN),
            ("grant_type", "refresh_token"),
        ])
    );

    assert_eq!(events.method.as_str(), "GET");
    assert_eq!(events.url.path(), EVENTS_PATH);
    assert_eq!(header_names(events), ["accept", "authorization", "host"]);
    assert_eq!(
        events.headers["authorization"],
        format!("Bearer {FIRST_TOKEN}").as_str()
    );
    assert!(events.body.is_empty());
    assert_eq!(
        pairs(events.url.clone()),
        owned(&[
            ("timeMin", "2026-12-28T16:00:00Z"),
            ("timeMax", "2026-12-30T04:30:00Z"),
            ("singleEvents", "true"),
            ("orderBy", "startTime"),
            ("maxResults", "9"),
            ("maxAttendees", "1"),
            (
                "fields",
                "items(summary,location,start,end,attendees(self,responseStatus)),nextPageToken",
            ),
        ])
    );
}

#[tokio::test]
async fn timed_whole_day_and_untitled_events_are_read_in_the_order_google_sends() {
    let server = server_listing(&[
        json!({
            "start": {"date": "2026-12-29"},
            "end": {"date": "2026-12-30"},
        }),
        json!({
            "summary": "Trip",
            "location": "Penang",
            "start": {"date": "2026-12-29"},
            "end": {"date": "2027-01-02"},
        }),
        json!({
            "summary": "  ",
            "location": "",
            "start": {"date": "2026-12-29"},
            "end": {"date": "2026-12-29"},
        }),
        json!({
            "summary": " Dentist ",
            "location": "2 High Street",
            "start": {"dateTime": "2026-12-29T10:00:00+08:00", "timeZone": "Asia/Singapore"},
            "end": {"dateTime": "2026-12-29T03:00:00Z"},
        }),
    ])
    .await;

    let listed = read(&calendar(&server)).await.expect("the read succeeds");

    let found: Vec<_> = listed
        .events
        .iter()
        .map(|event| (event.title.as_deref(), event.place.as_deref(), event.when))
        .collect();
    let days = |first, last| EventTime::WholeDays {
        first: date(first),
        last: date(last),
    };
    assert_eq!(
        found,
        [
            (None, None, days("2026-12-29", "2026-12-29")),
            (
                Some("Trip"),
                Some("Penang"),
                days("2026-12-29", "2027-01-01")
            ),
            (None, None, days("2026-12-29", "2026-12-29")),
            (
                Some("Dentist"),
                Some("2 High Street"),
                EventTime::Timed {
                    start: time("2026-12-29T02:00:00Z"),
                    end: time("2026-12-29T03:00:00Z"),
                }
            ),
        ]
    );
    assert!(!listed.has_more);
}

/// (events in the reply, page token, events returned, more reported)
#[tokio::test]
async fn at_most_8_events_are_returned_and_an_incomplete_list_is_reported() {
    let cases: [(usize, Option<&str>, usize, bool); 6] = [
        (0, None, 0, false),
        (8, None, 8, false),
        (9, None, 8, true),
        (9, Some("next"), 8, true),
        (3, Some("next"), 3, true),
        (0, Some("next"), 0, true),
    ];

    for (sent, page_token, returned, has_more) in cases {
        let items: Vec<_> = (0..sent).map(|index| timed(&index.to_string())).collect();
        let mut body = json!({ "items": items });
        if let Some(page_token) = page_token {
            body["nextPageToken"] = json!(page_token);
        }
        let server = server_answering(
            token_reply(FIRST_TOKEN, 3600),
            ResponseTemplate::new(200).set_body_json(body),
        )
        .await;

        let listed = read(&calendar(&server)).await.expect("the read succeeds");

        let case = format!("{sent} events, page token {page_token:?}");
        let titles: Vec<_> = listed
            .events
            .iter()
            .filter_map(|event| event.title.clone())
            .collect();
        let expected: Vec<_> = (0..returned).map(|index| index.to_string()).collect();
        assert_eq!(titles, expected, "{case}");
        assert_eq!(listed.has_more, has_more, "{case}");
    }
}

/// Only Darren's own No hides an event, also from the count.
#[tokio::test]
async fn an_event_that_was_declined_is_not_listed() {
    let answered = |title: &str, attendees: Value| {
        let mut event = timed(title);
        event["attendees"] = attendees;
        event
    };
    let server = server_listing(&[
        answered(
            "declined",
            json!([{"self": true, "responseStatus": "declined"}]),
        ),
        answered(
            "accepted",
            json!([{"self": true, "responseStatus": "accepted"}]),
        ),
        answered(
            "maybe",
            json!([{"self": true, "responseStatus": "tentative"}]),
        ),
        answered(
            "not answered",
            json!([{"self": true, "responseStatus": "needsAction"}]),
        ),
        answered("a guest declined", json!([{"responseStatus": "declined"}])),
        answered("no status", json!([{"self": true}])),
        timed("no invitation"),
        timed("eighth"),
        timed("ninth"),
    ])
    .await;

    let listed = read(&calendar(&server)).await.expect("the read succeeds");

    let titles: Vec<_> = listed
        .events
        .iter()
        .filter_map(|event| event.title.as_deref())
        .collect();
    assert_eq!(
        titles,
        [
            "accepted",
            "maybe",
            "not answered",
            "a guest declined",
            "no status",
            "no invitation",
            "eighth",
            "ninth",
        ]
    );
    assert!(!listed.has_more, "the declined one is not counted");
}

#[tokio::test]
async fn a_reply_without_an_item_list_is_no_events() {
    let server = server_answering(
        token_reply(FIRST_TOKEN, 3600),
        ResponseTemplate::new(200).set_body_json(json!({})),
    )
    .await;

    let listed = read(&calendar(&server)).await.expect("the read succeeds");

    assert!(listed.events.is_empty());
    assert!(!listed.has_more);
}

#[test]
fn a_title_or_place_is_cut_at_200_bytes_on_a_character_boundary() {
    let ascii = |bytes| "a".repeat(bytes);
    let cases = [
        ("199 bytes", ascii(199), ascii(199)),
        ("200 bytes", ascii(200), ascii(200)),
        ("201 bytes", ascii(201), ascii(200)),
        // The two-byte letter would end at byte 201.
        ("straddling", ascii(199) + "é", ascii(199)),
        ("fitting", ascii(198) + "é", ascii(198) + "é"),
    ];

    for (label, text, expected) in cases {
        assert_eq!(shortened(Some(text)), Some(expected), "{label}");
    }
}

#[tokio::test]
async fn both_the_title_and_the_place_of_an_event_are_cut() {
    let long = "a".repeat(MAX_TEXT_BYTES + 1);
    let mut event = timed(&long);
    event["location"] = json!(long);
    let server = server_listing(&[event]).await;

    let listed = read(&calendar(&server)).await.expect("the read succeeds");

    let lengths: Vec<_> = listed
        .events
        .iter()
        .map(|event| {
            (
                event.title.as_ref().map(String::len),
                event.place.as_ref().map(String::len),
            )
        })
        .collect();
    assert_eq!(lengths, [(Some(200), Some(200))]);
}

#[tokio::test]
async fn an_event_without_a_usable_start_and_end_fails_the_whole_reply() {
    let day = json!({"date": "2026-12-29"});
    let moment = json!({"dateTime": "2026-12-29T10:00:00Z"});
    let cases = [
        ("no start", json!({"end": day})),
        ("no end", json!({"start": moment})),
        ("empty times", json!({"start": {}, "end": {}})),
        ("a day and a time", json!({"start": day, "end": moment})),
        (
            "not a time",
            json!({"start": {"dateTime": TITLE}, "end": moment}),
        ),
        (
            "no offset",
            json!({"start": {"dateTime": "2026-12-29T10:00:00"}, "end": moment}),
        ),
        ("not a date", json!({"start": {"date": TITLE}, "end": day})),
    ];

    for (label, event) in cases {
        let server = server_listing(&[timed("fine"), event]).await;

        let error = read(&calendar(&server))
            .await
            .expect_err("the event is unusable");

        assert!(
            matches!(error, CalendarError::UnusableEvent),
            "{label}: {error:?}"
        );
        assert!(!everything_printed(&error).contains(TITLE), "{label}");
        assert!(!error.needs_sign_in(), "{label}");
    }
}

#[test]
fn a_token_is_usable_until_its_lifetime_has_passed() {
    let requested_at = Instant::now();
    let token = AccessToken {
        value: Secret(FIRST_TOKEN.to_owned()),
        requested_at,
        usable_for: Duration::from_secs(10),
    };

    assert!(token.is_usable_at(requested_at + Duration::from_millis(9_999)));
    assert!(!token.is_usable_at(requested_at + Duration::from_secs(10)));
}

#[tokio::test]
async fn an_access_token_is_kept_until_a_minute_before_it_ends() {
    let server = server_listing(&[]).await;
    let calendar = calendar(&server);
    read(&calendar).await.expect("first read");

    let mut counts = Vec::new();
    // 3,539 s after the first request, then 3,541 s after it.
    for wait in [Duration::from_secs(3_539), Duration::from_secs(2)] {
        tokio::time::pause();
        tokio::time::advance(wait).await;
        tokio::time::resume();
        read(&calendar).await.expect("a later read");
        counts.push(request_counts(&server).await);
    }

    assert_eq!(counts, [(1, 2), (2, 3)]);
}

/// (lifetime Google states, token requests for two reads). A lifetime too large
/// to add to a clock must not panic.
#[tokio::test]
async fn a_token_that_ends_within_the_margin_is_used_once() {
    for (expires_in, expected) in [(0, 2), (60, 2), (120, 1), (u64::MAX, 1)] {
        let server =
            server_answering(token_reply(FIRST_TOKEN, expires_in), events_reply(&[])).await;
        let calendar = calendar(&server);

        read(&calendar).await.expect("first read");
        read(&calendar).await.expect("second read");

        assert_eq!(
            request_counts(&server).await,
            (expected, 2),
            "expires_in {expires_in}"
        );
    }
}

/// Answers the token endpoint with `FIRST_TOKEN` once and `SECOND_TOKEN` after,
/// and refuses reads that carry a token in `refused`.
async fn server_refusing(refused: &[&str]) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(token_reply(FIRST_TOKEN, 3600))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    mount_token(&server, token_reply(SECOND_TOKEN, 3600)).await;
    for token in [FIRST_TOKEN, SECOND_TOKEN] {
        let reply = if refused.contains(&token) {
            ResponseTemplate::new(401)
        } else {
            events_reply(&[timed("Dentist")])
        };
        Mock::given(method("GET"))
            .and(path(EVENTS_PATH))
            .and(header("authorization", format!("Bearer {token}").as_str()))
            .respond_with(reply)
            .mount(&server)
            .await;
    }
    server
}

#[tokio::test]
async fn one_401_gets_a_new_token_and_one_more_read() {
    let server = server_refusing(&[FIRST_TOKEN]).await;
    let calendar = calendar(&server);

    let listed = read(&calendar).await.expect("the second read succeeds");
    assert_eq!(listed.events.len(), 1);
    assert_eq!(request_counts(&server).await, (2, 2));

    read(&calendar).await.expect("the new token is kept");
    assert_eq!(request_counts(&server).await, (2, 3));
}

#[tokio::test]
async fn a_second_401_means_signing_in_again() {
    let server = server_refusing(&[FIRST_TOKEN, SECOND_TOKEN]).await;

    let error = read(&calendar(&server))
        .await
        .expect_err("both tokens are refused");

    assert!(matches!(error, CalendarError::Unauthorized), "{error:?}");
    assert!(error.needs_sign_in());
    assert_eq!(request_counts(&server).await, (2, 2));
}

/// (status, body, signing in again is needed)
#[tokio::test]
async fn only_an_ended_login_or_app_means_signing_in_again() {
    let cases = [
        (400, r#"{"error": "invalid_grant"}"#, true),
        (400, r#"{"error": "invalid_request"}"#, false),
        (401, r#"{"error": "invalid_client"}"#, true),
        (401, r#"{"error": "deleted_client"}"#, true),
        (500, "<html>invalid_grant</html>", false),
        (503, "", false),
    ];

    for (status, body, sign_in) in cases {
        let server = server_answering(
            ResponseTemplate::new(status).set_body_string(body),
            events_reply(&[]),
        )
        .await;

        let error = read(&calendar(&server)).await.expect_err("no token");

        assert_eq!(error.needs_sign_in(), sign_in, "{status} {body}: {error:?}");
        match (sign_in, &error) {
            (true, CalendarError::LoginExpired) => {}
            (false, CalendarError::Status(found)) => assert_eq!(found.as_u16(), status),
            _ => panic!("{status} {body} gave {error:?}"),
        }
        assert_eq!(request_counts(&server).await, (1, 0), "{status} {body}");
    }
}

#[tokio::test]
async fn a_refused_read_is_not_retried_and_is_not_a_sign_in() {
    for status in [403, 404, 429, 500] {
        let server = server_answering(
            token_reply(FIRST_TOKEN, 3600),
            ResponseTemplate::new(status),
        )
        .await;

        let error = read(&calendar(&server)).await.expect_err("refused");

        assert!(
            matches!(&error, CalendarError::Status(found) if found.as_u16() == status),
            "{status}: {error:?}"
        );
        assert!(!error.needs_sign_in(), "{status}");
        assert_eq!(request_counts(&server).await, (1, 1), "{status}");
    }
}

#[tokio::test]
async fn a_redirect_is_not_followed() {
    let elsewhere = MockServer::start().await;
    let redirect = |status| {
        ResponseTemplate::new(status).insert_header(
            "location",
            format!("{}/elsewhere", elsewhere.uri()).as_str(),
        )
    };
    let cases = [
        (
            "token",
            307,
            server_answering(redirect(307), events_reply(&[])).await,
        ),
        (
            "events",
            302,
            server_answering(token_reply(FIRST_TOKEN, 3600), redirect(302)).await,
        ),
    ];

    for (label, status, server) in cases {
        let error = read(&calendar(&server)).await.expect_err("a redirect");

        assert!(
            matches!(&error, CalendarError::Status(found) if found.as_u16() == status),
            "{label}: {error:?}"
        );
    }
    let followed = elsewhere
        .received_requests()
        .await
        .expect("recording is on");
    assert!(followed.is_empty(), "{followed:?}");
}

/// Valid JSON padded with spaces to exactly `bytes`.
fn padded(body: &Value, bytes: usize) -> ResponseTemplate {
    let mut text = body.to_string();
    text.push_str(&" ".repeat(bytes - text.len()));
    ResponseTemplate::new(200).set_body_string(text)
}

#[tokio::test]
async fn a_reply_may_be_at_most_65536_bytes() {
    let token = json!({"access_token": FIRST_TOKEN, "expires_in": 3600});
    let events = json!({"items": []});

    for (bytes, accepted) in [(65_536, true), (65_537, false)] {
        let cases = [
            (
                "token",
                server_answering(padded(&token, bytes), events_reply(&[])).await,
            ),
            (
                "events",
                server_answering(token_reply(FIRST_TOKEN, 3600), padded(&events, bytes)).await,
            ),
        ];

        for (label, server) in cases {
            match (accepted, read(&calendar(&server)).await) {
                (true, Ok(_)) | (false, Err(CalendarError::TooLarge)) => {}
                (_, other) => panic!("{label}, {bytes} bytes gave {other:?}"),
            }
        }
    }
}

#[tokio::test]
async fn a_reply_that_is_not_the_expected_json_is_refused_without_quoting_it() {
    let quoted = json!(TITLE).to_string();
    let wrong_type = json!({ "items": TITLE }).to_string();
    let cases = [
        ("token", quoted.as_str()),
        ("token", "not json"),
        ("events", quoted.as_str()),
        ("events", wrong_type.as_str()),
    ];

    for (endpoint, body) in cases {
        let reply = ResponseTemplate::new(200).set_body_string(body);
        let server = if endpoint == "token" {
            server_answering(reply, events_reply(&[])).await
        } else {
            server_answering(token_reply(FIRST_TOKEN, 3600), reply).await
        };

        let error = read(&calendar(&server)).await.expect_err("unusable body");

        assert!(
            matches!(error, CalendarError::MalformedReply { .. }),
            "{endpoint} {body}: {error:?}"
        );
        assert!(!everything_printed(&error).contains(TITLE), "{error:?}");
        assert!(!error.needs_sign_in());
    }
}

#[tokio::test]
async fn a_search_asks_for_100_events_and_sends_nothing_else_new() {
    let server = server_listing(&[]).await;
    let calendar = calendar(&server);

    read(&calendar).await.expect("a listing");
    calendar
        .events_to_search(time("2026-12-29T00:00:00Z"), time("2026-12-30T00:00:00Z"))
        .await
        .expect("a search");

    let requests = server.received_requests().await.expect("recording is on");
    let queries: Vec<String> = requests
        .iter()
        .filter(|request| request.url.path() == EVENTS_PATH)
        .map(|request| request.url.query().expect("a query").to_owned())
        .collect();
    let [listing, search] = queries.as_slice() else {
        panic!("expected two reads, got {queries:?}");
    };
    assert!(listing.contains("maxResults=9&"), "{listing}");
    assert_eq!(*search, listing.replace("maxResults=9&", "maxResults=100&"));
}

#[tokio::test]
async fn a_search_returns_at_most_100_events_and_an_incomplete_list_is_reported() {
    let events: Vec<Value> = (0..101).map(|n| timed(&format!("event {n}"))).collect();
    for (count, page_token, returned, has_more) in [
        (100, false, 100, false),
        (101, false, 100, true),
        (3, true, 3, true),
    ] {
        let mut body = json!({ "items": events[..count] });
        if page_token {
            body["nextPageToken"] = json!("next");
        }
        let server = server_answering(
            token_reply(FIRST_TOKEN, 3600),
            ResponseTemplate::new(200).set_body_json(body),
        )
        .await;

        let read = calendar(&server)
            .events_to_search(time("2026-12-29T00:00:00Z"), time("2026-12-30T00:00:00Z"))
            .await
            .expect("events");

        assert_eq!(
            (read.events.len(), read.has_more),
            (returned, has_more),
            "{count} events"
        );
    }
}

#[tokio::test]
async fn a_search_reply_may_be_at_most_524288_bytes() {
    let events = json!({"items": []});

    for (bytes, accepted) in [(524_288, true), (524_289, false)] {
        let server = server_answering(token_reply(FIRST_TOKEN, 3600), padded(&events, bytes)).await;

        let read = calendar(&server)
            .events_to_search(time("2026-12-29T00:00:00Z"), time("2026-12-30T00:00:00Z"))
            .await;

        match (accepted, read) {
            (true, Ok(_)) | (false, Err(CalendarError::TooLarge)) => {}
            (_, other) => panic!("{bytes} bytes gave {other:?}"),
        }
    }
}

fn assert_timed_out(result: Result<CalendarEvents, CalendarError>) {
    match result {
        Err(error @ CalendarError::Http(_)) => {
            assert!(!error.needs_sign_in());
            let timed_out = matches!(&error, CalendarError::Http(source) if source.is_timeout());
            assert!(timed_out, "{error:?}");
        }
        other => panic!("expected a timeout, got {other:?}"),
    }
}

// The late replies below use paused time, which drives reqwest's timers, so
// neither test waits.
#[test]
fn each_wait_has_its_limit() {
    assert_eq!(CONNECT_TIMEOUT, Duration::from_secs(5));
    assert_eq!(REQUEST_TIMEOUT, Duration::from_secs(10));
}

/// The first read opens the connection, so the connect limit cannot be what
/// ends the second one.
#[tokio::test]
async fn a_late_token_reply_is_a_timeout() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .respond_with(token_reply(FIRST_TOKEN, 0))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    mount_token(
        &server,
        token_reply(SECOND_TOKEN, 3600).set_delay(REQUEST_TIMEOUT * 2),
    )
    .await;
    mount_events(&server, events_reply(&[])).await;
    let calendar = calendar(&server);
    read(&calendar).await.expect("the first read succeeds");
    tokio::time::pause();

    assert_timed_out(read(&calendar).await);
}

#[tokio::test]
async fn a_late_events_reply_is_a_timeout() {
    let server = MockServer::start().await;
    mount_token(&server, token_reply(FIRST_TOKEN, 3600)).await;
    Mock::given(method("GET"))
        .and(path(EVENTS_PATH))
        .respond_with(events_reply(&[]))
        .up_to_n_times(1)
        .with_priority(1)
        .mount(&server)
        .await;
    mount_events(&server, events_reply(&[]).set_delay(REQUEST_TIMEOUT * 2)).await;
    let calendar = calendar(&server);
    read(&calendar).await.expect("the token is now cached");
    tokio::time::pause();

    assert_timed_out(read(&calendar).await);
}

#[tokio::test]
async fn an_unreachable_server_is_not_a_sign_in_and_the_error_names_no_url() {
    // Bind to get a free port, then close it. Wiremock pools its servers, so
    // dropping one does not guarantee the port is closed.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    let address = listener.local_addr().expect("bound address");
    drop(listener);
    let (_dir, config) = login_file(&login_json(), 0o600);
    let nowhere = Url::parse(&format!("http://{address}/canary-path")).expect("a URL");
    let calendar = GoogleCalendar::with_endpoints(&config, nowhere.clone(), nowhere, false)
        .expect("a good login file");

    let error = read(&calendar).await.expect_err("nothing is listening");

    assert!(matches!(error, CalendarError::Http(_)), "{error:?}");
    assert!(!error.needs_sign_in());
    assert!(
        !everything_printed(&error).contains("canary-path"),
        "{error:?}"
    );
}

#[test]
fn the_real_client_uses_googles_two_addresses() {
    let (_dir, config) = login_file(&login_json(), 0o600);

    let calendar = GoogleCalendar::new(&config).expect("a good login file");

    assert_eq!(
        calendar.token_url.as_str(),
        "https://oauth2.googleapis.com/token"
    );
    assert_eq!(
        calendar.events_url.as_str(),
        "https://www.googleapis.com/calendar/v3/calendars/primary/events"
    );
}

#[tokio::test]
async fn the_real_client_refuses_plain_http() {
    let server = server_listing(&[]).await;
    let (_dir, config) = login_file(&login_json(), 0o600);
    let mut calendar = GoogleCalendar::new(&config).expect("a good login file");
    calendar.token_url = url(&server, "/token");
    calendar.events_url = url(&server, EVENTS_PATH);

    let error = read(&calendar).await.expect_err("HTTP is not allowed");

    assert!(matches!(error, CalendarError::Http(_)), "{error:?}");
    assert_eq!(request_counts(&server).await, (0, 0));
}

#[test]
fn the_login_file_must_be_closed_to_everyone_but_its_owner() {
    let cases = [
        (0o600, true),
        (0o400, true),
        (0o640, false),
        (0o620, false),
        (0o610, false),
        (0o604, false),
        (0o602, false),
        (0o601, false),
        (0o644, false),
    ];

    for (mode, accepted) in cases {
        let (_dir, config) = login_file(&login_json(), mode);

        match (accepted, GoogleCalendar::new(&config)) {
            (true, Ok(_)) => {}
            (false, Err(error @ CalendarError::LoginExposed)) => assert!(error.needs_sign_in()),
            (_, Ok(_)) => panic!("mode {mode:o} was accepted"),
            (_, Err(error)) => panic!("mode {mode:o} gave {error:?}"),
        }
    }
}

fn login_error(config: &CalendarConfig) -> CalendarError {
    match GoogleCalendar::new(config) {
        Ok(_) => panic!("{} was accepted", config.token_file.display()),
        Err(error) => error,
    }
}

#[test]
fn an_unusable_login_file_means_signing_in_again_and_is_not_quoted() {
    let without_refresh_token =
        json!({"client_id": CLIENT_ID, "client_secret": CLIENT_SECRET}).to_string();
    let empty_secret =
        json!({"client_id": CLIENT_ID, "client_secret": "", "refresh_token": REFRESH_TOKEN})
            .to_string();
    let bare_secret = json!(CLIENT_SECRET).to_string();
    let wrong_type =
        json!({"client_id": CLIENT_ID, "client_secret": [CLIENT_SECRET], "refresh_token": 1})
            .to_string();
    let cases = [
        ("not JSON", CLIENT_SECRET),
        ("empty file", ""),
        ("a bare string", &bare_secret),
        ("a wrong type", &wrong_type),
        ("no refresh token", &without_refresh_token),
        ("an empty secret", &empty_secret),
    ];

    for (label, contents) in cases {
        let (_dir, config) = login_file(contents, 0o600);

        let error = login_error(&config);

        assert!(error.needs_sign_in(), "{label}: {error:?}");
        let printed = everything_printed(&error);
        assert!(!printed.contains("canary"), "{label}: {printed}");
    }

    let (dir, _) = login_file("", 0o600);
    for token_file in [dir.path().join("absent.json"), PathBuf::from(dir.path())] {
        let error = login_error(&CalendarConfig { token_file });

        assert!(error.needs_sign_in(), "{error:?}");
    }
}

#[test]
fn a_login_file_may_be_at_most_4096_bytes() {
    for (bytes, accepted) in [(4_096, true), (4_097, false)] {
        let mut contents = login_json();
        contents.push_str(&" ".repeat(bytes - contents.len()));
        let (_dir, config) = login_file(&contents, 0o600);

        match (accepted, GoogleCalendar::new(&config)) {
            (true, Ok(_)) | (false, Err(CalendarError::LoginTooLarge)) => {}
            (_, Ok(_)) => panic!("{bytes} bytes were accepted"),
            (_, Err(error)) => panic!("{bytes} bytes gave {error:?}"),
        }
    }
}

#[tokio::test]
async fn no_debug_output_holds_a_token_the_secret_or_an_event() {
    let mut event = timed(TITLE);
    event["location"] = json!("canary-place");
    let server = server_listing(&[event]).await;

    let listed = read(&calendar(&server)).await.expect("the read succeeds");

    let (_dir, config) = login_file(&login_json(), 0o600);
    let login = read_login(&config.token_file).expect("a good login file");
    let token = Secret(FIRST_TOKEN.to_owned());
    let printed = format!(
        "{listed:?} {:?} {token:?} {:?} {:?}",
        listed.events, login.client_secret, login.refresh_token
    );
    assert!(!printed.contains("canary"), "{printed}");
    assert!(!printed.contains("2026"), "{printed}");
}
