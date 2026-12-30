use std::{error::Error as _, time::Duration};

use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};

use super::*;

const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0 a drawn picture";
const PNG: &[u8] = b"\x89PNG\r\n\x1A\n a drawn picture";
const WEBP: &[u8] = b"RIFF\x10\0\0\0WEBPVP8 a drawn picture";
const ADDRESS: &str = "https://encrypted-tbn0.gstatic.com/images?q=tbn:secret%20Korea&s";

async fn server(reply: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any()).respond_with(reply).mount(&server).await;
    server
}

fn client(server: &MockServer) -> PictureClient {
    let address = Url::parse(&server.uri()).expect("a URL");
    PictureClient::with_server(address, false).expect("a client")
}

fn reply(media_type: &str, body: &[u8]) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(body, media_type)
}

async fn load(reply: ResponseTemplate) -> Result<Picture, PictureError> {
    let server = server(reply).await;
    let address = PictureAddress::parse(ADDRESS).expect("Google's");
    client(&server).load(&address).await
}

#[test]
fn only_googles_picture_server_over_https_is_an_address() {
    for address in [
        ADDRESS,
        "https://encrypted-tbn0.gstatic.com:443/images?q=tbn:a",
        "HTTPS://Encrypted-TBN0.gstatic.com/images",
    ] {
        assert!(PictureAddress::parse(address).is_some(), "{address}");
    }
    for address in [
        "",
        "/image_proxy?url=x",
        "//encrypted-tbn0.gstatic.com/images",
        "http://encrypted-tbn0.gstatic.com/images",
        "https://encrypted-tbn0.gstatic.com:8443/images",
        "https://encrypted-tbn1.gstatic.com/images",
        "https://gstatic.com/images",
        "https://encrypted-tbn0.gstatic.com.evil.example/images",
        "https://encrypted-tbn0.gstatic.com@evil.example/images",
        "https://name@encrypted-tbn0.gstatic.com/images",
        "https://name:word@encrypted-tbn0.gstatic.com/images",
        "https://evil.example/https://encrypted-tbn0.gstatic.com/images",
        "https://visitkorea.or.kr/palace.jpg",
        "https://127.0.0.1/a.jpg",
        "data:image/png;base64,AAAA",
        "file:///etc/passwd",
    ] {
        assert_eq!(PictureAddress::parse(address), None, "{address}");
    }
}

#[tokio::test]
async fn each_kind_of_picture_is_loaded_and_only_its_address_is_sent() {
    for (media_type, body, kind) in [
        ("image/jpeg", JPEG, PictureKind::Jpeg),
        ("image/png", PNG, PictureKind::Png),
        ("Image/WebP; charset=binary", WEBP, PictureKind::WebP),
    ] {
        let server = server(reply(media_type, body)).await;
        let address = PictureAddress::parse(ADDRESS).expect("Google's");

        let picture = client(&server).load(&address).await.expect("a picture");

        assert_eq!((picture.kind, picture.bytes.as_ref()), (kind, body));
        let requests = server.received_requests().await.expect("recorded");
        let [request] = requests.as_slice() else {
            panic!("one request");
        };
        assert_eq!(request.url.path(), "/images");
        assert_eq!(request.url.query(), Some("q=tbn:secret%20Korea&s"));
        for name in ["referer", "cookie", "user-agent", "authorization"] {
            assert!(!request.headers.contains_key(name), "{name}");
        }
    }
}

/// A path may begin with two slashes, which joined to a host would name another.
#[tokio::test]
async fn an_address_cannot_lead_to_another_server() {
    let server = server(reply("image/jpeg", JPEG)).await;
    let address = "https://encrypted-tbn0.gstatic.com//evil.example/a.jpg";
    let address = PictureAddress::parse(address).expect("still Google's");

    client(&server).load(&address).await.expect("a picture");

    let requests = server.received_requests().await.expect("recorded");
    assert_eq!(requests[0].url.path(), "//evil.example/a.jpg");
}

#[tokio::test]
async fn what_is_not_a_picture_is_refused_by_its_name_and_by_its_first_bytes() {
    for (media_type, body) in [
        ("text/html", JPEG),
        ("image/svg+xml", b"<svg/>".as_slice()),
        ("image/gif", b"GIF89a".as_slice()),
        ("image/jpeg", b"<html>".as_slice()),
        ("image/jpeg", PNG),
        ("image/webp", b"RIFF\x10\0\0\0WAVE".as_slice()),
        ("image/jpeg", b"".as_slice()),
    ] {
        let refused = load(reply(media_type, body)).await;
        assert!(
            matches!(refused, Err(PictureError::NotAPicture)),
            "{media_type}: {refused:?}"
        );
    }
    let nameless = load(ResponseTemplate::new(200).set_body_bytes(JPEG)).await;
    assert!(matches!(nameless, Err(PictureError::NotAPicture)));
}

#[tokio::test]
async fn a_picture_at_the_size_limit_is_loaded_and_one_byte_more_is_refused() {
    assert_eq!(MAX_PICTURE_BYTES, 262_144);
    for (size, fits) in [(262_144, true), (262_145, false)] {
        let mut body = JPEG.to_vec();
        body.resize(size, 0);

        match load(reply("image/jpeg", &body)).await {
            Ok(picture) => assert!(fits && picture.bytes.len() == size, "{size}"),
            Err(PictureError::TooLarge) => assert!(!fits, "{size}"),
            Err(error) => panic!("{size}: {error}"),
        }
    }
}

#[tokio::test]
async fn a_redirect_is_not_followed_and_an_error_is_no_picture() {
    let elsewhere = server(reply("image/jpeg", JPEG)).await;
    let redirect = ResponseTemplate::new(302).insert_header("location", elsewhere.uri().as_str());

    let refused = load(redirect).await;

    assert!(matches!(refused, Err(PictureError::Status(status)) if status.as_u16() == 302));
    let asked = elsewhere.received_requests().await.expect("recorded");
    assert!(asked.is_empty());

    let missing = ResponseTemplate::new(404).set_body_raw(JPEG, "image/jpeg");
    assert!(matches!(
        load(missing).await,
        Err(PictureError::Status(status)) if status.as_u16() == 404
    ));
}

#[tokio::test(start_paused = true)]
async fn a_slow_picture_is_given_up_on_and_no_text_holds_its_address() {
    let slow = reply("image/jpeg", JPEG).set_delay(Duration::from_secs(3600));
    let started = tokio::time::Instant::now();

    let error = load(slow).await.expect_err("no answer");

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
    let address = PictureAddress::parse(ADDRESS).expect("Google's");
    assert!(!format!("{address:?}").contains("secret"));
}

#[tokio::test]
async fn outside_tests_only_https_is_asked() {
    let server = server(reply("image/jpeg", JPEG)).await;
    let address = Url::parse(&server.uri()).expect("a URL");
    let strict = PictureClient::with_server(address, true).expect("a client");
    let google = PictureAddress::parse(ADDRESS).expect("Google's");

    let refused = strict.load(&google).await;

    assert!(matches!(refused, Err(PictureError::Http(_))));
    assert_eq!(
        PictureClient::new().expect("a client").server.as_str(),
        "https://encrypted-tbn0.gstatic.com/"
    );
}
