//! The small copies of pictures that Google keeps beside its search results, and
//! the only ones Jarvis loads (web-search W11): the websites found learn nothing.
//!
//! No error or `Debug` output holds an address or a picture: they tell what
//! Darren searched for.

use std::{fmt, time::Duration};

use reqwest::{StatusCode, Url, header::CONTENT_TYPE, redirect::Policy};
use tokio_util::bytes::Bytes;

/// The one host asked for pictures. No setting changes it.
const PICTURE_HOST: &str = "encrypted-tbn0.gstatic.com";
/// Bounds one picture, from connecting to its last byte.
pub(crate) const PICTURE_TIMEOUT: Duration = Duration::from_secs(6);
/// These pictures are some hundred pixels wide and take about 10 KiB.
pub(crate) const MAX_PICTURE_BYTES: usize = 256 * 1024;

#[derive(Debug, thiserror::Error)]
pub(crate) enum PictureError {
    #[error("could not build the picture HTTPS client")]
    HttpClient(#[source] reqwest::Error),
    /// Carries no URL.
    #[error("could not reach the picture server")]
    Http(#[source] reqwest::Error),
    /// A redirect is one of these: none is followed.
    #[error("the picture server returned {0}")]
    Status(StatusCode),
    #[error("the reply is not a JPEG, PNG or WebP picture")]
    NotAPicture,
    #[error("the picture was too large")]
    TooLarge,
}

impl PictureError {
    /// Every request error passes through here, so none keeps its URL.
    fn http(source: reqwest::Error) -> Self {
        Self::Http(source.without_url())
    }
}

/// Where a picture is on [`PICTURE_HOST`]. It keeps no host, so it cannot lead
/// anywhere else.
#[derive(Clone, Eq, PartialEq)]
pub(crate) struct PictureAddress {
    path: String,
    query: Option<String>,
}

impl PictureAddress {
    /// `None` unless `address` is https on [`PICTURE_HOST`], on the usual port
    /// and without a login.
    pub(crate) fn parse(address: &str) -> Option<Self> {
        let url = Url::parse(address).ok()?;
        let is_google = url.scheme() == "https"
            && url.host_str() == Some(PICTURE_HOST)
            && url.port().is_none()
            && url.username().is_empty()
            && url.password().is_none();
        is_google.then(|| Self {
            path: url.path().to_owned(),
            query: url.query().map(str::to_owned),
        })
    }
}

impl fmt::Debug for PictureAddress {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PictureAddress([redacted])")
    }
}

/// The kinds of picture that are shown. An SVG is a document, so it is not one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PictureKind {
    Jpeg,
    Png,
    WebP,
}

impl PictureKind {
    const ALL: [Self; 3] = [Self::Jpeg, Self::Png, Self::WebP];

    pub(crate) const fn media_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::WebP => "image/webp",
        }
    }

    /// The kind a `Content-Type` header names, its parameters left aside.
    fn named(content_type: &str) -> Option<Self> {
        let named = content_type.split(';').next()?.trim();
        Self::ALL
            .into_iter()
            .find(|kind| kind.media_type().eq_ignore_ascii_case(named))
    }

    /// Whether `bytes` start as this kind does.
    fn starts(self, bytes: &[u8]) -> bool {
        match self {
            Self::Jpeg => bytes.starts_with(b"\xFF\xD8\xFF"),
            Self::Png => bytes.starts_with(b"\x89PNG\r\n\x1A\n"),
            Self::WebP => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        }
    }
}

/// One picture as it came, at most [`MAX_PICTURE_BYTES`]. Cheap to clone.
#[derive(Clone, Eq, PartialEq)]
pub(crate) struct Picture {
    pub(crate) kind: PictureKind,
    pub(crate) bytes: Bytes,
}

impl fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Picture")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// Loads pictures. Cheap to clone.
#[derive(Clone)]
pub(crate) struct PictureClient {
    http: reqwest::Client,
    server: Url,
}

impl PictureClient {
    pub(crate) fn new() -> Result<Self, PictureError> {
        let server = Url::parse(&format!("https://{PICTURE_HOST}/"))
            .expect("the picture host makes a valid URL");
        Self::with_server(server, true)
    }

    /// Only `new` and the tests choose the server: no setting can.
    fn with_server(server: Url, https_only: bool) -> Result<Self, PictureError> {
        // Not the client of `web_search.rs`: that one can reach only this network.
        let http = reqwest::Client::builder()
            .timeout(PICTURE_TIMEOUT)
            .https_only(https_only)
            .retry(reqwest::retry::never())
            .no_proxy()
            .referer(false)
            .redirect(Policy::none())
            .build()
            .map_err(PictureError::HttpClient)?;
        Ok(Self { http, server })
    }

    pub(crate) async fn load(&self, address: &PictureAddress) -> Result<Picture, PictureError> {
        let mut url = self.server.clone();
        url.set_path(&address.path);
        url.set_query(address.query.as_deref());
        let mut response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(PictureError::http)?;
        if response.status() != StatusCode::OK {
            return Err(PictureError::Status(response.status()));
        }
        let kind = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(PictureKind::named)
            .ok_or(PictureError::NotAPicture)?;
        let mut bytes = Vec::new();
        // In chunks, so a reply cannot be buffered without bound.
        while let Some(chunk) = response.chunk().await.map_err(PictureError::http)? {
            if bytes.len() + chunk.len() > MAX_PICTURE_BYTES {
                return Err(PictureError::TooLarge);
            }
            bytes.extend_from_slice(&chunk);
        }
        if !kind.starts(&bytes) {
            return Err(PictureError::NotAPicture);
        }
        Ok(Picture {
            kind,
            bytes: bytes.into(),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/clients/pictures_tests.rs"]
mod tests;
