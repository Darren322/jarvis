use crate::features::assistant::ToolUse;
use crate::features::assistant::policy::{PolicyTurn, validate_turn};
use crate::tools::{
    OptionalTools,
    calendar::{CalendarFirst, CalendarTool},
    offered_tools,
};
use rig_agent::agent::{
    CompletionCallAction, InvalidToolCallAction, ModelTurnAction, RequestPatch, ToolResultAction,
    ToolResultEvent, hook::AgentHook,
};
use rig_agent::tool::Tool;
use rig_core::message::{Message, ToolChoice};

pub(super) struct JarvisPolicyHook {
    pub(super) tools: ToolUse,
    /// Which of the optional tools the agent has.
    pub(super) optional: OptionalTools,
    /// Set when the prompt carries the screen note: the prompt as the second
    /// request sends it instead, and its place in that request's history. The
    /// run may have closed or replaced the Panel by then.
    pub(super) later_prompt: Option<(usize, Message)>,
    /// Set in a run that asks the calendar first (memory-quality 16).
    pub(super) calendar_first: Option<CalendarFirst>,
}

impl AgentHook for JarvisPolicyHook {
    // BEFORE LLM request:
    // control what this request is allowed to access

    fn on_completion_call(
        &self,
        ctx: &rig_agent::prelude::HookContext,
        event: rig_agent::agent::CompletionCallEvent<'_>,
    ) -> impl Future<Output = rig_agent::agent::CompletionCallAction>
    + rig_core::wasm_compat::WasmCompatSend {
        let turn = ctx.turn();

        let action = match turn {
            // A run that may call no tool keeps the list too, for the same cache
            // reason as the second request below (timers D20).
            1 => {
                let choice = match self.tools {
                    ToolUse::Offered | ToolUse::Remark => ToolChoice::Auto,
                    ToolUse::Required | ToolUse::Search => ToolChoice::Required,
                    ToolUse::Forbidden => ToolChoice::None,
                };
                let patch = RequestPatch::new()
                    .active_tools(offered_tools(self.optional))
                    .tool_choice(choice);
                CompletionCallAction::patch(patch)
            }

            // The second request still lists the tools, so its prompt starts
            // exactly like the first one and the server reuses its cache
            // (fast-memory 10: without the list, every tool run re-read the whole
            // conversation, about 10 s). `ToolChoice::None` is what forbids a call.
            2 => {
                let mut patch = RequestPatch::new()
                    .active_tools(offered_tools(self.optional))
                    .tool_choice(ToolChoice::None);
                if let Some((at, prompt)) = &self.later_prompt {
                    let mut history = event.history.to_vec();
                    if let Some(asked) = history.get_mut(*at) {
                        asked.clone_from(prompt);
                    }
                    // For this request only; the run keeps what it has.
                    patch = patch.history(history);
                }
                CompletionCallAction::patch(patch)
            }

            _ => CompletionCallAction::Stop(
                "Jarvis policy only supports two model turns".to_string(),
            ),
        };

        async move { action }
    }
    async fn on_model_turn_finished(
        &self,
        _ctx: &rig_agent::prelude::HookContext,
        event: rig_agent::agent::ModelTurnFinished<'_>,
    ) -> rig_agent::agent::ModelTurnAction {
        let policy_turn = match (event.turn, self.tools) {
            (1, ToolUse::Offered | ToolUse::Remark | ToolUse::Required | ToolUse::Search) => {
                PolicyTurn::Initial
            }
            (1, ToolUse::Forbidden) => PolicyTurn::ToolsForbidden,
            (2, _) => PolicyTurn::AfterTool,
            _ => return ModelTurnAction::stop("Unexpected model turn"),
        };

        match validate_turn(policy_turn, event.content, event.finish_reason) {
            Ok(()) => ModelTurnAction::Continue,
            Err(reason) => ModelTurnAction::stop(format!("Jarvis policy: {reason:?}")),
        }
    }

    /// A forced call cannot name its tool. When the model picked another than
    /// `calendar`, what Darren said goes with that tool's result, as nothing
    /// else would give it to the model.
    async fn on_tool_result(
        &self,
        _ctx: &rig_agent::prelude::HookContext,
        event: ToolResultEvent<'_>,
    ) -> ToolResultAction {
        match &self.calendar_first {
            Some(first) if event.tool_name != CalendarTool::NAME => {
                ToolResultAction::rewrite(format!(
                    "{}\n{}",
                    event.presentation.render(),
                    first.beside_another_tool()
                ))
            }
            Some(_) | None => ToolResultAction::Keep,
        }
    }

    async fn on_invalid_tool_call(
        &self,
        _ctx: &rig_agent::prelude::HookContext,
        _event: &rig_agent::agent::InvalidToolCallContext,
    ) -> Option<rig_agent::agent::InvalidToolCallAction> {
        Some(InvalidToolCallAction::Stop {
            reason: "Invalid tool call rejected by Jarvis policy".to_string(),
        })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/assistant/policy_hook_tests.rs"]
mod tests;
