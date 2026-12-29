//! The one client that sends anything to a cloud model (code-questions S1, S3).
//!
//! The Rig client never leaves this module. The only model it hands out is a
//! [`PrivateModel`], so every request of every run passes [`keep_private`].
//! `local_endpoint.rs` is not involved: it still refuses cloud addresses for the
//! local servers.

use std::{future::Future, time::Duration};

use rig_core::{
    client::CompletionClient,
    completion::{
        CompletionError, CompletionModel, CompletionRequest, CompletionResponse,
        ProviderCapabilities,
    },
    providers::openrouter::{self, DataCollection, ProviderPreferences},
    streaming::StreamingCompletionResponse,
};
use serde_json::{Value, json};

use crate::config::ApiKey;

/// Where the cloud requests go. No setting or environment variable changes it.
const OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api/v1";

/// How long connecting may take, name lookup and TLS included, so a question
/// asked with no internet fails in seconds.
const OPENROUTER_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Backstop for one request, streaming included. A code question has its own,
/// shorter deadline for all its requests together, so this stays above it.
const OPENROUTER_REQUEST_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, thiserror::Error)]
pub(crate) enum OpenRouterError {
    #[error("could not build the HTTPS client")]
    Transport(#[source] reqwest::Error),
    #[error("could not build the OpenRouter client")]
    Client(#[source] rig_core::http_client::Error),
}

pub(crate) struct OpenRouter {
    client: openrouter::Client,
}

impl OpenRouter {
    pub(crate) fn new(key: &ApiKey) -> Result<Self, OpenRouterError> {
        Self::with_base_url(key, OPENROUTER_BASE_URL, true)
    }

    /// `https_only` is false only for the fake server of a test.
    fn with_base_url(
        key: &ApiKey,
        base_url: &str,
        https_only: bool,
    ) -> Result<Self, OpenRouterError> {
        // No redirect, proxy, retry or referer: the text goes to one address, once.
        // No app name either: Rig sends one only when asked to.
        let http_client = reqwest::Client::builder()
            .https_only(https_only)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .retry(reqwest::retry::never())
            .referer(false)
            .connect_timeout(OPENROUTER_CONNECT_TIMEOUT)
            .timeout(OPENROUTER_REQUEST_TIMEOUT)
            .build()
            .map_err(OpenRouterError::Transport)?;
        let client = openrouter::Client::builder()
            .api_key(key.expose())
            .base_url(base_url)
            .http_client(http_client)
            .build()
            .map_err(OpenRouterError::Client)?;
        Ok(Self { client })
    }

    /// The model `id`, which can be asked only with the privacy settings on.
    pub(crate) fn model(&self, id: &str) -> PrivateModel<openrouter::CompletionModel> {
        PrivateModel(self.client.completion_model(id))
    }
}

/// A model whose every request carries [`privacy_params`].
pub(crate) struct PrivateModel<M>(M);

impl<M: CompletionModel> CompletionModel for PrivateModel<M> {
    fn completion(
        &self,
        mut request: CompletionRequest,
    ) -> impl Future<Output = Result<CompletionResponse, CompletionError>>
    + rig_core::wasm_compat::WasmCompatSend {
        keep_private(&mut request);
        self.0.completion(request)
    }

    fn stream(
        &self,
        mut request: CompletionRequest,
    ) -> impl Future<Output = Result<StreamingCompletionResponse, CompletionError>>
    + rig_core::wasm_compat::WasmCompatSend {
        keep_private(&mut request);
        self.0.stream(request)
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }
}

/// Puts the privacy settings on one request, whatever it held before: nothing that
/// built it can add a setting, take one out or name another model.
fn keep_private(request: &mut CompletionRequest) {
    request.model = None;
    request.additional_params = Some(privacy_params());
}

/// S3: only hosts that neither keep the text nor train on it, and that honour
/// every parameter sent. The web search plugin is switched off too, because an
/// account can turn it on for every request, and it sends the question to a
/// search engine, which the opt-in (S1) does not name.
fn privacy_params() -> Value {
    let provider = ProviderPreferences::new()
        .data_collection(DataCollection::Deny)
        .zdr(true)
        .require_parameters(true);
    let mut params = provider.to_json();
    params["plugins"] = json!([{ "id": "web", "enabled": false }]);
    params
}

#[cfg(test)]
#[path = "../../tests/unit/clients/openrouter_tests.rs"]
mod tests;
