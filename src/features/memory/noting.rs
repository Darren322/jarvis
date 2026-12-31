//! Noting facts while idle (fast-memory D7): the oldest completed turn that has not
//! been examined goes to the extraction run, and what comes back is checked and
//! stored as noted facts.
//!
//! The work is split where cancellation matters. `extract_next_turn` reads a turn and
//! asks the model: it holds and stores nothing, so the idle loop may drop it at any
//! `.await` when input arrives, and the turn is simply still unexamined. `commit`
//! then stores the facts and marks the turn examined in one transaction, and the
//! idle loop awaits it outside its race with input.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};

use super::question::{after_address, stated, words};
use crate::features::assistant::{AssistantError, FactExtractor};
use crate::storage::{Examination, FactsRepository, StorageError, TurnId};

/// Starts each fact in the extraction run's answer. Anything else in the answer
/// (including the `NONE` it gives for no facts) is not a fact and is ignored, so
/// malformed output yields nothing. The prompt in `note_facts.txt` asks for exactly
/// this.
const FACT_MARKER: &str = "FACT:";
/// How every fact must begin, compared without case: the prompt asks for one
/// sentence about the user. A line that does not (on 2026-11-21 "I say show my
/// facts as a list.") is the model copying Darren's words, not a fact about him
/// (fast-memory 14).
const FACT_SUBJECT: &str = "the user";
/// Verbs after [`FACT_SUBJECT`] that report what Darren said rather than state a
/// fact: on the Pi on 2026-11-21 "I say facts, the t at the end" came back as
/// "The user says facts, the t at the end." (fast-memory 14).
const REPORTED_SPEECH: [&str; 2] = ["says", "said"];
/// How a fact that gives Darren's own name begins, compared without case.
const OWN_NAME: [&str; 3] = [
    "the user's name is ",
    "the user is called ",
    "the user is named ",
];
/// How a fact begins that says what Darren wants, after [`FACT_SUBJECT`]. "Name a
/// simple dessert" was noted as "The user wants to name a simple dessert."
/// (memory-quality 17).
const WANTS: [&str; 9] = [
    "wants",
    "asks",
    "asked",
    "is asking",
    "requests",
    "requested",
    "needs",
    "would like",
    "is looking for",
];
/// Without any of these in his words nothing in them is of himself: "Name one lawn
/// game" was noted as "The user knows a lawn game." (memory-quality 17).
const FIRST_PERSON: [&str; 9] = ["i", "me", "my", "mine", "myself", "we", "us", "our", "ours"];
/// With one of these anywhere in his words, a fact of [`WANTS`] can be of himself.
const SPEAKS_OF_HIMSELF: [&str; 2] = ["i", "we"];
/// With one of these at the start of a sentence too: "My dream is to learn
/// Korean", but not "Name a gift for my mum".
const OPENS_OF_HIMSELF: [&str; 2] = ["my", "our"];
/// The words with which he gives his own name. Without one of them the name was in
/// a greeting: "Hi Jarvis", and "Hi, Derbis" when that was misheard, were noted as
/// his name (memory-quality 09).
const GIVES_A_NAME: [&str; 5] = ["my name", "call me", "i'm ", "i am ", "i go by "];
/// Jarvis's own name is never his.
const ASSISTANT_NAME: &str = "jarvis";
/// The most facts one turn may yield; a run that lists more is rambling.
const MAX_FACTS_PER_TURN: usize = 5;
/// How many times the model run may fail on one turn before the pass stops trying
/// that turn until Jarvis restarts. A failure leaves the turn unexamined; this only
/// keeps a turn that always fails (a prompt that makes the model time out, say) from
/// costing a model run on every idle for ever.
const MAX_ATTEMPTS_PER_TURN: u8 = 3;

