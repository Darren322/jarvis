//! Looking back unasked (memory-quality 13): a prompt that asks for no search is
//! still searched for, and only a strong match is brought up. A wrong memory is
//! worse than a missed one.

use std::time::Duration;

use jiff::{Timestamp, Unit, tz::TimeZone};
use rig_core::completion::Document;

use super::question::{is_only_question, stated, words};
use super::recall::{Candidates, is_passed_over, select, subject_query, topic};
use crate::features::assistant::LookBackCandidate;
use crate::storage::{MemoryId, MemoryKind, RecalledMemory, SourceId, SourceKind};

/// The longest a look back may hold up the first word: the wait for the embedder,
/// the embedding and the search together. After it the run goes without.
// Measured on the Pi on 2026-12-31: 25 ms (median), 50 ms at most.
pub(super) const LOOK_BACK_DEADLINE: Duration = Duration::from_secs(1);

/// What a memory must reach to be brought up unasked.
#[derive(Clone, Copy, Debug)]
pub(super) struct Bar {
    /// The least cosine of a memory that holds every subject word of the prompt.
    pub(super) cosine_with_words: f32,
    /// The least cosine that is enough without the words; `None` when nothing is.
    pub(super) cosine_alone: Option<f32>,
}

/// The bar. `scripts/model-check/recall_check.py` measures it on the real embedder
/// (docs/agents/pi.md); change it here.
// Measured on the Pi on 2026-12-31 with 77 made-up questions: 14 of 30 found and
// nothing wrong. The nearest wrong ones were at 0.713 ("What is there to do in
// Osaka?") and 0.705, so there is no room to lower it. The words told none of the
// wrong ones apart from the right ones above it.
pub(super) const UNASKED_BAR: Bar = Bar {
    cosine_with_words: 0.72,
    cosine_alone: Some(0.72),
};

/// The most candidates the diagnostics list.
const REPORTED_CANDIDATES: usize = 5;
/// Questions with one of these are for the web, whatever Darren once said of the
/// weather (web-search W4). A look back that found something would keep the web out.
const WEATHER_WORDS: &[&str] = &["weather", "forecast", "rain", "raining", "snow", "snowing"];
/// Tells the model whose words a memory is.
const TOLD_NOTE: &str = "the user told you this";
/// The field of a brought-up memory that says how an answer from it starts.
pub(crate) const START_FIELD: &str = "start";

/// A memory that met the bar. Only [`Bar::strong`] makes one.
pub(super) struct StrongMatch(MemoryId);

impl Bar {
    pub(super) fn strong(
        self,
        id: MemoryId,
        cosine: f32,
        has_all_words: bool,
    ) -> Option<StrongMatch> {
        let is_enough = has_all_words && cosine >= self.cosine_with_words
            || self.cosine_alone.is_some_and(|least| cosine >= least);
        is_enough.then_some(StrongMatch(id))
    }
}

/// What a look back searches for.
pub(super) struct Query {
    /// What is embedded.
    pub(super) topic: String,
    /// The keyword search that requires every subject word.
    pub(super) keywords: String,
}

/// `None` for a prompt that is not looked back on: it tells or orders something,
/// asks about the weather, or has no word to look for.
pub(super) fn query(prompt: &str) -> Option<Query> {
    let asks_about_the_weather =
        words(prompt).any(|(_, word)| WEATHER_WORDS.contains(&word.to_lowercase().as_str()));
    if asks_about_the_weather || !is_only_question(prompt) {
        return None;
    }
    let topic = topic(prompt);
    let keywords = subject_query(&topic)?;
    Some(Query { topic, keywords })
}

/// What a look back came to.
pub(super) struct Looked {
    pub(super) documents: Vec<Document>,
    /// Aligned with `documents`.
    pub(super) source_ids: Vec<SourceId>,
    /// The nearest memories that could have been brought up, nearest first.
    pub(super) candidates: Vec<LookBackCandidate>,
}

