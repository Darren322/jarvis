use std::collections::BTreeSet;

use futures_util::StreamExt;
use rig_agent::AgentBuilder;
use rig_core::{
    completion::Usage,
    test_utils::{MockCompletionModel, MockStreamEvent},
};

use super::{
    ALLOWED_TOOLS, OptionalTools, ToolAccess,
    calendar::{CalendarAccess, CalendarFailure},
    offered_tools, register, register_calendar, register_web_search,
};
use crate::clients::web_search::WebSearch;
use crate::config::SearchConfig;
use crate::features::{internet::InternetHandle, panel, timers};

/// Runs one turn with no Jarvis policy attached, so the request lists every
/// tool registered with Rig rather than only the allowed ones.
#[tokio::test]
async fn registered_tools_match_the_allowed_list() {
    let model = MockCompletionModel::from_stream_turns([[
        MockStreamEvent::text("ok"),
        MockStreamEvent::final_response(Usage::new()),
    ]]);
    let handle = model.clone();
    let builder = register(
        AgentBuilder::new(model),
        panel::channel().0,
        timers::channel().0,
        Default::default(),
    );
    let access = CalendarAccess::Unusable(CalendarFailure::SignIn);
    let builder = register_calendar(
        builder,
        access,
        panel::channel().0,
        tokio::sync::watch::channel(None).1,
    );
    let search = WebSearch::new(&SearchConfig {
        url: "http://127.0.0.1:9".to_owned(),
    })
    .expect("a loopback address");
    let agent = register_web_search(
        builder,
        search,
        panel::channel().0,
        InternetHandle::not_yet_checked(),
    )
    .build();

    let mut stream = agent.runner("hello").stream().await;
    while let Some(item) = stream.next().await {
        item.expect("the scripted turn completes");
    }

    let registered: BTreeSet<_> = handle.requests()[0]
        .tools
        .iter()
        .map(|tool| tool.name.clone())
        .collect();
    let allowed: BTreeSet<_> = ALLOWED_TOOLS
        .iter()
        .map(|rule| rule.name.to_owned())
        .collect();
    assert_eq!(
        registered, allowed,
        "every tool must be both registered and listed in `ALLOWED_TOOLS`"
    );
    assert_eq!(allowed.len(), ALLOWED_TOOLS.len(), "tool names are unique");
}

#[test]
fn each_optional_tool_is_left_out_unless_it_is_registered() {
    let offered = |calendar, web_search| {
        offered_tools(OptionalTools {
            calendar,
            web_search,
        })
        .collect::<Vec<_>>()
    };
    let always = offered(false, false);
    let with = |more: &[&'static str]| [always.as_slice(), more].concat();

    assert_eq!(always.len(), ALLOWED_TOOLS.len() - 2);
    assert_eq!(offered(true, false), with(&["calendar"]));
    assert_eq!(offered(false, true), with(&["web_search"]));
    assert_eq!(offered(true, true), with(&["calendar", "web_search"]));
}

#[test]
fn ten_tools_are_allowed() {
    let names: BTreeSet<_> = ALLOWED_TOOLS.iter().map(|rule| rule.name).collect();
    assert_eq!(
        names,
        BTreeSet::from([
            "build_panel",
            "calendar",
            "cancel_timer",
            "close_panel",
            "current_time",
            "list_timers",
            "set_timer",
            "show_panel",
            "system_status",
            "web_search",
        ])
    );
}

#[test]
fn only_set_timer_needs_approval() {
    for rule in ALLOWED_TOOLS {
        let expected = if rule.name == "set_timer" {
            ToolAccess::NeedsApproval
        } else {
            ToolAccess::NoApproval
        };
        assert_eq!(rule.access(), expected, "{}", rule.name);
    }
}
