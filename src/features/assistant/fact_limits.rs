//! The two runs behind a limit note (memory-quality 18): the model at home says
//! whether a fact limits the user, and a cloud model what that means in daily life.
//! Both answers are untrusted; the caller checks them.

use std::time::Duration;

use rig_agent::prelude::CompletionModel;

use super::AssistantError;
use super::plain_run::{PlainRun, RunLimits, render};

const SORT_PROMPT: &str = include_str!("sort_fact.txt");
const EXPLAIN_PROMPT: &str = include_str!("explain_limit.txt");
const FACT_MARKER: &str = "{fact}";

/// One word, about 150 tokens read.
const SORT_LIMITS: RunLimits = RunLimits {
    deadline: Duration::from_secs(20),
    max_tokens: 5,
    max_output_bytes: 32,
};
/// Two lines came within 7 s on 2026-12-31. The tokens leave room for a model that
/// thinks first.
const EXPLAIN_LIMITS: RunLimits = RunLimits {
    deadline: Duration::from_secs(45),
    max_tokens: 900,
    max_output_bytes: 2_048,
};

/// Asks the model at home whether a fact limits the user.
pub(crate) struct FactSorter {
    run: PlainRun,
}

impl FactSorter {
    pub(crate) fn new<M: CompletionModel + 'static>(model: M) -> Self {
        Self {
            run: PlainRun::new(model, Some(0.0)),
        }
    }

    pub(crate) async fn is_a_limit(&self, fact: &str) -> Result<bool, AssistantError> {
        let request = render(SORT_PROMPT, FACT_MARKER, fact);
        let answer = self.run.ask(request, SORT_LIMITS).await?;
        Ok(matches!(answer.trim(), "FOOD" | "BODY"))
    }
}

/// Asks a cloud model what a limit means. Whoever calls it has checked that the
/// fact may leave the house.
pub(crate) struct LimitExplainer {
    run: PlainRun,
}

impl LimitExplainer {
    pub(crate) fn new<M: CompletionModel + 'static>(model: M) -> Self {
        Self {
            // Every host must honour every setting sent, and some take none.
            run: PlainRun::new(model, None),
        }
    }

    pub(crate) async fn explain(&self, fact: &str) -> Result<String, AssistantError> {
        let request = render(EXPLAIN_PROMPT, FACT_MARKER, fact);
        self.run.ask(request, EXPLAIN_LIMITS).await
    }
}
