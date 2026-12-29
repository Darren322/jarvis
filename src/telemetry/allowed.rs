//! The last stop before anything is sent: what is not let through here never
//! leaves Jarvis. Attribute **names** are checked, not values, so a name belongs
//! on the list only if code, configuration or a fixed set writes its value.
//! Messages and descriptions can quote private text, so none of them is kept.

use std::{borrow::Cow, future::Future, time::Duration};

use opentelemetry::{InstrumentationScope, KeyValue, trace::Status};
use opentelemetry_sdk::{
    Resource,
    error::OTelSdkResult,
    trace::{SpanData, SpanExporter},
};

use super::SERVICE_NAME;

/// Every attribute that may be sent, on a span, an event, a link or the
/// resource. Everything else is removed.
const ALLOWED_ATTRIBUTES: [&str; 15] = [
    "service.name",
    "gen_ai.operation.name",
    "gen_ai.provider.name",
    "gen_ai.request.model",
    "gen_ai.agent.name",
    // The model's own word for the tool. Rig fails a call to a name the agent
    // does not have before there is a span for it, and no hook here repairs
    // or skips one.
    "gen_ai.tool.name",
    "gen_ai.tool.type",
    "gen_ai.tool.call.outcome",
    "gen_ai.tool.error.type",
    "gen_ai.usage.input_tokens",
    "gen_ai.usage.output_tokens",
    "gen_ai.usage.cache_read.input_tokens",
    "gen_ai.usage.cache_creation.input_tokens",
    "gen_ai.usage.tool_use_prompt_tokens",
    "gen_ai.usage.reasoning_tokens",
];
/// Replaces a span name that was made while running.
const UNNAMED_SPAN: &str = "span";
/// Replaces every event's name, which is its message.
const EVENT_NAME: &str = "event";

/// Sends through `E` only what the list allows.
#[derive(Debug)]
pub(super) struct AllowedOnly<E>(pub(super) E);

impl<E: SpanExporter> SpanExporter for AllowedOnly<E> {
    fn export(&self, mut batch: Vec<SpanData>) -> impl Future<Output = OTelSdkResult> + Send {
        batch.iter_mut().for_each(strip);
        self.0.export(batch)
    }

    fn shutdown_with_timeout(&self, timeout: Duration) -> OTelSdkResult {
        self.0.shutdown_with_timeout(timeout)
    }

    fn force_flush(&self) -> OTelSdkResult {
        self.0.force_flush()
    }

    fn set_resource(&mut self, resource: &Resource) {
        let allowed = resource
            .iter()
            .filter(|(key, _)| is_allowed(key.as_str()))
            .map(|(key, value)| KeyValue::new(key.clone(), value.clone()));
        self.0
            .set_resource(&Resource::builder_empty().with_attributes(allowed).build());
    }
}

fn is_allowed(name: &str) -> bool {
    ALLOWED_ATTRIBUTES.contains(&name)
}

fn keep_allowed(attributes: &mut Vec<KeyValue>) {
    attributes.retain(|attribute| is_allowed(attribute.key.as_str()));
}

fn strip(span: &mut SpanData) {
    // A name written in the code is borrowed for the program's life. One that
    // was built while running (the `otel.name` field) is owned, and may hold
    // anything.
    if matches!(span.name, Cow::Owned(_)) {
        span.name = Cow::Borrowed(UNNAMED_SPAN);
    }
    keep_allowed(&mut span.attributes);
    for event in &mut span.events.events {
        event.name = Cow::Borrowed(EVENT_NAME);
        keep_allowed(&mut event.attributes);
    }
    for link in &mut span.links.links {
        keep_allowed(&mut link.attributes);
    }
    match span.status {
        Status::Error { .. } => span.status = Status::error(""),
        Status::Ok | Status::Unset => {}
    }
    span.instrumentation_scope = InstrumentationScope::builder(SERVICE_NAME).build();
}

#[cfg(test)]
#[path = "../../tests/unit/telemetry/allowed_tests.rs"]
mod tests;
