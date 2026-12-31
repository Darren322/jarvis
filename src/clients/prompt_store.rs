//! What the model server at home has read, saved there under a name and loaded again
//! (llama-server's `--slot-save-path`). Loading leaves the saved copy as it is.

use std::time::Duration;

use reqwest::{Url, redirect::Policy};
use serde_json::json;

use super::local_endpoint::{LocalEndpointError, LocalEndpointResolver, validate_local_endpoint};

/// A save or load takes about 0.1 s, but waits for the slot to be free.
const STORE_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, thiserror::Error)]
pub(crate) enum PromptStoreError {
    #[error("prompt store URL is not allowed")]
    InvalidEndpoint(#[from] LocalEndpointError),
    #[error("the model server has not saved it")]
    NotSaved,
    #[error("the model server could not save or load what it read")]
    Http(#[source] reqwest::Error),
}

/// Cheap to clone: clones share one connection pool.
#[derive(Clone, Debug)]
pub(crate) struct PromptStore {
    http: reqwest::Client,
    root: Url,
}

impl PromptStore {
    /// `base_url` is the server's configured URL (it may end in `/v1`).
    pub(crate) fn new(base_url: &str) -> Result<Self, PromptStoreError> {
        let root = validate_local_endpoint(base_url)?
            .join("/slots/")
            .map_err(|_| LocalEndpointError::InvalidUrl)?;
        let http = reqwest::Client::builder()
            .timeout(STORE_TIMEOUT)
            .retry(reqwest::retry::never())
            .no_proxy()
            .dns_resolver(LocalEndpointResolver)
            .redirect(Policy::none())
            .build()
            .map_err(PromptStoreError::Http)?;
        Ok(Self { http, root })
    }

    /// Saves what `slot` holds as `name`, over what had that name.
    pub(crate) async fn save(&self, slot: u8, name: &str) -> Result<(), PromptStoreError> {
        self.act(slot, "save", name).await
    }

    /// Puts `name` in `slot`. After a failure the slot may hold nothing.
    pub(crate) async fn load(&self, slot: u8, name: &str) -> Result<(), PromptStoreError> {
        self.act(slot, "restore", name).await
    }

    async fn act(&self, slot: u8, action: &str, name: &str) -> Result<(), PromptStoreError> {
        let mut url = self
            .root
            .join(&slot.to_string())
            .map_err(|_| LocalEndpointError::InvalidUrl)?;
        url.query_pairs_mut().append_pair("action", action);
        self.http
            .post(url)
            .json(&json!({ "filename": name }))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(PromptStoreError::Http)?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/clients/prompt_store_tests.rs"]
mod tests;
