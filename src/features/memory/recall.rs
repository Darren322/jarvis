use std::collections::{HashMap, HashSet};

use rig_core::completion::Document;

use crate::storage::{MemoryId, MemoryKind, RecalledMemory, SourceId, SourceKind};

/// Candidates fetched from each index before fusion.
pub(super) const SEARCH_LIMIT: usize = 20;
/// A search hands the model at most this many memories, and at most
/// [`MAX_CONTEXT_BYTES`] of them. The model reads about 58 tokens a second on the
/// Pi and recalled text is never in its cache, so five memories (4,096 bytes) cost
/// a first word 6 to 16 s late. Measured 2026-11-14: two memories and 1,024 bytes
/// cost up to about 3 s. Raise these only if searches miss things.
const MAX_CONTEXT_DOCUMENTS: usize = 2;
/// See [`MAX_CONTEXT_DOCUMENTS`].
const MAX_CONTEXT_BYTES: usize = 1024;
/// Standard reciprocal-rank-fusion constant.
const RRF_K: f32 = 60.0;
// Provisional guardrail for normalized BGE-small-en-v1.5 vectors only: a small
// offline fixture measured 0.74 for a paraphrase and at most 0.56 for unrelated
// passages. It is not a confidence score. Keyword hits bypass it.
pub(super) const BGE_MIN_COSINE: f32 = 0.68;

/// Whether a run searches stored memories before the model answers.
///
/// `Skip` is "not asked for": no embedding request, no query, no memory message and
/// no warning. It is not the same as memory being unavailable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RecallMode {
    Search,
    Skip,
}

/// Phrases that ask for a memory search, matched as whole words, case-insensitive.
const SEARCH_PHRASES: &[&str] = &[
    "remember",
    "recall",
    "last time",
    "what did i tell you",
    "what did i say",
    "did i tell you",
];

/// A line that starts with "remember that" is a save (reserved for the save ticket),
/// not a search, unless the next word is one of these: "remember that time we went
/// to Tokyo" asks Jarvis to look back, it does not state a fact.
const REMEMBER_THAT_SEARCH_WORDS: &[&str] = &["time", "day", "night", "one"];

/// Whether `prompt` asks Jarvis to search its memory. Pure and deterministic.
///
/// The prompt is split into lowercase words on anything that is not a letter or
/// digit, so punctuation and extra spaces between the words of a phrase do not
/// matter, and "remembering" is not "remember".
pub(crate) fn wants_memory_search(prompt: &str) -> bool {
    let words = words(prompt)
        .map(|(_, word)| word.to_lowercase())
        .collect::<Vec<_>>();
    if starts_with_save(&words) {
        return false;
    }
    (0..words.len()).any(|at| longest_phrase(SEARCH_PHRASES, &words[at..]).is_some())
}

/// The words of `text`, split on anything that is not a letter or digit, each
/// with the byte where it starts.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut next_start = 0;
    text.split_inclusive(|c: char| !c.is_alphanumeric())
        .filter_map(move |piece| {
            let start = next_start;
            next_start += piece.len();
            let word = piece.trim_end_matches(|c: char| !c.is_alphanumeric());
            (!word.is_empty()).then_some((start, word))
        })
}

/// The length in words of the longest of `phrases` that `words` starts with.
fn longest_phrase(phrases: &[&str], words: &[String]) -> Option<usize> {
    phrases
        .iter()
        .filter_map(|phrase| {
            let mut rest = words.iter();
            phrase
                .split(' ')
                .all(|part| rest.next().is_some_and(|word| word == part))
                .then(|| words.len() - rest.len())
        })
        .max()
}

/// `words` without a leading "hey" and "jarvis".
fn after_address(mut words: &[String]) -> &[String] {
    if let [first, tail @ ..] = words
        && first == "hey"
    {
        words = tail;
    }
    if let [first, tail @ ..] = words
        && first == "jarvis"
    {
        words = tail;
    }
    words
}

