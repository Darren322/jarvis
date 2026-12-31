//! What limits him: an allergy, a diet, bad knees (memory-quality 18). Gemma has such
//! a fact in front of her and does not use it. So a cloud model says once what it
//! means in daily life, and that goes beside the questions it matters to.
//!
//! The program alone decides what may leave the house: [`may_be_sent`].

use std::{convert::Infallible, time::Duration};

use tokio::time::Instant;

use crate::error_chain::error_chain;
use crate::features::assistant::{AssistantError, FactSorter, LimitExplainer};
use crate::features::internet::{Connectivity, InternetHandle};
use crate::storage::{FactsRepository, LimitNote, StorageError};

/// The most entries kept of each list.
const MAX_ENTRIES: usize = 16;
/// The longest entry, in bytes.
const MAX_ENTRY_BYTES: usize = 40;
const AVOID_LEAD: &str = "Avoid:";
const REMIND_LEAD: &str = "Remind:";
/// From a pass that had no internet to the next one, unless the facts change before.
const RETRY_AFTER: Duration = Duration::from_secs(300);
/// From a pass that failed to the next one. It doubles with each failure in a row, up
/// to [`RETRY_AFTER`]: until the note is there, an allergy is not warned about.
const RETRY_FAILED_AFTER: Duration = Duration::from_secs(5);
/// How long a question about himself waits for the note of a fact he has just told.
/// Sorting the fact and the cloud model take up to about this long together.
const NOTE_WAIT: Duration = Duration::from_secs(8);
/// An older fact without a note waits for the internet, and no question waits for that.
const NEW_FACT: Duration = Duration::from_secs(30);
const NOTE_POLL: Duration = Duration::from_millis(200);
/// This many digits in a row can be a code, a phone number or a card.
const DIGITS_OF_A_NUMBER: usize = 3;

/// A fact with one of these stays here.
const SECRETS: &[&str] = &[
    "password",
    "passwords",
    "passcode",
    "pin",
    "otp",
    "cvv",
    "login",
    "card",
    "cards",
    "credit",
    "debit",
    "bank",
    "account",
    "iban",
    "payment",
    "pay",
    "salary",
    "passport",
    "nric",
    "address",
    "phone",
    "email",
];
const HIMSELF: &[&str] = &["i", "i'm", "i've", "me", "my", "myself"];
/// Someone else a fact may be about.
const OTHERS: &[&str] = &[
    "he",
    "she",
    "they",
    "his",
    "her",
    "him",
    "their",
    "them",
    "who",
    "whose",
    "we",
    "our",
    "wife",
    "husband",
    "partner",
    "girlfriend",
    "boyfriend",
    "fiance",
    "fiancee",
    "mum",
    "mom",
    "mother",
    "dad",
    "father",
    "parents",
    "sister",
    "brother",
    "son",
    "daughter",
    "child",
    "children",
    "kid",
    "kids",
    "baby",
    "aunt",
    "uncle",
    "cousin",
    "niece",
    "nephew",
    "grandma",
    "grandpa",
    "grandmother",
    "grandfather",
    "friend",
    "friends",
    "colleague",
    "boss",
    "neighbour",
    "roommate",
    "flatmate",
    "cat",
    "dog",
];
/// The limits Gemma sorts wrongly at times ("I'm vegetarian" was "other").
const PLAIN_LIMITS: &[&str] = &[
    "allergic",
    "allergy",
    "intolerant",
    "vegetarian",
    "vegan",
    "pescatarian",
    "halal",
    "kosher",
    "coeliac",
    "celiac",
    "diabetic",
    "diabetes",
    "asthma",
];
/// Questions about eating that need no word for it.
const ASKS_TO_HAVE: &[&str] = &[
    "can i have",
    "may i have",
    "could i have",
    "should i have",
    "should i get",
    "for me",
];
/// Questions about whether something is good for him.
const ASKS_ABOUT_HIMSELF: &[&str] = &["for me", "can i", "may i", "could i", "should i", "shall i"];
/// A note that lists one of these is about food.
const FOOD_WORDS: &[&str] = &["eat", "food"];
/// What he may say for a thing a list has by its whole name.
const SHORT_NAMES: &[(&str, &str)] = &[("mayo", "mayonnaise")];
/// Words that say what kind of thing it is; what stands before them is its name.
const KINDS: &[&str] = &[
    "sauce", "dressing", "soup", "curry", "noodles", "salad", "stew", "bars",
];

/// Words that alone are no name: "pad thai" is not "Thai curry".
const NO_NAMES: &[&str] = &[
    "thai",
    "indian",
    "chinese",
    "japanese",
    "korean",
    "malay",
    "vietnamese",
    "african",
    "mexican",
    "italian",
    "french",
    "greek",
    "red",
    "green",
    "yellow",
    "white",
    "black",
    "brown",
    "hot",
    "sweet",
    "fresh",
    "fried",
    "creamy",
];

