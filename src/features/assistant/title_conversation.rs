//! The run behind titling a past conversation while idle (sessions 04): one
//! bounded model run that reads what Darren said in it and answers with a short
//! title. The answer is untrusted; the caller checks it.

use std::time::Duration;

use rig_agent::prelude::CompletionModel;

use super::AssistantError;
use super::plain_run::{PlainRun, RunLimits, render};

/// The title prompt, as text so it can be read and edited without touching code.
/// `{said}` marks where his words go; they are last but for the answer's cue, so
/// the model server keeps everything before them in its cache.
pub(crate) const TITLE_PROMPT: &str = include_str!("title_conversation.txt");
const SAID_MARKER: &str = "{said}";

/// How long one title may take, from the request to the last word. He may have
/// said 1,500 bytes, about 400 tokens: a few seconds to read at the server's
/// measured speed. The HTTP client's own 30 s limit is the same ceiling.
const TITLE_DEADLINE: Duration = Duration::from_secs(30);
/// Six words, or 60 characters, fit well inside this.
const TITLE_MAX_TOKENS: u64 = 48;
/// A title should be the same for the same words.
const TITLE_TEMPERATURE: f64 = 0.0;
/// Text past this is not read: no title is near it.
const MAX_TITLE_OUTPUT_BYTES: usize = 512;

/// Runs the title prompt against the model server.
pub(crate) struct TitleWriter {
    run: PlainRun,
}

impl TitleWriter {
    pub(crate) fn new<M>(model: M) -> Self
    where
        M: CompletionModel + 'static,
    {
        Self {
            run: PlainRun::new(model, Some(TITLE_TEMPERATURE)),
        }
    }

    /// Asks the model for a title of `said` (Darren's words, nothing else) and
    /// returns its raw answer, empty when it was cut short (see [`PlainRun::ask`],
    /// also for what dropping it does).
    pub(crate) async fn write(&self, said: &str) -> Result<String, AssistantError> {
        let limits = RunLimits {
            deadline: TITLE_DEADLINE,
            max_tokens: TITLE_MAX_TOKENS,
            max_output_bytes: MAX_TITLE_OUTPUT_BYTES,
        };
        self.run.ask(render_prompt(said), limits).await
    }
}

fn render_prompt(said: &str) -> String {
    render(TITLE_PROMPT, SAID_MARKER, said)
}

#[cfg(test)]
#[path = "../../../tests/unit/features/assistant/title_conversation_tests.rs"]
mod tests;