/// A leading "remember that" (after an optional "hey" and "jarvis") that is not
/// followed by one of [`REMEMBER_THAT_SEARCH_WORDS`].
fn starts_with_save(words: &[String]) -> bool {
    match after_address(words) {
        [first, second, next @ ..] if first == "remember" && second == "that" => !matches!(
            next.first(),
            Some(word) if REMEMBER_THAT_SEARCH_WORDS.contains(&word.as_str())
        ),
        _ => false,
    }
}

/// Asking words that [`topic`] always takes out. An apostrophe splits a word, so
/// "I've" is written "i ve".
const ASKING_PHRASES: &[&str] = &[
    "do you remember",
    "do you still remember",
    "do you remember anything",
    "can you remember anything",
    "do you recall anything",
    "don t you remember",
    "can you remember",
    "could you remember",
    "do you recall",
    "can you recall",
    "could you recall",
    "i don t remember",
    "i can t remember",
    "i don t recall",
    "i can t recall",
    "remember",
    "recall",
    "the last time",
    "last time",
    "did i tell you",
    "did i tell you anything",
    "did i ever tell you",
    "didn t i tell you",
    "have i told you",
    "have i ever told you",
    "i told you",
    "i ve told you",
    "i have told you",
    "i was telling you",
    "me telling you",
    "anything i told you",
];

/// Darren's reporting verbs that do not name who was told. [`topic`] takes one
/// out unless it was said "to" someone other than Jarvis.
const REPORTING_PHRASES: &[&str] = &[
    "did i say",
    "did i say anything",
    "did i ever say",
    "didn t i say",
    "have i said",
    "have i ever said",
    "i said",
    "i ve said",
    "i have said",
    "anything i said",
    "did i mention",
    "did i mention anything",
    "did i ever mention",
    "didn t i mention",
    "have i mentioned",
    "have i ever mentioned",
    "i mentioned",
    "i ve mentioned",
    "i have mentioned",
    "anything i mentioned",
];

/// Words that, with "about", [`topic`] trims where they are left bare at an edge.
const QUESTION_WORDS: &[&str] = &["what", "when", "where", "who", "why", "how", "which"];

/// How many words at the start of `words` only ask for a search; 0 if none.
fn asking_words(words: &[String]) -> usize {
    if let Some(length) = longest_phrase(ASKING_PHRASES, words) {
        return length;
    }
    let Some(length) = longest_phrase(REPORTING_PHRASES, words) else {
        return 0;
    };
    match &words[length..] {
        [to, you, ..] if to == "to" && you == "you" => length + 2,
        [to, ..] if to == "to" => 0,
        _ => length,
    }
}

/// What `prompt` asks a search to look for: its words, in order, without a
/// leading address, the asking phrases and whatever question word or "about" that
/// leaves bare at an edge. A leading question word is bare only when alone or
/// followed by "about", so "where I parked" stays whole. When no word is left
/// for a keyword search, the topic is the whole prompt.
pub(super) fn topic(prompt: &str) -> String {
    let spans = words(prompt).collect::<Vec<_>>();
    let lowercase = spans
        .iter()
        .map(|(_, word)| word.to_lowercase())
        .collect::<Vec<_>>();

    let mut kept = Vec::new();
    let mut next = lowercase.len() - after_address(&lowercase).len();
    while next < lowercase.len() {
        match asking_words(&lowercase[next..]) {
            0 => {
                kept.push(next);
                next += 1;
            }
            length => next += length,
        }
    }

    let is_about = |at: usize| lowercase[at] == "about";
    let is_question = |at: usize| QUESTION_WORDS.contains(&lowercase[at].as_str());
    let mut kept = kept.as_slice();
    while let [first, rest @ ..] = kept
        && (is_about(*first) || is_question(*first) && rest.first().is_none_or(|&at| is_about(at)))
    {
        kept = rest;
    }
    while let [rest @ .., last] = kept
        && (is_about(*last) || is_question(*last))
    {
        kept = rest;
    }

    let mut topic = String::new();
    let mut previous = None;
    for &at in kept {
        let (start, word) = spans[at];
        match previous {
            // Neighbours keep what was between them, as in "sister's".
            Some((before, end)) if before + 1 == at => topic.push_str(&prompt[end..start]),
            Some(_) => topic.push(' '),
            None => {}
        }
        topic.push_str(word);
        previous = Some((at, start + word.len()));
    }
    if keyword_query(&topic).is_none() {
        return prompt.to_owned();
    }
    topic
}

