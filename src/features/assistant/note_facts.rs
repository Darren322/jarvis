//! The extraction run behind noting facts while idle (fast-memory 05): one bounded
//! model run that reads something Darren said and answers with the facts in it, as
//! text for the caller to parse. The answer is untrusted; nothing here stores it.
//!
//! The request is the fixed prompt in `note_facts.txt` with the turn's text at its
//! very end, so everything before that text is identical on every run and the model
//! server keeps it in its cache.

use std::time::Duration;

use rig_agent::prelude::CompletionModel;

use super::AssistantError;
use super::plain_run::{PlainRun, RunLimits, render};

/// The extraction prompt, as text so it can be read and edited without touching
/// code. `{said}` marks where the turn's text goes.
pub(crate) const NOTE_FACTS_PROMPT: &str = include_str!("note_facts.txt");
const SAID_MARKER: &str = "{said}";

/// How long one extraction may take, from the request to the last word. Reading the
/// prompt (about 250 tokens, cached after the first run) and writing a few short
/// lines is a few seconds at the model server's measured speed; the HTTP client's
/// own 30 s limit is the same ceiling.
const NOTE_FACTS_DEADLINE: Duration = Duration::from_secs(30);
/// Five short facts fit well inside this; a model that rambles is cut off here.
const NOTE_FACTS_MAX_TOKENS: u64 = 160;
/// An extraction should give the same answer for the same words.
const NOTE_FACTS_TEMPERATURE: f64 = 0.0;
/// Text past this is not read: the run's answer is a handful of short lines.
const MAX_NOTE_FACTS_OUTPUT_BYTES: usize = 2_048;

/// Runs the extraction prompt against the model server.
pub(crate) struct FactExtractor {
    run: PlainRun,
}

impl FactExtractor {
    pub(crate) fn new<M>(model: M) -> Self
    where
        M: CompletionModel + 'static,
    {
        Self {
            run: PlainRun::new(model, Some(NOTE_FACTS_TEMPERATURE)),
        }
    }

    /// Asks the model for the facts in `said` (Darren's words, nothing else) and
    /// returns its raw answer, empty when it was cut short (see [`PlainRun::ask`],
    /// also for what dropping it does).
    pub(crate) async fn extract(&self, said: &str) -> Result<String, AssistantError> {
        let limits = RunLimits {
            deadline: NOTE_FACTS_DEADLINE,
            max_tokens: NOTE_FACTS_MAX_TOKENS,
            max_output_bytes: MAX_NOTE_FACTS_OUTPUT_BYTES,
        };
        self.run.ask(render_prompt(said), limits).await
    }
}

fn render_prompt(said: &str) -> String {
    render(NOTE_FACTS_PROMPT, SAID_MARKER, said)
}

#[cfg(test)]
#[path = "../../../tests/unit/features/assistant/note_facts_tests.rs"]
mod tests;