/// Whether a fact may be sent to a cloud model, alone: it is about him, names nobody,
/// and holds nothing of money, codes or where he can be reached. In doubt it is not,
/// and then it is only a fact.
pub(crate) fn may_be_sent(fact: &str) -> bool {
    let words = words(fact);
    let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
    let is_about_him = has(HIMSELF)
        || matches!(words.as_slice(), [the, user, ..] if the == "the" && user == "user");
    let has_number = fact
        .split(|letter: char| !letter.is_ascii_digit())
        .any(|digits| digits.len() >= DIGITS_OF_A_NUMBER);
    // A capital inside the sentence can be a name. "I" is none.
    let has_name = fact.split_whitespace().skip(1).any(|word| {
        let word = word.trim_start_matches(|letter: char| !letter.is_alphanumeric());
        word.starts_with(char::is_uppercase)
            && !HIMSELF.contains(&self::words(word).join(" ").as_str())
    });
    is_about_him
        && !has(OTHERS)
        && !has(SECRETS)
        && !has_number
        && !has_name
        && !fact.contains(['@', '/'])
}

/// Whether the words alone say that it is a limit.
fn is_plainly_a_limit(fact: &str) -> bool {
    words(fact)
        .iter()
        .any(|word| PLAIN_LIMITS.contains(&word.as_str()))
}

/// The two lists in a cloud model's reply, or an empty note when it is anything but
/// the two lines asked for. Untrusted: it can only become short plain names.
fn note_in(reply: &str) -> LimitNote {
    let lines: Vec<&str> = reply
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let [avoid, remind] = lines.as_slice() else {
        return LimitNote::default();
    };
    match (
        avoid.strip_prefix(AVOID_LEAD),
        remind.strip_prefix(REMIND_LEAD),
    ) {
        (Some(avoid), Some(remind)) => LimitNote {
            avoid: entries(avoid),
            remind: entries(remind),
        },
        _ => LimitNote::default(),
    }
}

fn entries(list: &str) -> Vec<String> {
    list.split(',')
        .map(|entry| entry.trim().trim_end_matches('.'))
        .filter(|entry| {
            !entry.is_empty()
                && entry.len() <= MAX_ENTRY_BYTES
                && entry
                    .chars()
                    .all(|letter| letter.is_alphabetic() || " -'’&".contains(letter))
        })
        .take(MAX_ENTRIES)
        .map(str::to_owned)
        .collect()
}

/// His limits, for `prompt`. "I'm allergic to eggs" and then "is mayonnaise good for
/// me?" came 8 s apart, before the note was there, and Gemma did not know (2026-12-31).
pub(crate) async fn limits_for(
    prompt: &str,
    facts: &FactsRepository,
) -> Result<Vec<(String, LimitNote)>, StorageError> {
    if asks_about_himself(&format!(" {} ", words(prompt).join(" "))) {
        let started = Instant::now();
        while started.elapsed() < NOTE_WAIT && has_new_limit_waiting(facts).await? {
            tokio::time::sleep(NOTE_POLL).await;
        }
    }
    facts.limits().await
}

/// Whether a fact he has just told has not been looked at yet.
pub(crate) async fn has_new_limit_waiting(facts: &FactsRepository) -> Result<bool, StorageError> {
    facts.has_new_without_limit_note(NEW_FACT).await
}

/// A question that touches a limit of his.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LimitedPrompt {
    /// The question as Gemma gets it, with the limits before it.
    pub(crate) prompt: String,
    /// What Jarvis says himself before her answer, when the question names something
    /// to avoid: her answer alone can be wrong about it.
    pub(crate) warning: Option<String>,
}

/// `prompt` with the limits it touches before it, or `None` when it touches none.
/// Beside the question Gemma uses a fact; at the start of the request she often did
/// not. What the question names from a list is told outright: handed the list, she
/// said that the first thing on it was not there.
pub(crate) fn with_limits(prompt: &str, limits: &[(String, LimitNote)]) -> Option<LimitedPrompt> {
    let asked = format!(" {} ", words(prompt).join(" "));
    let told: Vec<String> = limits
        .iter()
        .filter_map(|(fact, note)| told(&asked, fact.trim_end_matches('.'), note))
        .collect();
    (!told.is_empty()).then(|| LimitedPrompt {
        prompt: format!("({})\n{prompt}", told.join(" ")),
        warning: warning(&asked, limits),
    })
}

/// The sentence for what the question names, each thing once. "Is the timer running?"
/// is no question about bad knees, so what is not food needs a question about him.
fn warning(asked: &str, limits: &[(String, LimitNote)]) -> Option<String> {
    let mut avoid: Vec<&str> = Vec::new();
    for (_, note) in limits {
        if is_food(note) || asks_about_himself(asked) {
            for thing in named(asked, note) {
                if !avoid.contains(&thing) {
                    avoid.push(thing);
                }
            }
        }
    }
    (!avoid.is_empty()).then(|| {
        format!(
            "Careful, sir, {} {} on the list of things you should avoid.",
            avoid.join(" and "),
            is_or_are(&avoid)
        )
    })
}