const STOP_WORDS: &[&str] = &[
    "a", "about", "am", "an", "and", "any", "are", "as", "at", "be", "been", "but", "by", "can",
    "could", "did", "do", "does", "for", "from", "had", "has", "have", "he", "her", "him", "his",
    "how", "i", "if", "in", "into", "is", "it", "its", "me", "my", "of", "on", "or", "our", "she",
    "so", "that", "the", "their", "them", "then", "there", "these", "they", "this", "to", "was",
    "we", "were", "what", "when", "where", "which", "who", "why", "will", "with", "would", "you",
    "your",
];

/// Builds an FTS5 query that requires every substantive term. Each term is
/// quoted, so user text can never inject FTS5 operators.
pub(super) fn keyword_query(query: &str) -> Option<String> {
    let mut seen = HashSet::new();
    let terms = query
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|term| term.len() > 1 && !STOP_WORDS.contains(&term.as_str()))
        .filter(|term| seen.insert(term.clone()))
        .map(|term| format!("\"{term}\""))
        .collect::<Vec<_>>();
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// Who a question asks about, as in "do you" or "where did we".
const PRONOUNS: &[&str] = &["i", "you", "we", "he", "she", "they"];
/// What else can be the subject after "is" or "can", and what, with [`PRONOUNS`],
/// makes a question word open a statement: "what a day", "where my sister lives".
const OTHER_SUBJECTS: &[&str] = &[
    "it", "this", "that", "there", "the", "my", "your", "our", "his", "her", "their",
];
/// Openers with no statement reading: a question word typed without its
/// apostrophe.
const ALWAYS_ASKING_WORDS: &[&str] = &["whats", "wheres", "whens", "whos", "hows", "whose"];
/// Also imperatives, or said with the "I" left out ("did my taxes").
const DO_AND_HAVE: &[&str] = &["do", "does", "did", "have", "has", "had"];
/// Also said with the "it" left out ("was the best day").
const PAST_BE: &[&str] = &["am", "was", "were"];
const BE_AND_MODALS: &[&str] = &[
    "is", "are", "can", "could", "will", "would", "shall", "should", "may", "might", "must",
];
/// What [`words`] leaves of "don't", "isn't" and the like before their "t".
const NEGATED_AUXILIARIES: &[&str] = &[
    "don", "doesn", "didn", "haven", "hasn", "hadn", "isn", "aren", "wasn", "weren", "can",
    "couldn", "won", "wouldn", "shouldn",
];
/// Abbreviations whose full stop ends no sentence.
const TITLES: &[&str] = &["dr", "mr", "mrs", "ms", "prof"];

/// Whether `text` asks and states nothing: every sentence ends in "?", or it is
/// one sentence that opens as a question, since typed prompts often have no "?".
/// A statement inside a question ("did you know ...?") goes with it.
fn is_only_question(text: &str) -> bool {
    let spans = words(text).collect::<Vec<_>>();
    let lowercase = spans
        .iter()
        .map(|(_, word)| word.to_lowercase())
        .collect::<Vec<_>>();
    let unaddressed = after_address(&lowercase);
    let Some(&(start, _)) = spans.get(lowercase.len() - unaddressed.len()) else {
        return false;
    };
    let sentences = sentences(&text[start..]);
    sentences.iter().all(|sentence| ends_asking(sentence))
        || sentences.len() == 1 && opens_as_question(unaddressed)
}

