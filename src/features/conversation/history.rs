use std::collections::VecDeque;

use rig_core::message::Message;

use crate::features::memory::{MAX_CONTEXT_DOCUMENTS, facts_message, new_facts_message};
use crate::storage::{EarlierExchange, Fact, MAX_RECALLED_SOURCES, SourceId};

/// The most exchanges the history holds. One more starts a trim.
const MAX_EXCHANGES: usize = 20;
/// The exchanges a trim leaves. Cutting back this far, instead of dropping one
/// exchange a turn, keeps the start of the conversation unchanged for the next
/// `MAX_EXCHANGES - TRIMMED_EXCHANGES` turns, so the model's prompt cache holds.
const TRIMMED_EXCHANGES: usize = 10;
/// The most serialized history the model's context has room for (see fast-memory
/// ticket 08 for the budget). One byte more starts a trim.
const MAX_HISTORY_BYTES: usize = 6 * 1024;
/// A trim also drops the oldest exchanges until the history is no larger than
/// this, so a run of long answers does not trim on every turn.
const TRIMMED_HISTORY_BYTES: usize = MAX_HISTORY_BYTES / 2;
/// The most sources the history may hold for a run to look back unasked. A turn
/// may depend on [`MAX_RECALLED_SOURCES`], past which it is refused and the history
/// cleared: what a look back adds, and a full history of turns after it, must fit.
const MAX_SOURCES_TO_LOOK_BACK: usize =
    MAX_RECALLED_SOURCES - MAX_EXCHANGES - MAX_CONTEXT_DOCUMENTS;

const MISSING_MESSAGES_WARNING: &str =
    "Recent conversation context was cleared because Rig did not return message history.";
const OVERSIZED_BATCH_WARNING: &str = "Recent conversation context was cleared because the latest exchange exceeded the 6 KiB history limit.";
const HISTORY_SERIALIZATION_WARNING: &str =
    "Recent conversation context was cleared because its messages could not be serialized.";
// LEARNING: `VecDeque<HistoryBatch>` resembles Java's `ArrayDeque<HistoryBatch>`: each inner
// collection owns one complete exchange, while the outer queue can discard its oldest exchange.
// Rust's queue owns Message values, not Java-style shared object references.
#[derive(Default)]
pub(super) struct History {
    /// The facts every request begins with. `None` until they are first told: the
    /// next [`History::tell_facts`] puts all there are here.
    first_facts: Option<Vec<Fact>>,
    batches: VecDeque<HistoryBatch>,
}

// A whole native Rig message batch stays together with the trusted source
// dependencies that informed it, so forget can evict complete exchanges.
struct HistoryBatch {
    messages: Vec<Message>,
    source_ids: Vec<SourceId>,
    /// The answer must not become a memory, so neither may a later one that
    /// repeats it: its turn read the calendar, or a cloud model gave it.
    not_to_recall: bool,
    /// The facts learned after this exchange and before the next one.
    facts_since: Vec<Fact>,
}

/// What recording a successful run did to the stored history.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum Recorded {
    /// The exchange was added and nothing older was dropped.
    Kept,
    /// The exchange was added and the oldest exchanges were dropped, so the next
    /// request no longer starts the way the last one did.
    Trimmed,
    /// Nothing is stored any more; the text says why.
    Cleared(&'static str),
}

impl HistoryBatch {
    /// The exchange as a request holds it, with the facts learned after it.
    fn told(&self) -> Vec<Message> {
        let mut messages = self.messages.clone();
        messages.extend(new_facts_message(&self.facts_since));
        messages
    }
}

impl History {
    /// The history of a conversation gone back to (sessions 03): each exchange as
    /// the prompt and the answer alone, cut by the same rule as a running one. An
    /// exchange too large to keep is left out.
    pub(super) fn resumed(exchanges: &[EarlierExchange]) -> Self {
        let batches = exchanges
            .iter()
            .filter_map(|exchange| {
                let messages = vec![
                    Message::user(exchange.words.as_str()),
                    Message::assistant(exchange.answer.as_str()),
                ];
                let fits =
                    serialized_batch_bytes(&messages).is_ok_and(|bytes| bytes <= MAX_HISTORY_BYTES);
                fits.then(|| HistoryBatch {
                    messages,
                    source_ids: exchange.source.into_iter().collect(),
                    not_to_recall: !exchange.answer_is_a_memory,
                    facts_since: Vec::new(),
                })
            })
            .collect();
        let mut history = Self {
            first_facts: None,
            batches,
        };
        if history.trim_if_full().is_err() {
            history.clear();
        }
        history
    }