/// The strong matches for `prompt` among `hydrated`, scored by `candidates`, as
/// documents that say when Darren said each, seen from `now` in `time_zone`.
pub(super) fn judge(
    bar: Bar,
    prompt: &str,
    now: Timestamp,
    time_zone: &TimeZone,
    candidates: &Candidates,
    hydrated: Vec<RecalledMemory>,
    excluded_sources: &[SourceId],
) -> Looked {
    let mut scored = hydrated
        .iter()
        .filter(|memory| {
            !excluded_sources.contains(&memory.source_id)
                && is_something_he_told(memory)
                && !is_passed_over(memory, prompt)
        })
        .filter_map(|memory| {
            let &(id, cosine) = candidates
                .semantic
                .iter()
                .find(|(id, _)| *id == memory.id)?;
            let has_all_words = candidates.keyword.contains(&id);
            Some((id, memory.source_id, cosine, has_all_words))
        })
        .collect::<Vec<_>>();
    scored.sort_by(|left, right| right.2.total_cmp(&left.2).then(left.0.cmp(&right.0)));

    let mut strong = Vec::new();
    let mut reported = Vec::new();
    for (id, source, cosine, has_all_words) in scored {
        let found = bar.strong(id, cosine, has_all_words);
        if reported.len() < REPORTED_CANDIDATES {
            reported.push(LookBackCandidate {
                source,
                cosine,
                has_all_words,
                is_strong: found.is_some(),
            });
        }
        strong.extend(found);
    }

    let ordered = strong
        .into_iter()
        .map(|StrongMatch(id)| id)
        .collect::<Vec<_>>();
    let (documents, source_ids) = select(
        prompt,
        &ordered,
        &candidates.keyword,
        hydrated,
        excluded_sources,
        |memory, room| {
            Some(told_document(memory, now, time_zone))
                .filter(|document| document.to_string().len() <= room)
        },
    );
    Looked {
        documents,
        source_ids,
        candidates: reported,
    }
}

/// Whether `memory` is something Darren told Jarvis: not an imported file, not an
/// old extracted fact, not an exchange, and not only a question or a request.
fn is_something_he_told(memory: &RecalledMemory) -> bool {
    matches!(
        (memory.source_kind, memory.kind),
        (SourceKind::Conversation, MemoryKind::Excerpt)
    ) && memory.exchange_user_text.is_none()
        && !stated(&memory.text).is_empty()
}

fn told_document(memory: RecalledMemory, now: Timestamp, time_zone: &TimeZone) -> Document {
    let mut props = std::collections::HashMap::from([("note".to_owned(), TOLD_NOTE.to_owned())]);
    // A stored time out of jiff's range leaves the day out.
    if let Ok(said_at) = Timestamp::from_millisecond(memory.source_created_at_unix_ms) {
        let start = format!("{} you told me", day_said(said_at, now, time_zone));
        props.insert(START_FIELD.to_owned(), start);
    }
    Document {
        id: memory.id.0.to_string(),
        text: memory.text,
        additional_props: props,
    }
}

/// When `said_at` was, as an answer at `now` opens. It is worded here, so the
/// model works no day out.
fn day_said(said_at: Timestamp, now: Timestamp, time_zone: &TimeZone) -> String {
    let said = said_at.to_zoned(time_zone.clone()).date();
    let today = now.to_zoned(time_zone.clone()).date();
    let days_ago = said.until((Unit::Day, today)).map(|span| span.get_days());
    match days_ago {
        Ok(0) => "Today".to_owned(),
        Ok(1) => "Yesterday".to_owned(),
        Ok(2..=6) => said.strftime("On %A").to_string(),
        _ if said.year() == today.year() => said.strftime("On %-d %B").to_string(),
        _ => said.strftime("On %-d %B %Y").to_string(),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/memory/look_back_tests.rs"]
mod tests;
