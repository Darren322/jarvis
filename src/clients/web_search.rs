//! Client for SearXNG, the search server on this home's network. It asks the
//! search engines on the internet; Jarvis only ever talks to it, under the rules
//! of `local_endpoint.rs` (web-search W2).
//!
//! No error or `Debug` output holds the sentence searched for or a result.

use std::{fmt, time::Duration};

use reqwest::{Response, StatusCode, Url, redirect::Policy};
use serde::{Deserialize, de::IgnoredAny};
use serde_json::Value;

use super::{
    local_endpoint::{LocalEndpointError, LocalEndpointResolver, validate_local_endpoint},
    pictures::PictureAddress,
};
use crate::config::SearchConfig;

/// Bounds one search, from connecting to the last byte of the reply.
pub(crate) const SEARCH_TIMEOUT: Duration = Duration::from_secs(6);
/// SearXNG's JSON repeats much of each result, and a page of them with their
/// extras is some tens of KiB.
const MAX_RESPONSE_BYTES: usize = 512 * 1024;

#[derive(Debug, thiserror::Error)]
pub(crate) enum WebSearchError {
    #[error("the search address is not usable")]
    Endpoint(#[from] LocalEndpointError),
    #[error("could not build the search HTTP client")]
    HttpClient(#[source] reqwest::Error),
    /// Carries no URL: it would hold the sentence.
    #[error("could not reach the search server")]
    Http(#[source] reqwest::Error),
    #[error(
        "the search server does not allow JSON replies; add json to search.formats in its settings"
    )]
    JsonDisabled,
    #[error("the search server returned {0}")]
    Status(StatusCode),
    #[error("the search reply was too large")]
    TooLarge,
    /// The position only: a parse error would quote the reply.
    #[error("the search reply was not the expected JSON (line {line}, column {column})")]
    MalformedReply { line: usize, column: usize },
    /// Nothing was found and an engine did not answer, which is what SearXNG
    /// says when it cannot get out. It is not the same as finding nothing.
    #[error("no search engine answered")]
    NoEngineAnswered,
}

impl WebSearchError {
    /// Every request error passes through here, so none keeps its URL.
    fn http(source: reqwest::Error) -> Self {
        Self::Http(source.without_url())
    }
}

/// One result, as the page wrote it: `title` and `text` are untrusted and of
/// any length. `title` is not blank.
pub(crate) struct SearchResult {
    pub(crate) title: String,
    /// The host the result is on, without "www.".
    pub(crate) site: String,
    /// Empty when the engine gave none.
    pub(crate) text: String,
    /// Google's small copy of its picture. Any other picture is none (W11).
    pub(crate) picture: Option<PictureAddress>,
}

impl fmt::Debug for SearchResult {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SearchResult")
            .finish_non_exhaustive()
    }
}

/// SearXNG's reply. Any field may be missing or null.
#[derive(Deserialize)]
struct SearchReply {
    results: Option<Vec<WireResult>>,
    /// Only whether there are any is read.
    unresponsive_engines: Option<Vec<IgnoredAny>>,
}

#[derive(Deserialize)]
struct WireResult {
    title: Option<String>,
    url: Option<String>,
    content: Option<String>,
    /// Of any type: a reply is not refused for its pictures.
    thumbnail: Option<Value>,
}

impl WireResult {
    /// `None` without a title or an http(s) address.
    fn usable(self) -> Option<SearchResult> {
        let title = self.title.filter(|title| !title.trim().is_empty())?;
        let url = Url::parse(&self.url?).ok()?;
        if !matches!(url.scheme(), "http" | "https") {
            return None;
        }
        let host = url.host_str()?;
        Some(SearchResult {
            title,
            site: host.strip_prefix("www.").unwrap_or(host).to_owned(),
            text: self.content.unwrap_or_default(),
            picture: self
                .thumbnail
                .as_ref()
                .and_then(Value::as_str)
                .and_then(PictureAddress::parse),
        })
    }
}

pub(crate) struct WebSearch {
    http: reqwest::Client,
    search_url: Url,
}

impl WebSearch {
    /// Refuses an address that is not on this network.
    pub(crate) fn new(config: &SearchConfig) -> Result<Self, WebSearchError> {
        let mut search_url = validate_local_endpoint(&config.url)?;
        search_url
            .path_segments_mut()
            .map_err(|()| LocalEndpointError::InvalidUrl)?
            .pop_if_empty()
            .push("search");
        let http = reqwest::Client::builder()
            .timeout(SEARCH_TIMEOUT)
            .retry(reqwest::retry::never())
            .no_proxy()
            .dns_resolver(LocalEndpointResolver)
            .redirect(Policy::none())
            .build()
            .map_err(WebSearchError::HttpClient)?;
        Ok(Self { http, search_url })
    }

    /// The results for `sentence`, best first. The sentence and the word `json`
    /// are all that is sent.
    pub(crate) async fn search(&self, sentence: &str) -> Result<Vec<SearchResult>, WebSearchError> {
        let mut url = self.search_url.clone();
        url.query_pairs_mut()
            .clear()
            .append_pair("q", sentence)
            .append_pair("format", "json");
        let response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(WebSearchError::http)?;
        match response.status() {
            status if status.is_success() => {}
            StatusCode::FORBIDDEN => return Err(WebSearchError::JsonDisabled),
            status => return Err(WebSearchError::Status(status)),
        }
        let body = bounded_body(response).await?;
        let reply: SearchReply =
            serde_json::from_slice(&body).map_err(|error| WebSearchError::MalformedReply {
                line: error.line(),
                column: error.column(),
            })?;
        let results: Vec<SearchResult> = reply
            .results
            .unwrap_or_default()
            .into_iter()
            .filter_map(WireResult::usable)
            .collect();
        let engine_failed = reply
            .unresponsive_engines
            .is_some_and(|engines| !engines.is_empty());
        if results.is_empty() && engine_failed {
            return Err(WebSearchError::NoEngineAnswered);
        }
        Ok(results)
    }
}

/// Reads the body in chunks so a reply cannot be buffered without bound.
async fn bounded_body(mut response: Response) -> Result<Vec<u8>, WebSearchError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(WebSearchError::http)? {
        if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err(WebSearchError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
#[path = "../../tests/unit/clients/web_search_tests.rs"]
mod tests;