/// The sentences of `text` that have a word, each with what ends it. A sentence
/// ends at a run of ".", "!" and "?" or at a line break. A full stop ends none
/// between two digits ("3.30") or after a title ("Dr. Lee").
fn sentences(text: &str) -> Vec<&str> {
    let mut sentences = Vec::new();
    let mut start = 0;
    for (at, mark) in text.match_indices(['.', '!', '?', '\n']) {
        let end = at + mark.len();
        let next = text[end..].chars().next();
        let ends_here = match mark {
            "\n" => true,
            // Only the last of a run such as "?!" ends the sentence.
            _ if matches!(next, Some('.' | '!' | '?')) => false,
            "." => {
                let in_number = text[..at].ends_with(|c: char| c.is_ascii_digit())
                    && next.is_some_and(|next| next.is_ascii_digit());
                !in_number && !ends_in_title(&text[start..at])
            }
            _ => true,
        };
        if ends_here {
            sentences.push(&text[start..end]);
            start = end;
        }
    }
    sentences.push(&text[start..]);
    sentences.retain(|sentence| sentence.contains(char::is_alphanumeric));
    sentences
}

fn ends_in_title(text: &str) -> bool {
    words(text)
        .last()
        .is_some_and(|(_, word)| TITLES.contains(&word.to_lowercase().as_str()))
}

/// Whether a "?" follows the last word of `sentence`.
fn ends_asking(sentence: &str) -> bool {
    sentence
        .rsplit(char::is_alphanumeric)
        .next()
        .is_some_and(|end| end.contains('?'))
}

/// Whether `words` open a question rather than a statement. Where both could,
/// this says no: a kept question costs a place, a skipped statement loses what
/// Darren said.
fn opens_as_question(words: &[String]) -> bool {
    let word = |at: usize| words.get(at).map_or("", String::as_str);
    let (first, second) = (word(0), word(1));
    let is_pronoun = |word: &str| PRONOUNS.contains(&word);
    let is_subject = |word: &str| is_pronoun(word) || OTHER_SUBJECTS.contains(&word);

    if second == "t" {
        let subject = word(2);
        return NEGATED_AUXILIARIES.contains(&first) && (is_pronoun(subject) || subject == "it");
    }
    let is_auxiliary = |word: &str| {
        [DO_AND_HAVE, PAST_BE, BE_AND_MODALS]
            .iter()
            .any(|auxiliaries| auxiliaries.contains(&word))
    };
    let asks_at_once = second == "s" || is_auxiliary(second);
    if first == "when" {
        // "when I was ..." tells; "when is ..." asks.
        return asks_at_once;
    }
    if QUESTION_WORDS.contains(&first) {
        if is_subject(second) || matches!(second, "a" | "an") {
            return false;
        }
        // These words open statements too ("what great news"), so one needs a
        // verb that asks: next to it ("where is"; not "which is why"), or later,
        // before who is asked about ("what film did you").
        return first != "which" && asks_at_once
            || words
                .windows(2)
                .any(|pair| is_auxiliary(&pair[0]) && (is_pronoun(&pair[1]) || pair[1] == "it"));
    }
    if DO_AND_HAVE.contains(&first) {
        return is_pronoun(second) || second == "it" && matches!(first, "does" | "has");
    }
    if PAST_BE.contains(&first) {
        return is_pronoun(second) || second == "it";
    }
    if BE_AND_MODALS.contains(&first) {
        return is_subject(second);
    }
    ALWAYS_ASKING_WORDS.contains(&first)
}

/// Whether both say the same words in the same order, ignoring case and
/// punctuation.
fn has_same_words(left: &str, right: &str) -> bool {
    let lowercase = |text| words(text).map(|(_, word)| word.to_lowercase());
    lowercase(left).eq(lowercase(right))
}

/// Whether a search leaves `memory` out because it can tell the model nothing:
/// Darren's own words that only ask, or that are `prompt` again. Imports and
/// facts always stay.
fn is_passed_over(memory: &RecalledMemory, prompt: &str) -> bool {
    matches!(
        (memory.source_kind, memory.kind),
        (SourceKind::Conversation, MemoryKind::Excerpt)
    ) && (is_only_question(&memory.text) || has_same_words(&memory.text, prompt))
}

