pub mod build_panel;
pub mod calendar;
pub mod close_panel;
pub mod current_time;
pub mod show_panel;
pub mod system_status;
pub mod system_status_tool;
pub mod timers;
pub mod web_search;

use rig_agent::{
    agent::{AgentBuilder, NoToolConfig, WithBuilderTools},
    tool::Tool,
};
use rig_core::serde_json::{self, Value};
use serde::de::DeserializeOwned;
use tokio::sync::watch;

use crate::clients::web_search::WebSearch;
use crate::features::{
    event_warnings::LastRead, internet::InternetHandle, panel::PanelHandle,
    stats::machine::SystemMachine, timers::TimersHandle,
};
use build_panel::BuildPanelTool;
use calendar::{CalendarAccess, CalendarTool};
use close_panel::ClosePanelTool;
use current_time::CurrentTimeTool;
use show_panel::ShowPanelTool;
use system_status_tool::{AnswerReports, SystemStatusTool};
use timers::{cancel_timer::CancelTimerTool, list_timers::ListTimersTool, set_timer::SetTimerTool};
use web_search::{ABOUT_SEARCH, WebSearchTool};

/// Whether a tool needs the user's approval before what it proposes takes effect
/// (timers D5). The approval is the interface's: a tool never asks, and the
/// model never grants it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ToolAccess {
    /// Reads, displays, or acts in a way the user asked for in the same breath.
    NoApproval,
    /// Only proposes: the user must say yes (or tap) before anything happens.
    NeedsApproval,
}

/// Policy metadata for one tool the model may call.
///
/// Registering a tool with Rig makes it executable; listing it in
/// [`ALLOWED_TOOLS`] makes Jarvis's policy offer and accept it. A registered
/// tool that is missing from this list is rejected, so the default is deny.
pub(crate) struct ToolRule {
    pub(crate) name: &'static str,
    accepts_arguments: fn(&Value) -> bool,
    access: ToolAccess,
}

impl ToolRule {
    /// Accepts exactly the JSON objects that deserialize into the tool's own
    /// typed `Args`, so each tool owns its argument contract.
    pub(crate) const fn for_tool<T>() -> Self
    where
        T: Tool,
        T::Args: DeserializeOwned,
    {
        Self {
            name: T::NAME,
            accepts_arguments: accepts_arguments::<T>,
            access: ToolAccess::NoApproval,
        }
    }

    /// Marks the tool as one that only proposes, until the user approves.
    pub(crate) const fn needing_approval(mut self) -> Self {
        self.access = ToolAccess::NeedsApproval;
        self
    }

    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "timers 06 asks it before a confirmation")
    )]
    pub(crate) fn access(&self) -> ToolAccess {
        self.access
    }

    pub(crate) fn accepts_arguments(&self, arguments: &Value) -> bool {
        (self.accepts_arguments)(arguments)
    }
}

fn accepts_arguments<T>(arguments: &Value) -> bool
where
    T: Tool,
    T::Args: DeserializeOwned,
{
    arguments.is_object() && serde_json::from_value::<T::Args>(arguments.clone()).is_ok()
}

// Adding a tool: write it in its own file, then add it to BOTH `register` and
// `ALLOWED_TOOLS` below. `registered_tools_match_the_allowed_list` fails if
// the two lists drift apart.

/// Registers every Jarvis tool that is always there, making it executable.
pub(crate) fn register(
    builder: AgentBuilder<NoToolConfig>,
    panels: PanelHandle,
    timers: TimersHandle,
    answer_reports: AnswerReports,
) -> AgentBuilder<WithBuilderTools> {
    builder
        .tool(SystemStatusTool::new(answer_reports))
        .tool(ShowPanelTool::new(panels.clone()))
        .tool(ClosePanelTool::new(panels.clone()))
        .tool(CurrentTimeTool)
        .tool(BuildPanelTool::new(panels))
        .tool(SetTimerTool::new(timers.clone()))
        .tool(CancelTimerTool::new(timers.clone()))
        .tool(ListTimersTool::new(timers))
}

/// Adds the `calendar` tool, only when a Calendar login is configured. It goes
/// last, so the tools before it start the prompt as they do without it.
/// `last_read` is what it answers from when Google cannot be reached.
pub(crate) fn register_calendar(
    builder: AgentBuilder<WithBuilderTools>,
    access: CalendarAccess,
    panels: PanelHandle,
    last_read: watch::Receiver<Option<LastRead>>,
) -> AgentBuilder<WithBuilderTools> {
    builder.tool(CalendarTool::new(access, panels, last_read))
}

/// Adds the `web_search` tool, only when a search server is configured. It goes
/// after `calendar`, so the tools before it start the prompt as they do without it.
pub(crate) fn register_web_search(
    builder: AgentBuilder<WithBuilderTools>,
    search: WebSearch,
    panels: PanelHandle,
    internet: InternetHandle,
) -> AgentBuilder<WithBuilderTools> {
    builder
        .append_preamble(ABOUT_SEARCH)
        .tool(WebSearchTool::new(search, panels, internet))
}

/// Which of the tools that are not always there are registered.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct OptionalTools {
    pub(crate) calendar: bool,
    pub(crate) web_search: bool,
}

/// Every tool the policy offers to the model and accepts calls for. `calendar`
/// and `web_search` are offered only when they are registered.
pub(crate) const ALLOWED_TOOLS: &[ToolRule] = &[
    ToolRule::for_tool::<SystemStatusTool<SystemMachine>>(),
    ToolRule::for_tool::<ShowPanelTool>(),
    ToolRule::for_tool::<ClosePanelTool>(),
    ToolRule::for_tool::<CurrentTimeTool>(),
    ToolRule::for_tool::<BuildPanelTool>(),
    ToolRule::for_tool::<SetTimerTool>().needing_approval(),
    ToolRule::for_tool::<CancelTimerTool>(),
    ToolRule::for_tool::<ListTimersTool>(),
    ToolRule::for_tool::<CalendarTool>(),
    ToolRule::for_tool::<WebSearchTool>(),
];

/// The names a request offers. Rig refuses a whole request that names a tool it
/// does not have, so an optional tool is left out unless it is registered.
pub(crate) fn offered_tools(optional: OptionalTools) -> impl Iterator<Item = &'static str> {
    ALLOWED_TOOLS
        .iter()
        .map(|rule| rule.name)
        .filter(move |name| match *name {
            CalendarTool::NAME => optional.calendar,
            WebSearchTool::NAME => optional.web_search,
            _ => true,
        })
}

pub(crate) fn allowed_tool(name: &str) -> Option<&'static ToolRule> {
    ALLOWED_TOOLS.iter().find(|rule| rule.name == name)
}

#[cfg(test)]
#[path = "../../tests/unit/tools/tools_tests.rs"]
mod tests;
