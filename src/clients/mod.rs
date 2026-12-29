pub(crate) mod google_calendar;
pub(crate) mod health;
pub(crate) mod internet;
mod local_endpoint;
pub(crate) use local_endpoint::{LocalEndpointError, local_blocking_client};
pub mod local_llm;
pub(crate) mod openrouter;
pub(crate) mod remote_embeddings;
pub(crate) mod speech_to_text;
