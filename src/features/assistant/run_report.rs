use super::error::AssistantError;
use crate::storage::SourceId;
use rig_agent::agent::PromptResponse;
use rig_core::completion::Usage;
use std::time::Duration;

#[derive(Debug, PartialEq)]
pub(crate) struct RunReport {
    pub(crate) outcome: RunOutcome,
    pub(crate) elapsed: Duration,
    /// Whether observer hooks could read and finalize their shared state.
    /// Poisoned state is discarded and reported as unavailable.
    pub(crate) observations_available: bool,
    pub(crate) model_stages: Vec<ModelStage>,
    pub(crate) tool_stages: Vec<ToolStage>,
    /// The memory search nobody asked for; `None` when the run made none. The
    /// session adds it: the run itself does not search.
    pub(crate) look_back: Option<LookBackReport>,
}

/// What a look back nobody asked for came to (memory-quality 13). It holds ids
/// and numbers, never a memory's text.
#[derive(Debug, PartialEq)]
pub(crate) enum LookBackReport {
    /// The prompt is not one to look back on: the weather, or no word to look for.
    NotSearched,
    /// The run went without.
    GaveUp { why: GaveUp, elapsed: Duration },
    Searched {
        elapsed: Duration,
        /// How many memories the run was sent.
        brought_up: usize,
        /// The bar the candidates were held to.
        cosine_with_words: f32,
        cosine_alone: Option<f32>,
        /// The nearest that could have been sent, nearest first.
        candidates: Vec<LookBackCandidate>,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GaveUp {
    /// The embedder, or the search after it, did not answer in time.
    NoAnswer,
    Embedder,
    Storage,
}

#[derive(Debug, PartialEq)]
pub(crate) struct LookBackCandidate {
    pub(crate) source: SourceId,
    pub(crate) cosine: f32,
    /// Whether it holds every subject word of the prompt.
    pub(crate) has_all_words: bool,
    pub(crate) is_strong: bool,
}

#[derive(Debug)]
pub(crate) struct AssistantRun {
    pub(crate) response: PromptResponse,
    pub(crate) report: RunReport,
}

#[derive(Debug)]
pub(crate) struct AssistantRunError {
    pub(crate) error: AssistantError,
    pub(crate) report: RunReport,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CallUsage {
    Unavailable,
    Normalized(Usage),
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ModelStage {
    pub(crate) turn: usize,
    /// True when Rig delivered the matching `ModelTurnFinished` event. This
    /// records a completed model call even if Jarvis policy later rejects it.
    pub(crate) completed: bool,
    /// Host-side elapsed time from this observer's completion-call hook to
    /// `ModelTurnFinished`. This includes Rig request preparation and model
    /// dispatch, so it is not provider-only latency.
    pub(crate) elapsed: Option<Duration>,
    /// Host-side time from this turn's completion-call hook to its first
    /// streamed text delta. `None` when no text streamed in this turn (for
    /// example a tool-call or reasoning-only turn); never zero or an estimate.
    pub(crate) first_text: Option<Duration>,
    pub(crate) usage: CallUsage,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum RunOutcome {
    Success,
    TimedOut,
    InvalidResponse,
    PromptFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToolStageOutcome {
    Incomplete,
    Success,
    Error,
    Refused,
    Skipped,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ToolStage {
    pub(crate) turn: usize,
    pub(crate) internal_call_id: String,
    pub(crate) name: String,
    pub(crate) outcome: ToolStageOutcome,
    /// Host-side elapsed time from this observer's pre-tool hook to Rig's
    /// result hook, including dispatch and tool execution.
    pub(crate) elapsed: Option<Duration>,
}

impl RunReport {
    pub(crate) fn observed(
        outcome: RunOutcome,
        elapsed: Duration,
        model_stages: Vec<ModelStage>,
        tool_stages: Vec<ToolStage>,
    ) -> Self {
        Self {
            outcome,
            elapsed,
            observations_available: true,
            model_stages,
            tool_stages,
            look_back: None,
        }
    }

    pub(crate) fn unavailable(outcome: RunOutcome, elapsed: Duration) -> Self {
        Self {
            outcome,
            elapsed,
            observations_available: false,
            model_stages: Vec::new(),
            tool_stages: Vec::new(),
            look_back: None,
        }
    }
}

pub(crate) fn classify_usage(usage: Usage) -> CallUsage {
    if usage.has_values() {
        CallUsage::Normalized(usage)
    } else {
        CallUsage::Unavailable
    }
}

impl std::fmt::Display for AssistantRunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.error)
    }
}

impl std::error::Error for AssistantRunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}