    pub(super) fn clear(&mut self) {
        self.first_facts = None;
        self.batches.clear();
    }

    /// Brings what the conversation tells the model up to `facts`, all there are now.
    /// Whether that changed how the next request begins, so that the model server
    /// has to read the conversation again.
    ///
    /// A new fact goes after the last exchange, where it changes nothing before it.
    /// One that is gone must not stay anywhere, so then all of them are told anew at
    /// the start.
    pub(super) fn tell_facts(&mut self, facts: Vec<Fact>) -> bool {
        if let Some(first) = &self.first_facts {
            let told: Vec<&Fact> = first
                .iter()
                .chain(self.batches.iter().flat_map(|batch| &batch.facts_since))
                .collect();
            if told.iter().all(|fact| facts.contains(fact)) {
                let new: Vec<Fact> = facts
                    .iter()
                    .filter(|fact| !told.contains(fact))
                    .cloned()
                    .collect();
                if new.is_empty() {
                    return false;
                }
                if let Some(last) = self.batches.back_mut() {
                    last.facts_since.extend(new);
                    return false;
                }
            }
        }
        self.begin_with(facts);
        true
    }

    fn begin_with(&mut self, facts: Vec<Fact>) {
        self.first_facts = Some(facts);
        for batch in &mut self.batches {
            batch.facts_since.clear();
        }
    }

    /// The message every request begins with, or `None` without facts.
    pub(super) fn first_facts(&self) -> Option<Message> {
        facts_message(self.first_facts.as_deref().unwrap_or_default())
    }

    /// Drops the last whole batch, if `prompt` is what it asked, and says whether it did.
    /// A limit of his may stand before it (`memory::with_limits`).
    pub(super) fn drop_last_if_asked(&mut self, prompt: &str) -> bool {
        let asked_it = self
            .batches
            .back()
            .and_then(|batch| batch.messages.first())
            .and_then(Message::rag_text)
            .is_some_and(|asked| {
                asked
                    .strip_suffix(prompt)
                    .is_some_and(|before| before.is_empty() || before.ends_with(")\n"))
            });
        if asked_it {
            self.batches.pop_back();
        }
        asked_it
    }

    /// Splits the stored messages before the last whole batch: `(earlier, latest)`.
    ///
    /// Facts learned after an exchange go with it. The boundary is a batch boundary, never a message count, because one
    /// exchange can hold a tool call and its result as well as the prompt and
    /// answer. With no stored batch both halves are empty; with one, `earlier`
    /// is empty.
    pub(super) fn split_last_exchange(&self) -> (Vec<Message>, Vec<Message>) {
        // LEARNING: This resembles Java Streams `flatMap` and collection, but `.cloned().collect()`
        // builds an owned `Vec<Message>`.
        // Here `cloned()` copies each Message value rather than a Java-style shared object reference.
        let earlier_count = self.batches.len().saturating_sub(1);
        let earlier = self
            .batches
            .iter()
            .take(earlier_count)
            .flat_map(HistoryBatch::told)
            .collect();
        let latest = self
            .batches
            .back()
            .map(HistoryBatch::told)
            .unwrap_or_default();
        (earlier, latest)
    }

    pub(super) fn source_ids(&self) -> Vec<SourceId> {
        let mut sources = Vec::new();
        for source_id in self.batches.iter().flat_map(|batch| &batch.source_ids) {
            if !sources.contains(source_id) {
                sources.push(*source_id);
            }
        }
        sources
    }

    pub(super) fn has_room_to_look_back(&self) -> bool {
        self.source_ids().len() <= MAX_SOURCES_TO_LOOK_BACK
    }

    /// Whether a stored exchange has an answer that must not be recalled. A later
    /// answer can repeat it (calendar 05).
    pub(super) fn holds_answer_not_to_recall(&self) -> bool {
        self.batches.iter().any(|batch| batch.not_to_recall)
    }