/// Why a noting pass did not finish. The messages are fixed: they are printed, and
/// must not carry what Darren said or what the model answered.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NotingError {
    #[error("the model did not answer in time")]
    TimedOut,
    #[error("the model run failed")]
    Model(#[source] AssistantError),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

impl From<AssistantError> for NotingError {
    fn from(error: AssistantError) -> Self {
        match error {
            AssistantError::RunTimeout => Self::TimedOut,
            other => Self::Model(other),
        }
    }
}

/// The facts a model run found in one turn, not yet stored. Untrusted: `commit`
/// holds each to the fact limits.
#[derive(Debug)]
pub(crate) struct ExtractedTurn {
    turn: TurnId,
    candidates: Vec<String>,
}

/// Examines turns for facts. Owns the extraction run and the facts list's repository.
pub(crate) struct FactNoter {
    extractor: FactExtractor,
    repository: FactsRepository,
    /// Failed model runs per turn since Jarvis started; never held across an `.await`.
    failures: Mutex<HashMap<TurnId, u8>>,
}

impl FactNoter {
    pub(crate) fn new(extractor: FactExtractor, repository: FactsRepository) -> Self {
        Self {
            extractor,
            repository,
            failures: Mutex::new(HashMap::new()),
        }
    }

    /// Reads the oldest turn still to examine and asks the model for its facts.
    /// `None` when no turn is waiting. Only Darren's words go to the model: the turn
    /// is read without Jarvis's answer, and of them only what [`stated`] leaves. With
    /// nothing of himself left there is no model run, and the turn comes back without a fact.
    ///
    /// A failed or timed-out model run is an error, counted against the turn, and
    /// leaves the turn unexamined. Safe to drop at any `.await`: nothing is stored.
    pub(crate) async fn extract_next_turn(&self) -> Result<Option<ExtractedTurn>, NotingError> {
        let given_up = self.given_up();
        let Some(turn) = self.repository.next_unexamined_turn(&given_up).await? else {
            return Ok(None);
        };
        let said = stated(&turn.user_text);
        if !names_himself(&said) {
            return Ok(Some(ExtractedTurn {
                turn: turn.id,
                candidates: Vec::new(),
            }));
        }
        match self.extractor.extract(&said).await {
            Ok(answer) => Ok(Some(ExtractedTurn {
                turn: turn.id,
                candidates: parse_candidates(&answer)
                    .into_iter()
                    .filter(|fact| {
                        !is_name_from_a_greeting(fact, &said) && !is_only_a_request(fact, &said)
                    })
                    .collect(),
            })),
            Err(error) => {
                self.count_failure(turn.id);
                Err(error.into())
            }
        }
    }

    /// Stores the facts of `extracted` that pass the limits and are not already
    /// listed, and marks the turn examined, in one transaction (see
    /// `FactsRepository::finish_examination`).
    pub(crate) async fn commit(
        &self,
        extracted: ExtractedTurn,
    ) -> Result<Examination, NotingError> {
        let examination = self
            .repository
            .finish_examination(extracted.turn, extracted.candidates)
            .await?;
        self.failures().remove(&extracted.turn);
        Ok(examination)
    }

    fn failures(&self) -> std::sync::MutexGuard<'_, HashMap<TurnId, u8>> {
        // A poisoned lock still holds a usable count.
        self.failures.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn count_failure(&self, turn: TurnId) {
        let mut failures = self.failures();
        let count = failures.entry(turn).or_insert(0);
        *count = count.saturating_add(1);
    }

    fn given_up(&self) -> Vec<TurnId> {
        self.failures()
            .iter()
            .filter(|(_, count)| **count >= MAX_ATTEMPTS_PER_TURN)
            .map(|(turn, _)| *turn)
            .collect()
    }
}

/// The facts in a model answer: each line that starts with `FACT:`, without the
/// marker, trimmed, at most `MAX_FACTS_PER_TURN`. Everything else is dropped.
fn parse_candidates(answer: &str) -> Vec<String> {
    answer
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix(FACT_MARKER))
        .map(str::trim)
        .filter(|fact| is_about_the_user(fact))
        .take(MAX_FACTS_PER_TURN)
        .map(str::to_owned)
        .collect()
}

/// Whether `fact` is a sentence about the user: it starts with [`FACT_SUBJECT`]
/// as a whole word ("The user's" counts, "The username" does not), and its next
/// word is not one of [`REPORTED_SPEECH`].
fn is_about_the_user(fact: &str) -> bool {
    let Some(rest) = fact
        .get(..FACT_SUBJECT.len())
        .filter(|start| start.eq_ignore_ascii_case(FACT_SUBJECT))
        .and_then(|_| fact.get(FACT_SUBJECT.len()..))
    else {
        return false;
    };
    if !rest
        .chars()
        .next()
        .is_some_and(|next| !next.is_alphanumeric())
    {
        return false;
    }
    let next_word = rest
        .trim_start()
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default();
    !REPORTED_SPEECH
        .iter()
        .any(|verb| next_word.eq_ignore_ascii_case(verb))
}

/// Whether `fact` gives Darren a name that he did not give himself in `said`.
fn is_name_from_a_greeting(fact: &str, said: &str) -> bool {
    let plain = |text: &str| text.to_lowercase().replace('\u{2019}', "'");
    let fact = plain(fact);
    let Some(name) = OWN_NAME.iter().find_map(|start| fact.strip_prefix(start)) else {
        return false;
    };
    let said = plain(said);
    name.trim_end_matches('.') == ASSISTANT_NAME
        || !GIVES_A_NAME.iter().any(|words| said.contains(words))
}

fn names_himself(said: &str) -> bool {
    lowercase_words(said)
        .iter()
        .any(|word| FIRST_PERSON.contains(&word.as_str()))
}

/// Whether `fact` says what Darren wants when `said` only told Jarvis to do it.
fn is_only_a_request(fact: &str, said: &str) -> bool {
    let fact = lowercase_words(fact);
    let wants = WANTS.iter().any(|verb| {
        let start = FACT_SUBJECT.split(' ').chain(verb.split(' '));
        fact.iter()
            .map(String::as_str)
            .take(start.clone().count())
            .eq(start)
    });
    wants && !speaks_of_himself(said)
}

fn speaks_of_himself(said: &str) -> bool {
    said.split(['.', '?', '!']).any(|sentence| {
        let words = lowercase_words(sentence);
        let holds = |list: &[&str], word: &String| list.contains(&word.as_str());
        words.iter().any(|word| holds(&SPEAKS_OF_HIMSELF, word))
            || after_address(&words)
                .first()
                .is_some_and(|word| holds(&OPENS_OF_HIMSELF, word))
    })
}

fn lowercase_words(text: &str) -> Vec<String> {
    words(text).map(|(_, word)| word.to_lowercase()).collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/features/memory/noting_tests.rs"]
mod tests;
