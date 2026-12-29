use std::{
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

use opentelemetry::{
    Key, SpanId, TraceId,
    trace::{Link, SpanContext, SpanKind, TraceFlags, TraceState},
};
use opentelemetry_sdk::trace::{SpanEvents, SpanLinks};

use super::*;

/// Keeps what it is given, in place of the network.
#[derive(Clone, Debug, Default)]
struct Kept {
    spans: Arc<Mutex<Vec<SpanData>>>,
    resource: Arc<Mutex<Option<Resource>>>,
}

impl SpanExporter for Kept {
    async fn export(&self, batch: Vec<SpanData>) -> OTelSdkResult {
        self.spans.lock().expect("not poisoned").extend(batch);
        Ok(())
    }

    fn set_resource(&mut self, resource: &Resource) {
        *self.resource.lock().expect("not poisoned") = Some(resource.clone());
    }
}

fn private() -> KeyValue {
    KeyValue::new("private.words", "PrivateWords")
}

fn context() -> SpanContext {
    SpanContext::new(
        TraceId::from(1_u128),
        SpanId::from(2_u64),
        TraceFlags::SAMPLED,
        false,
        TraceState::default(),
    )
}

// What `tracing` cannot put on a span, so the end-to-end tests cannot send it.

#[test]
fn a_resource_keeps_its_allowed_attributes_only() {
    let kept = Kept::default();
    let mut exporter = AllowedOnly(kept.clone());

    exporter.set_resource(
        &Resource::builder_empty()
            .with_service_name("jarvis")
            .with_attribute(private())
            .build(),
    );

    let resource = kept.resource.lock().expect("not poisoned");
    let names: Vec<&str> = resource
        .as_ref()
        .expect("a resource was passed on")
        .iter()
        .map(|(key, _)| key.as_str())
        .collect();
    assert_eq!(names, ["service.name"]);
}

#[tokio::test]
async fn links_and_the_scope_are_stripped_and_times_are_not_touched() {
    let start = SystemTime::UNIX_EPOCH + Duration::from_secs(10);
    let end = start + Duration::from_millis(1_234);
    let tool = KeyValue::new("gen_ai.tool.name", "set_timer");
    let mut links = SpanLinks::default();
    links
        .links
        .push(Link::new(context(), vec![private(), tool.clone()], 0));
    let span = SpanData {
        span_context: context(),
        parent_span_id: SpanId::INVALID,
        parent_span_is_remote: false,
        span_kind: SpanKind::Internal,
        name: Cow::Borrowed("execute_tool"),
        start_time: start,
        end_time: end,
        attributes: vec![private(), tool.clone()],
        dropped_attributes_count: 0,
        events: SpanEvents::default(),
        links,
        status: Status::Ok,
        instrumentation_scope: InstrumentationScope::builder("PrivateWords")
            .with_attributes([private()])
            .build(),
    };
    let kept = Kept::default();

    AllowedOnly(kept.clone())
        .export(vec![span])
        .await
        .expect("it is kept");

    let spans = kept.spans.lock().expect("not poisoned");
    let [sent] = spans.as_slice() else {
        panic!("one span, not {}", spans.len());
    };
    assert_eq!(sent.name, "execute_tool");
    assert_eq!((sent.start_time, sent.end_time), (start, end));
    assert_eq!(sent.status, Status::Ok);
    assert_eq!(sent.attributes, std::slice::from_ref(&tool));
    assert_eq!(sent.links.links[0].attributes, [tool]);
    assert_eq!(sent.instrumentation_scope.name(), "jarvis");
    assert_eq!(
        sent.instrumentation_scope
            .attributes()
            .map(|attribute| &attribute.key)
            .collect::<Vec<&Key>>(),
        Vec::<&Key>::new()
    );
}
