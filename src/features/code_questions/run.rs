//! One code question: its own agent, with its own limits, built for this question
//! alone. The request holds the instructions, the question as it was said and the
//! two tools. No history, fact, memory, time or tool of the assistant: none is in
//! reach here.

use std::{sync::Arc, time::Duration};

use futures_util::StreamExt;
use rig_agent::{
    AgentBuilder,
    agent::{
        CompletionCallAction, CompletionCallEvent, MultiTurnStreamItem,
        hook::{AgentHook, HookContext, ModelTurnAction, ModelTurnFinished},
    },
    prelude::CompletionModel,
};
use rig_core::completion::FinishReason;

use super::{
    error::CodeQuestionError,
    record::RunRecord,
    repo::PublishedRepo,
    tools::{ReadCode, SearchCode},
};

/// The system prompt of a code question, as text so it can be read and edited.
pub(super) const INSTRUCTIONS: &str = include_str!("instructions.txt");

/// How long one question may take, git and the cloud together (S8).
const RUN_DEADLINE: Duration = Duration::from_secs(60);
/// The most requests one question may make (S8).
const MAX_MODEL_TURNS: usize = 10;
/// The most tokens one reply may have. A reasoning model spends some of them
/// before it writes a word, so this is well above three sentences.
const MAX_REPLY_TOKENS: u64 = 2_048;
/// The most of an answer that is kept. Three sentences are a few hundred bytes,
/// and the conversation has room for little more than this.
pub(super) const MAX_ANSWER_BYTES: usize = 2_048;

/// Asks `model` the question and returns its spoken answer. Safe to drop at any
/// `.await`: nothing is stored, and a running `git` is killed with it.
pub(super) async fn answer<M>(
    model: M,
    repo: &PublishedRepo,
    question: &str,
    record: &RunRecord,
) -> Result<String, CodeQuestionError>
where
    M: CompletionModel + 'static,
{
    let run = async {
        let snapshot = repo
            .published()
            .await
            .map_err(CodeQuestionError::PublishedCode)?;
        record.published(&snapshot.short_commit, &snapshot.date);
        let snapshot = Arc::new(snapshot);
        let agent = AgentBuilder::new(model)
            .preamble(INSTRUCTIONS)
            .tool(SearchCode {
                snapshot: Arc::clone(&snapshot),
                record: record.clone(),
            })
            .tool(ReadCode {
                snapshot,
                record: record.clone(),
            })
            .build();
        let mut stream = agent
            .runner(question)
            .add_hook(Watch(record.clone()))
            .max_turns(MAX_MODEL_TURNS)
            .tool_concurrency(1)
            .max_tokens(MAX_REPLY_TOKENS)
            .max_invalid_tool_call_retries(0)
            .without_memory()
            .stream()
            .await;
        // Only the last reply is the answer: what a model says between its tool
        // calls, and its reasoning, are not shown or kept.
        let mut last = None;
        while let Some(item) = stream.next().await {
            if let MultiTurnStreamItem::FinalResponse(response) =
                item.map_err(CodeQuestionError::from_streaming)?
            {
                last = Some(response);
            }
        }
        spoken_text(&last.ok_or(CodeQuestionError::NoAnswer)?.output)
    };
    match tokio::time::timeout(RUN_DEADLINE, run).await {
        Ok(result) => result,
        Err(_) => Err(CodeQuestionError::TooSlow),
    }
}

/// The answer as it may be printed and spoken: the cloud's text is untrusted, so
/// it cannot steer the terminal, and it is bounded.
fn spoken_text(output: &str) -> Result<String, CodeQuestionError> {
    let text: String = output
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    let text = text.trim();
    if text.is_empty() {
        return Err(CodeQuestionError::NoAnswer);
    }
    if text.len() <= MAX_ANSWER_BYTES {
        return Ok(text.to_owned());
    }
    let mut end = MAX_ANSWER_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    Ok(text[..end].trim_end().to_owned())
}

/// Counts the requests and their tokens, and stops a reply the provider cut off.
struct Watch(RunRecord);

impl AgentHook for Watch {
    async fn on_completion_call(
        &self,
        _ctx: &HookContext,
        _event: CompletionCallEvent<'_>,
    ) -> CompletionCallAction {
        self.0.step();
        CompletionCallAction::continue_run()
    }

    async fn on_model_turn_finished(
        &self,
        _ctx: &HookContext,
        event: ModelTurnFinished<'_>,
    ) -> ModelTurnAction {
        self.0.usage(event.usage);
        // No reason at all is common and is not a cut.
        match event.finish_reason {
            None | Some(FinishReason::Stop | FinishReason::ToolCalls) => ModelTurnAction::Continue,
            Some(FinishReason::Length | FinishReason::ContentFilter | FinishReason::Other(_)) => {
                ModelTurnAction::stop("the reply was cut off")
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/code_questions/run_tests.rs"]
mod tests;