    pub(super) fn record_success(
        &mut self,
        messages: Option<&[Message]>,
        recalled_source_ids: &[SourceId],
        current_source_id: Option<SourceId>,
        not_to_recall: bool,
    ) -> Recorded {
        // LEARNING: `Option<&[Message]>` is an optionally present borrowed slice; Rust makes absence
        // explicit instead of using null.
        // `let Some(..) else` handles absence early. The batch is copied only when the session will
        // own it.
        let Some(messages) = messages else {
            self.clear();
            return Recorded::Cleared(MISSING_MESSAGES_WARNING);
        };

        // LEARNING: `Result` carries a byte count or serialization error. This match guard checks the
        // cap only when serialization returned a byte count.
        match serialized_batch_bytes(messages) {
            Ok(bytes) if bytes <= MAX_HISTORY_BYTES => {}
            Ok(_) => {
                self.clear();
                return Recorded::Cleared(OVERSIZED_BATCH_WARNING);
            }
            Err(_) => {
                self.clear();
                return Recorded::Cleared(HISTORY_SERIALIZATION_WARNING);
            }
        }

        let mut source_ids = recalled_source_ids.to_vec();
        if let Some(source_id) = current_source_id
            && !source_ids.contains(&source_id)
        {
            source_ids.push(source_id);
        }
        self.batches.push_back(HistoryBatch {
            messages: messages.to_vec(),
            source_ids,
            not_to_recall,
            facts_since: Vec::new(),
        });

        match self.trim_if_full() {
            Ok(recorded) => recorded,
            Err(_) => {
                self.clear();
                Recorded::Cleared(HISTORY_SERIALIZATION_WARNING)
            }
        }
    }

    /// Cuts a full history back in one step: to `TRIMMED_EXCHANGES`, then further
    /// while it is still over `TRIMMED_HISTORY_BYTES`. Only whole exchanges go, and
    /// the newest one always stays (it already fits `MAX_HISTORY_BYTES`).
    fn trim_if_full(&mut self) -> Result<Recorded, serde_json::Error> {
        // LEARNING: `pop_front()` removes the oldest whole exchange, so a tool call is never
        // separated from its result.
        if self.batches.len() <= MAX_EXCHANGES
            && serialized_history_bytes(&self.batches)? <= MAX_HISTORY_BYTES
        {
            return Ok(Recorded::Kept);
        }
        // All of it is read again, so what was learned since moves to the start.
        if let Some(mut facts) = self.first_facts.take() {
            facts.extend(
                self.batches
                    .iter()
                    .flat_map(|batch| batch.facts_since.iter().cloned()),
            );
            self.begin_with(facts);
        }
        while self.batches.len() > TRIMMED_EXCHANGES {
            self.batches.pop_front();
        }
        while self.batches.len() > 1
            && serialized_history_bytes(&self.batches)? > TRIMMED_HISTORY_BYTES
        {
            self.batches.pop_front();
        }
        Ok(Recorded::Trimmed)
    }
}

pub(super) fn merge_source_dependencies(
    history_sources: &[SourceId],
    recalled_sources: &[SourceId],
) -> Vec<SourceId> {
    let mut dependencies = history_sources.to_vec();
    for source_id in recalled_sources {
        if !dependencies.contains(source_id) {
            dependencies.push(*source_id);
        }
    }
    dependencies
}

// LEARNING: Borrowed messages are serialized for an exact JSON byte count. The `Result` makes
// serialization failure explicit to the caller.
fn serialized_batch_bytes(messages: &[Message]) -> Result<usize, serde_json::Error> {
    serde_json::to_vec(messages).map(|serialized| serialized.len())
}

// LEARNING: `Vec<&Message>` is a temporary flattened view for counting.
// Sizing history does not clone the messages again.
fn serialized_history_bytes(batches: &VecDeque<HistoryBatch>) -> Result<usize, serde_json::Error> {
    let history: Vec<&Message> = batches
        .iter()
        .flat_map(|batch| batch.messages.iter())
        .collect();
    serde_json::to_vec(&history).map(|serialized| serialized.len())
}

#[cfg(test)]
#[path = "../../../tests/unit/features/conversation/history_tests.rs"]
mod tests;
