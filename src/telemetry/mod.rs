//! Traces: Rig's spans, sent over OTLP/HTTP to a viewer on this machine or the
//! LAN. Off unless an address is named, and only the attribute names in
//! `allowed` ever leave.

mod allowed;

use std::time::Duration;

use opentelemetry::trace::TracerProvider as _;
use opentelemetry_otlp::{Protocol, WithExportConfig as _, WithHttpConfig as _};
use opentelemetry_sdk::{
    Resource,
    error::OTelSdkError,
    trace::{BatchConfigBuilder, BatchSpanProcessor, Sampler, SdkTracerProvider},
};
use tracing::{Dispatch, level_filters::LevelFilter};
use tracing_subscriber::{Registry, filter::Targets, layer::SubscriberExt as _};

use crate::{
    clients::{LocalEndpointError, local_blocking_client},
    config::TelemetryConfig,
};

use allowed::AllowedOnly;

/// The name a viewer files Jarvis's traces under.
const SERVICE_NAME: &str = "jarvis";
/// Where OTLP/HTTP takes traces, for an address that names no path.
const TRACES_PATH: &str = "/v1/traces";
/// Whose spans and events are collected, by the start of their target. `rig`
/// covers `rig_agent` and `rig_core`. The HTTP stack is left out.
const TRACED_TARGETS: [&str; 2] = ["rig", SERVICE_NAME];
/// Spans waiting to be sent. One that finds the queue full is dropped.
const MAX_QUEUED_SPANS: usize = 2_048;
const MAX_SPANS_PER_EXPORT: usize = 512;
/// How long a span may wait in the queue.
const EXPORT_DELAY: Duration = Duration::from_secs(5);
/// One request to the viewer, on the exporter's own thread.
const EXPORT_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the end of the program waits for the last spans.
const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);

#[derive(Debug, thiserror::Error)]
pub(crate) enum TelemetryError {
    #[error("JARVIS_TRACES_URL was refused")]
    Endpoint(#[from] LocalEndpointError),
    #[error("could not build the trace client")]
    Client(#[source] reqwest::Error),
    #[error("could not build the trace exporter")]
    Exporter(#[source] opentelemetry_otlp::ExporterBuildError),
    #[error("could not install the trace collector")]
    Install(#[source] tracing::dispatcher::SetGlobalDefaultError),
    #[error("the last traces were not all sent")]
    Shutdown(#[source] OTelSdkError),
}

/// The running exporter: a bounded queue and one thread that empties it.
pub(crate) struct Telemetry {
    provider: SdkTracerProvider,
}

impl Telemetry {
    /// Installs for the whole process. Without a setting nothing is built, so
    /// no thread starts and nothing is collected.
    pub(crate) fn start(config: Option<&TelemetryConfig>) -> Result<Option<Self>, TelemetryError> {
        let Some(config) = config else {
            return Ok(None);
        };
        let (telemetry, dispatch) = Self::build(config)?;
        tracing::dispatcher::set_global_default(dispatch).map_err(TelemetryError::Install)?;
        Ok(Some(telemetry))
    }

    /// Builds the exporter and the subscriber that feeds it, installing
    /// neither. Call it outside an async runtime: the client blocks.
    fn build(config: &TelemetryConfig) -> Result<(Self, Dispatch), TelemetryError> {
        let (mut url, client) = local_blocking_client(&config.traces_url)?;
        if url.path() == "/" {
            url.set_path(TRACES_PATH);
        }
        let client = client
            .timeout(EXPORT_TIMEOUT)
            .build()
            .map_err(TelemetryError::Client)?;
        // Protocol, address and timeout are set here so that `OTEL_*` variables
        // cannot change them.
        let exporter = opentelemetry_otlp::SpanExporter::builder()
            .with_http()
            .with_http_client(client)
            .with_protocol(Protocol::HttpBinary)
            .with_endpoint(url.as_str())
            .with_timeout(EXPORT_TIMEOUT)
            .build()
            .map_err(TelemetryError::Exporter)?;
        // The same for the queue, its batches and, below, the sampler.
        let batches = BatchConfigBuilder::default()
            .with_max_queue_size(MAX_QUEUED_SPANS)
            .with_max_export_batch_size(MAX_SPANS_PER_EXPORT)
            .with_scheduled_delay(EXPORT_DELAY)
            .build();
        let processor = BatchSpanProcessor::builder(AllowedOnly(exporter))
            .with_batch_config(batches)
            .build();
        let provider = SdkTracerProvider::builder()
            .with_span_processor(processor)
            .with_sampler(Sampler::AlwaysOn)
            // `builder()` would read `OTEL_RESOURCE_ATTRIBUTES`.
            .with_resource(
                Resource::builder_empty()
                    .with_service_name(SERVICE_NAME)
                    .build(),
            )
            .build();

        let targets = TRACED_TARGETS
            .into_iter()
            .fold(Targets::new(), |targets, target| {
                targets.with_target(target, LevelFilter::INFO)
            });
        let layer = tracing_opentelemetry::layer().with_tracer(provider.tracer(SERVICE_NAME));
        let dispatch = Dispatch::new(Registry::default().with(layer).with(targets));
        Ok((Self { provider }, dispatch))
    }

    /// Sends what is still queued, waiting at most [`SHUTDOWN_WAIT`].
    pub(crate) fn shutdown(self) -> Result<(), TelemetryError> {
        self.provider
            .shutdown_with_timeout(SHUTDOWN_WAIT)
            .map_err(TelemetryError::Shutdown)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/telemetry/telemetry_tests.rs"]
mod tests;
