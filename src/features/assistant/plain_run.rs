//! One bounded model run for Jarvis's own idle chores (noting facts, titling a
//! conversation): a request in, text out.
//!
//! It is its own agent, not a second use of the conversation's: no tools are
//! registered (so the request lists none and the model cannot call one), the
//! policy hook that offers tools is not attached, and the system prompt, the facts
//! list and the conversation are not sent.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use futures_util::StreamExt;
use rig_agent::{
    Agent, AgentBuilder,
    agent::{
        MultiTurnStreamItem,
        hook::{AgentHook, HookContext, ModelTurnAction, ModelTurnFinished},
    },
    prelude::CompletionModel,
    streaming::StreamedAssistantContent,
};
use rig_core::completion::FinishReason;

use super::AssistantError;
use super::server_slot::ServerSlot;

/// How much one chore may take and give back.
#[derive(Clone, Copy)]
pub(super) struct RunLimits {
    /// From the request to the last word.
    pub(super) deadline: Duration,
    /// A model that rambles is cut off here.
    pub(super) max_tokens: u64,
    /// Text past this is not read.
    pub(super) max_output_bytes: usize,
}

/// An agent with no tools and no system prompt of its own: the prompt is the
/// request.
pub(super) struct PlainRun {
    agent: Agent,
}

impl PlainRun {
    /// For the model at home, out of the way of the conversation.
    pub(super) fn at_home<M>(model: M, temperature: f64) -> Self
    where
        M: CompletionModel + 'static,
    {
        Self {
            agent: AgentBuilder::new(model)
                .temperature(temperature)
                .additional_params(ServerSlot::Side.params())
                .build(),
        }
    }

    /// For a cloud model, with nothing set: every host must honour what is sent.
    pub(super) fn in_the_cloud<M>(model: M) -> Self
    where
        M: CompletionModel + 'static,
    {
        Self {
            agent: AgentBuilder::new(model).build(),
        }
    }

    /// Sends `request` and returns the raw answer. An answer that runs past the
    /// byte limit, or that the provider reports as cut short (token limit,
    /// filter), returns no text at all: a cut-off last line could be wrong.
    ///
    /// The deadline covers the model only. Safe to drop at any `.await`: nothing is
    /// stored or held, and dropping the stream stops Jarvis waiting for the server.
    pub(super) async fn ask(
        &self,
        request: String,
        limits: RunLimits,
    ) -> Result<String, AssistantError> {
        let cut_off = CutOffSpy::default();
        let runner = self
            .agent
            .runner(request)
            .add_hook(cut_off.clone())
            .max_turns(1)
            .tool_concurrency(1)
            .max_tokens(limits.max_tokens)
            .max_invalid_tool_call_retries(0)
            .without_memory();
        let read = async {
            let mut stream = runner.stream().await;
            let mut text = String::new();
            let mut finished = false;
            while let Some(item) = stream.next().await {
                match item.map_err(AssistantError::Stream)? {
                    MultiTurnStreamItem::StreamAssistantItem(StreamedAssistantContent::Text(
                        delta,
                    )) => {
                        text.push_str(&delta.text);
                        if text.len() > limits.max_output_bytes {
                            return Ok(String::new());
                        }
                    }
                    MultiTurnStreamItem::FinalResponse(_) => finished = true,
                    // Reasoning, usage and metadata are not part of the answer.
                    _ => {}
                }
            }
            if finished {
                Ok(text)
            } else {
                Err(AssistantError::MissingFinalResponse)
            }
        };
        let text = match tokio::time::timeout(limits.deadline, read).await {
            Ok(result) => result?,
            Err(_) => return Err(AssistantError::RunTimeout),
        };
        Ok(if cut_off.was_cut_off() {
            String::new()
        } else {
            text
        })
    }
}

/// `prompt` with `value` where `marker` is. A prompt file without the marker still
/// ends with the value, so an edit cannot make a run panic.
pub(super) fn render(prompt: &str, marker: &str, value: &str) -> String {
    match prompt.split_once(marker) {
        Some((head, tail)) => format!("{head}{value}{tail}"),
        None => format!("{prompt}\n{value}"),
    }
}

/// Records whether the provider said it stopped for any reason but finishing.
#[derive(Clone, Default)]
struct CutOffSpy(Arc<AtomicBool>);

impl CutOffSpy {
    fn was_cut_off(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl AgentHook for CutOffSpy {
    async fn on_model_turn_finished(
        &self,
        _ctx: &HookContext,
        event: ModelTurnFinished<'_>,
    ) -> ModelTurnAction {
        // No reason at all is common on OpenAI-compatible servers and is not a cut.
        if event
            .finish_reason
            .is_some_and(|reason| !matches!(reason, FinishReason::Stop))
        {
            self.0.store(true, Ordering::Release);
        }
        ModelTurnAction::Continue
    }
}