/// What the question names from the list of one limit.
fn named<'a>(asked: &str, note: &'a LimitNote) -> Vec<&'a str> {
    note.avoid
        .iter()
        .filter(|thing| names(asked, thing))
        .map(String::as_str)
        .collect()
}

fn is_or_are(things: &[&str]) -> &'static str {
    if things.len() == 1 { "is" } else { "are" }
}

fn is_food(note: &LimitNote) -> bool {
    note.remind
        .iter()
        .any(|word| FOOD_WORDS.contains(&word.as_str()))
}

fn asks_about_himself(asked: &str) -> bool {
    ASKS_ABOUT_HIMSELF
        .iter()
        .any(|question| asked.contains(&format!(" {question} ")))
}

/// What one limit has to say to a question, if anything.
fn told(asked: &str, fact: &str, note: &LimitNote) -> Option<String> {
    let named = named(asked, note);
    if !named.is_empty() {
        return Some(format!(
            "The user told you: {fact}. So {} {} not okay for the user. Say so.",
            named.join(" and "),
            is_or_are(&named)
        ));
    }
    let asks_to_have = ASKS_TO_HAVE
        .iter()
        .any(|question| asked.contains(&format!(" {question} ")));
    let matters =
        (asks_to_have && is_food(note)) || note.remind.iter().any(|word| names(asked, word));
    matters.then(|| {
        format!(
            "Saved fact: {fact}. {AVOID_LEAD} {}. Answer with it in mind.",
            note.avoid.join(", ")
        )
    })
}

/// Whether `asked` names `name`, one or many of it, with or without its kind.
fn names(asked: &str, name: &str) -> bool {
    let name = words(name);
    let name = match name.as_slice() {
        [name @ .., kind]
            if KINDS.contains(&kind.as_str())
                && !name.iter().all(|word| NO_NAMES.contains(&word.as_str())) =>
        {
            name.join(" ")
        }
        whole => whole.join(" "),
    };
    let one = name.strip_suffix('s').unwrap_or(&name);
    !one.is_empty()
        && [one.to_owned(), format!("{one}s"), format!("{one}es")]
            .iter()
            .any(|name| asked.contains(&format!(" {name} ")))
}

/// The words in small letters, without punctuation around them.
fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .replace('’', "'")
        .split(|letter: char| letter.is_whitespace() || letter == '-')
        .map(|word| word.trim_matches(|letter: char| !letter.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .map(|word| {
            let whole = SHORT_NAMES.iter().find(|(short, _)| *short == word);
            whole.map_or(word, |(_, whole)| whole).to_owned()
        })
        .collect()
}

#[derive(Debug, thiserror::Error)]
enum LimitError {
    #[error("the facts could not be read or changed")]
    Storage(#[from] StorageError),
    #[error("a model did not answer")]
    Model(#[from] AssistantError),
}

/// Writes the note of each new fact, once. The only task that sends a fact out.
pub(crate) struct LimitNotes {
    pub(crate) facts: FactsRepository,
    pub(crate) sorter: FactSorter,
    pub(crate) explainer: LimitExplainer,
    pub(crate) internet: InternetHandle,
}

impl LimitNotes {
    /// Runs until dropped, which is safe: a note is stored whole or not at all.
    pub(crate) async fn run(self, warn: impl Fn(String)) -> Infallible {
        let mut changes = self.facts.changes();
        let mut after_failure = RETRY_FAILED_AFTER;
        loop {
            changes.borrow_and_update();
            let retry = match self.write_all().await {
                Ok(is_done) => {
                    after_failure = RETRY_FAILED_AFTER;
                    (!is_done).then_some(RETRY_AFTER)
                }
                Err(error) => {
                    warn(format!(
                        "Warning: a fact has no limit note yet: {}",
                        error_chain(&error)
                    ));
                    let after = after_failure;
                    after_failure = (after * 2).min(RETRY_AFTER);
                    Some(after)
                }
            };
            let changed = async {
                if changes.changed().await.is_err() {
                    std::future::pending::<()>().await;
                }
            };
            match retry {
                None => changed.await,
                // The return of the internet is seen at the next retry at the latest.
                Some(after) => {
                    let _ = tokio::time::timeout(after, changed).await;
                }
            }
        }
    }

    /// Looks at every fact without a note. `false` when some have to wait for the
    /// internet: a fact he saves offline is saved all the same.
    async fn write_all(&self) -> Result<bool, LimitError> {
        let mut is_done = true;
        for fact in self.facts.without_limit_note().await? {
            let is_a_limit = may_be_sent(&fact.text)
                && (is_plainly_a_limit(&fact.text) || self.sorter.is_a_limit(&fact.text).await?);
            let note = if !is_a_limit {
                LimitNote::default()
            } else if matches!(
                self.internet.state(),
                Connectivity::NoInternet | Connectivity::NoNetwork
            ) {
                is_done = false;
                continue;
            } else {
                note_in(&self.explainer.explain(&fact.text).await?)
            };
            self.facts.save_limit_note(fact.id, &note).await?;
        }
        Ok(is_done)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/memory/limits_tests.rs"]
mod tests;
