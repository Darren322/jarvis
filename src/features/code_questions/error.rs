//! Why a code question got no answer.
//!
//! Rig's errors are deliberately not kept as causes: they carry the request's
//! history or the provider's reply, which can quote the request. Only the kind
//! and the HTTP status survive.

use rig_agent::{agent::StreamingError, completion::PromptError, prelude::CompletionError};
use serde_json::Value;

use super::repo::RepoError;

#[derive(Debug, thiserror::Error)]
pub(crate) enum CodeQuestionError {
    #[error("the published code could not be read")]
    PublishedCode(#[source] RepoError),
    #[error("openrouter could not be reached")]
    Unreachable,
    #[error("there is no internet, so openrouter cannot be reached")]
    NoInternet,
    #[error("openrouter is not answering, though the internet is")]
    NotAnswering,
    #[error("the openrouter key has reached its limit or has no credit left")]
    LimitReached,
    #[error("openrouter does not accept the key")]
    KeyRejected,
    #[error("no host for this model meets the privacy settings (status {status})")]
    NoHost { status: u16 },
    #[error("openrouter is busy")]
    Busy,
    #[error("the question took too long")]
    TooSlow,
    #[error("the question took too many steps")]
    TooManySteps,
    #[error("the model's reply was cut off")]
    CutOff,
    #[error("the model asked for a tool it was not offered")]
    UnknownTool,
    #[error("the model gave no answer")]
    NoAnswer,
    #[error("openrouter failed (status {status:?})")]
    Cloud { status: Option<u16> },
}

impl CodeQuestionError {
    /// The one line Darren hears.
    pub(crate) fn line(&self) -> &'static str {
        match self {
            Self::PublishedCode(RepoError::NotPublished) => {
                "I cannot find the published version of my code."
            }
            Self::PublishedCode(_) => "I could not read my published code.",
            Self::Unreachable => {
                "I cannot reach OpenRouter, so I cannot look into my code right now. \
                 What runs at home still works."
            }
            Self::NoInternet => "There is no internet, so I cannot reach OpenRouter.",
            Self::NotAnswering => "OpenRouter is not answering. The internet itself works.",
            Self::LimitReached => "The cloud key has reached its limit.",
            Self::KeyRejected => "The cloud does not accept the key.",
            Self::NoHost { .. } => {
                "I found no host for that model that keeps nothing. Try another model."
            }
            Self::Busy => "The cloud is busy. Try again in a moment.",
            Self::TooSlow => "That took too long, so I stopped.",
            Self::TooManySteps => "That took too many steps, so I stopped.",
            Self::CutOff => "The answer was cut off.",
            Self::UnknownTool | Self::NoAnswer | Self::Cloud { .. } => {
                "The cloud gave me no answer."
            }
        }
    }

    pub(super) fn from_streaming(error: StreamingError) -> Self {
        match error {
            StreamingError::Completion(error) => Self::from_completion(&error),
            StreamingError::Prompt(error) => match *error {
                PromptError::CompletionError(error) => Self::from_completion(&error),
                PromptError::MaxTurnsError { .. } => Self::TooManySteps,
                // Only the run's own hook cancels, for a reply that was cut off.
                PromptError::PromptCancelled { .. } => Self::CutOff,
                PromptError::UnknownToolCall { .. } => Self::UnknownTool,
                PromptError::MemoryError(_) => Self::Cloud { status: None },
            },
        }
    }

    fn from_completion(error: &CompletionError) -> Self {
        let body: Option<Value> = error
            .provider_response_body()
            .and_then(|body| serde_json::from_str(body).ok());
        let envelope = body.as_ref().and_then(|body| body.get("error"));
        // A failure after the reply started arrives with status 200 and says its
        // own code inside.
        let status = error
            .provider_response_status()
            .map(|status| status.as_u16())
            .filter(|status| !(200..300).contains(status))
            .or_else(|| {
                let code = envelope?.get("code")?.as_u64()?;
                u16::try_from(code).ok()
            });
        // Which limit was hit; only that it is named matters.
        let names_a_limit = envelope
            .and_then(|envelope| envelope.get("metadata"))
            .and_then(|metadata| metadata.get("limit_source"))
            .is_some();
        match status {
            Some(402) => Self::LimitReached,
            // OpenRouter gives 403 for a spent key limit and for other refusals.
            Some(403) if names_a_limit => Self::LimitReached,
            Some(401) => Self::KeyRejected,
            Some(status @ (404 | 503)) => Self::NoHost { status },
            Some(429) => Self::Busy,
            Some(408) => Self::TooSlow,
            Some(status) => Self::Cloud {
                status: Some(status),
            },
            // A request that never got an answer. On a stream Rig 0.42.0 gives
            // it as a provider error with neither status nor body.
            None if envelope.is_none()
                && matches!(
                    error,
                    CompletionError::HttpError(_) | CompletionError::ProviderError(_)
                ) =>
            {
                Self::Unreachable
            }
            None => Self::Cloud { status: None },
        }
    }
}
