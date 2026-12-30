//! What one code question sent, so Darren can see it: shown under the answer,
//! and after a failure or a stop.

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use rig_core::completion::Usage;

use crate::storage::{CodeRunReport, CodeRunTokens};

/// Shared by the run and whoever waits for it, so it survives a run that is
/// dropped half way.
#[derive(Clone)]
pub(crate) struct RunRecord(Arc<Mutex<Entries>>);

#[derive(Default)]
struct Entries {
    model: String,
    /// The short commit and date of the code that was read.
    published: Option<(String, String)>,
    /// Requests made.
    steps: usize,
    /// Requests whose token counts the provider reported.
    counted: usize,
    input_tokens: u64,
    output_tokens: u64,
    read: BTreeSet<String>,
    matched: BTreeSet<String>,
}

impl Entries {
    /// `None` unless every request was counted: a sum that misses one would read
    /// as the whole cost.
    fn tokens(&self) -> Option<CodeRunTokens> {
        (self.steps > 0 && self.counted == self.steps).then_some(CodeRunTokens {
            input: self.input_tokens,
            output: self.output_tokens,
        })
    }
}

impl RunRecord {
    pub(super) fn new(model: &str) -> Self {
        Self(Arc::new(Mutex::new(Entries {
            model: model.to_owned(),
            ..Entries::default()
        })))
    }

    fn entries(&self) -> MutexGuard<'_, Entries> {
        // A poisoned record still holds what was sent, which is what matters.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn published(&self, short_commit: &str, date: &str) {
        self.entries().published = Some((short_commit.to_owned(), date.to_owned()));
    }

    pub(super) fn step(&self) {
        self.entries().steps += 1;
    }

    /// The counts of one request. All zero means the provider reported none.
    pub(super) fn usage(&self, usage: Usage) {
        if usage.input_tokens == 0 && usage.output_tokens == 0 {
            return;
        }
        let mut entries = self.entries();
        entries.counted += 1;
        entries.input_tokens = entries.input_tokens.saturating_add(usage.input_tokens);
        entries.output_tokens = entries.output_tokens.saturating_add(usage.output_tokens);
    }

    pub(super) fn read_file(&self, path: &str) {
        self.entries().read.insert(path.to_owned());
    }

    pub(super) fn matched_file(&self, path: &str) {
        self.entries().matched.insert(path.to_owned());
    }

    /// What is kept of the question, which took `elapsed`.
    pub(crate) fn report(&self, elapsed: Duration) -> CodeRunReport {
        let entries = self.entries();
        CodeRunReport {
            model: entries.model.clone(),
            requests: u64::try_from(entries.steps).unwrap_or(u64::MAX),
            tokens: entries.tokens(),
            files: entries.read.iter().cloned().collect(),
            elapsed,
        }
    }

    /// Whether any request was made.
    pub(crate) fn sent_anything(&self) -> bool {
        self.entries().steps > 0
    }

    /// One line: the model, the steps, the tokens, the revision and the files.
    pub(crate) fn summary(&self) -> String {
        let entries = self.entries();
        let steps = match entries.steps {
            1 => "1 step".to_owned(),
            steps => format!("{steps} steps"),
        };
        let tokens = match entries.tokens() {
            Some(tokens) => format!("{} tokens in and {} out", tokens.input, tokens.output),
            None => "tokens unavailable".to_owned(),
        };
        let published = match &entries.published {
            Some((commit, date)) => format!("published code {commit} of {date}"),
            None => "published code not read".to_owned(),
        };
        let mut summary = format!("{}: {steps}, {tokens}, {published}.", entries.model);
        summary.push_str(&format!(" Files read: {}.", listed(&entries.read)));
        if !entries.matched.is_empty() {
            summary.push_str(&format!(" Lines found in: {}.", listed(&entries.matched)));
        }
        summary
    }
}

fn listed(paths: &BTreeSet<String>) -> String {
    if paths.is_empty() {
        return "none".to_owned();
    }
    // A file name is data too: it must not move the cursor or start a line.
    paths
        .iter()
        .map(|path| path.replace(char::is_control, "?"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
#[path = "../../../tests/unit/features/code_questions/record_tests.rs"]
mod tests;
