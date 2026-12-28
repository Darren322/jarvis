use super::local_endpoint::{LocalEndpointResolver, validate_local_endpoint};
use crate::config::LocalLlmConfig;
use rig_core::client::CompletionClient;
use rig_core::providers::openai;
use std::time::Duration;

/// Backstop for one model request, streaming included. Every caller has its own,
/// shorter deadline (a run, a cache warm-up, a fact-noting pass) and drops the
/// request when it passes, so this must stay above the longest of them.
pub(crate) const MODEL_REQUEST_TIMEOUT: Duration = Duration::from_secs(90);

// LEARNING: Keep the completion model and health-check HTTP client separate:
// they call different endpoints and use different timeout policies.
pub struct LocalLlm {
    model: openai::CompletionModel,
    http_client: reqwest::Client,
    health_url: String,
}

impl LocalLlm {
    // LEARNING: Rig 0.42.0's `CompletionModel` is `Clone`, so this returns an
    // owned clone of the model handle without consuming the stored field.
    pub fn model(&self) -> openai::CompletionModel {
        self.model.clone()
    }
    pub fn new(config: &LocalLlmConfig) -> Result<Self, Box<dyn std::error::Error>> {
        // Both destinations are checked before any request can be made. Do not
        // include the configured string in errors: URLs can contain secrets.
        let base_url = validate_local_endpoint(&config.base_url)?;
        let health_url = validate_local_endpoint(&config.health_url)?;

        // LEARNING: These builders configure the provider client and HTTP
        // client; they do not build a Rig agent or execute a model request.
        let generation_http_client = reqwest::Client::builder()
            .timeout(MODEL_REQUEST_TIMEOUT)
            .retry(reqwest::retry::never())
            .no_proxy()
            .dns_resolver(LocalEndpointResolver)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;

        let client = openai::CompletionsClient::builder()
            .api_key("local")
            .base_url(base_url.as_str())
            .http_client(generation_http_client)
            .build()?;

        let model = client.completion_model(&config.model);

        // LEARNING: Health checks use their own shorter timeout; model HTTP
        // uses `MODEL_REQUEST_TIMEOUT` with retries disabled. A timeout still cannot prove
        // that a remote server stopped processing the request.
        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(3))
            .no_proxy()
            .dns_resolver(LocalEndpointResolver)
            .redirect(reqwest::redirect::Policy::none())
            .build()?;

        Ok(Self {
            model,
            http_client,
            health_url: health_url.to_string(),
        })
    }
    pub async fn health_check(&self) -> Result<(), Box<dyn std::error::Error>> {
        // await?  <- ? if Ok helps to unwrap the value and keep going. If Err, immediately return that error from the current function
        let response = self.http_client.get(&self.health_url).send().await?;
        // returns Err if 404/500/503 etc.
        response.error_for_status()?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/clients/local_llm_tests.rs"]
mod tests;