/// Ranked candidates from both indexes.
#[derive(Debug, Default)]
pub(super) struct Candidates {
    pub(super) keyword: Vec<MemoryId>,
    pub(super) semantic: Vec<(MemoryId, f32)>,
}

impl Candidates {
    /// Reciprocal rank fusion of both lists, keeping only memories that matched
    /// every keyword or cleared the semantic similarity floor.
    pub(super) fn fused(&self) -> Vec<MemoryId> {
        let mut scores = HashMap::<MemoryId, f32>::new();
        for (rank, id) in self.keyword.iter().enumerate() {
            *scores.entry(*id).or_default() += 1.0 / (RRF_K + rank as f32 + 1.0);
        }
        for (rank, (id, cosine)) in self.semantic.iter().enumerate() {
            if *cosine >= BGE_MIN_COSINE {
                *scores.entry(*id).or_default() += 1.0 / (RRF_K + rank as f32 + 1.0);
            }
        }
        let mut fused = scores.into_iter().collect::<Vec<_>>();
        fused.sort_by(|left, right| right.1.total_cmp(&left.1).then(left.0.cmp(&right.0)));
        fused.into_iter().map(|(id, _)| id).collect()
    }
}

/// Turns fused, hydrated memories into bounded run-local Rig documents for the
/// run that answers `prompt`.
pub(super) fn select_context(
    prompt: &str,
    ordered: &[MemoryId],
    hydrated: Vec<RecalledMemory>,
    excluded_sources: &[SourceId],
) -> (Vec<Document>, Vec<SourceId>) {
    let excluded = excluded_sources.iter().copied().collect::<HashSet<_>>();
    let mut by_id = hydrated
        .into_iter()
        .map(|memory| (memory.id, memory))
        .collect::<HashMap<_, _>>();
    let mut seen_text = HashSet::new();
    let mut documents = Vec::new();
    let mut source_ids = Vec::new();
    let mut bytes = 0usize;

    for id in ordered {
        if documents.len() >= MAX_CONTEXT_DOCUMENTS {
            break;
        }
        let Some(memory) = by_id.remove(id) else {
            continue;
        };
        // Sources already in the active history are in the model's context. A
        // memory that is passed over must not mark its text as seen: an import
        // may say the same.
        if excluded.contains(&memory.source_id)
            || is_passed_over(&memory, prompt)
            || !seen_text.insert(normalize(&memory.text))
        {
            continue;
        }
        let source_id = memory.source_id;
        let document = to_document(memory);
        let document_bytes = document.to_string().len();
        if bytes.saturating_add(document_bytes) > MAX_CONTEXT_BYTES {
            continue;
        }
        bytes += document_bytes;
        documents.push(document);
        if !source_ids.contains(&source_id) {
            source_ids.push(source_id);
        }
    }
    (documents, source_ids)
}

fn to_document(memory: RecalledMemory) -> Document {
    let source = memory.source_name.unwrap_or_else(|| {
        match memory.source_kind {
            SourceKind::Conversation => "conversation",
            SourceKind::Import => "imported document",
        }
        .to_owned()
    });
    let kind = match memory.kind {
        MemoryKind::Excerpt => "excerpt",
        MemoryKind::Fact => "extracted fact",
    };
    Document {
        id: memory.id.0.to_string(),
        text: memory.text,
        additional_props: HashMap::from([
            ("source".to_owned(), source),
            (
                "source_timestamp_unix_ms".to_owned(),
                memory.source_created_at_unix_ms.to_string(),
            ),
            ("kind".to_owned(), kind.to_owned()),
        ]),
    }
}

fn normalize(text: &str) -> String {
    text.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
#[path = "../../../tests/unit/features/memory/recall_tests.rs"]
mod tests;
