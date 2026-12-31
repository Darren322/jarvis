//! Asking before a web search that might send something private, and the search
//! the model only promised (web-search 03). Code decides both, never the model.

use std::time::Duration;

use tokio::time::Instant;

use super::fact_match::words;
use super::search_request::{asks_to_search, may_search_for};
use super::tool_request::asks_the_calendar;

/// What Jarvis asks before he sends a sentence that might be private.
pub(crate) const SEARCH_QUESTION: &str =
    "That sounds personal, sir. Shall I search the web for it?";
/// Said to a "no".
pub(crate) const NO_SEARCH_LINE: &str = "Okay, no search, sir.";
/// How long after the question a "yes" still sends the sentence.
pub(super) const ANSWER_WINDOW: Duration = Duration::from_secs(2 * 60);

/// What a run may do with the sentence Darren said, if a search is wanted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SearchConsent {
    Send,
    /// Nothing is sent until Darren says yes to [`SEARCH_QUESTION`].
    AskFirst,
    /// Not sent, and not asked about: the web does not hold it.
    StayHome,
}

/// Whether `prompt` may be sent to a search engine. `facts` are the saved facts,
/// `None` when they could not be read, so that no name in it can be ruled out.
pub(crate) fn search_consent(prompt: &str, facts: Option<&[&str]>) -> SearchConsent {
    if asks_to_search(prompt) {
        SearchConsent::Send
    } else if asks_the_calendar(prompt) {
        SearchConsent::StayHome
    } else if !may_search_for(prompt) || facts.is_none_or(|facts| holds_a_name(prompt, facts)) {
        SearchConsent::AskFirst
    } else {
        SearchConsent::Send
    }
}

/// Capitalised words of a fact that are no name.
#[rustfmt::skip]
const NOT_NAMES: &[&str] = &[
    "a", "an", "and", "the", "i'm", "i've", "i'd", "i'll", "my", "mine", "me", "we", "our",
    "he", "she", "his", "her", "they", "their", "it", "its", "is", "are", "am", "has", "have",
    "user", "name", "favourite", "favorite", "likes", "like", "loves", "prefers", "dislikes",
    "lives", "works", "studies", "usually", "always", "never", "sometimes", "every", "on", "in",
    "at", "for", "to", "of", "with", "not", "no", "when", "jarvis", "sir",
    "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday",
    "january", "february", "march", "april", "may", "june", "july", "august", "september",
    "october", "november", "december",
];

/// After these a name is a place: "in Korea" is no friend, though a fact names it.
const BEFORE_A_PLACE: &[&str] = &["in", "near", "around"];

/// Whether `prompt` says a name that is in one of `facts`, other than as a place. A
/// name is a capitalised word of a fact, so one he never told Jarvis cannot be seen.
fn holds_a_name(prompt: &str, facts: &[&str]) -> bool {
    let said = words(prompt);
    let is_said = |name: &String| {
        said.iter().enumerate().any(|(at, word)| {
            let before = at.checked_sub(1).map(|before| said[before].as_str());
            word == name && !before.is_some_and(|before| BEFORE_A_PLACE.contains(&before))
        })
    };
    facts
        .iter()
        .flat_map(|fact| {
            fact.split(|character: char| {
                !(character.is_alphanumeric() || matches!(character, '\'' | '’'))
            })
        })
        .filter(|word| word.starts_with(char::is_uppercase))
        .flat_map(words)
        .any(|name| {
            name.chars().count() > 1 && !NOT_NAMES.contains(&name.as_str()) && is_said(&name)
        })
}

/// The sentence a question waits on. Only memory holds it: it is never written
/// to the database, a log or a trace, so it has no `Debug`.
pub(crate) struct WaitingSearch {
    sentence: String,
    until: Instant,
}

impl WaitingSearch {
    /// For `sentence`, asked about now.
    pub(crate) fn new(sentence: String) -> Self {
        Self {
            sentence,
            until: Instant::now() + ANSWER_WINDOW,
        }
    }

    /// The sentence, for an answer that came in time.
    pub(crate) fn answered(self) -> Option<String> {
        (Instant::now() < self.until).then_some(self.sentence)
    }
}

/// How the model says that it will look something up.
const WILL_LEADS: &[&[&str]] = &[
    &["i", "will"],
    &["i'll"],
    &["let", "me"],
    &["i", "am", "going", "to"],
    &["i'm", "going", "to"],
];
/// How it says that it could: a promise only when it says what.
const CAN_LEADS: &[&[&str]] = &[&["i", "can"], &["i", "could"]];
/// Words that may stand between such a lead and its verb.
const FILLERS: &[&str] = &[
    "certainly",
    "definitely",
    "surely",
    "also",
    "just",
    "quickly",
    "now",
    "go",
    "and",
    "first",
];
/// What a sentence about something at home names; no search would answer it.
const AT_HOME: &[&str] = &[
    "timer", "timers", "reminder", "calendar", "schedule", "diary", "agenda", "screen", "pi",
    "status", "memory", "memories", "notes",
];
/// What "look ... up" and its like point back to.
const THAT: &[&str] = &["that", "this", "it", "them", "those"];

/// Whether `reply` promises to look something up on the web, in the words the model
/// was seen to use. A reply that ends by asking him something is a question, and
/// a promise on a condition ("if you like") is none.
pub(crate) fn promises_a_search(reply: &str) -> bool {
    !reply.trim_end().ends_with('?')
        && reply
            .split_inclusive(['.', '!', '?'])
            .filter(|sentence| !sentence.ends_with('?'))
            .any(sentence_promises)
}

fn sentence_promises(sentence: &str) -> bool {
    let words = words(sentence);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    if words
        .iter()
        .any(|word| *word == "if" || AT_HOME.contains(word))
    {
        return false;
    }
    (0..words.len()).any(|start| {
        let said = &words[start..];
        verb_after(said, WILL_LEADS).is_some_and(will_look)
            || verb_after(said, CAN_LEADS).is_some_and(can_look_it_up)
    })
}

/// What `said` holds from its verb on, when it starts with one of `leads`.
fn verb_after<'a>(said: &'a [&'a str], leads: &[&[&'static str]]) -> Option<&'a [&'a str]> {
    let rest = leads.iter().find_map(|lead| said.strip_prefix(*lead))?;
    let verb = rest.iter().position(|word| !FILLERS.contains(word))?;
    Some(&rest[verb..])
}

/// What follows "I will": any way of looking something up.
fn will_look(rest: &[&str]) -> bool {
    match rest {
        ["check", next @ ..] => !matches!(next.first(), Some(&("in" | "back"))),
        ["search" | "google", ..] => true,
        ["look", "up" | "into" | "online", ..] | ["find", "out", ..] => true,
        ["look", what, "up", ..] | ["find", what, "out", ..] => THAT.contains(what),
        _ => false,
    }
}

/// What follows "I can": only what says which thing, so that "I can search the web
/// for you", said of himself, is none.
fn can_look_it_up(rest: &[&str]) -> bool {
    match rest {
        ["look" | "check" | "find" | "search", what, ..] if THAT.contains(what) => true,
        ["look", "up" | "into", what, ..] => *what != "anything",
        ["search", "the", "web" | "internet", "for", what, ..]
        | ["search", "online", "for", what, ..]
        | ["search", "for", what, ..] => !matches!(*what, "you" | "your" | "anything"),
        _ => false,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/search_question_tests.rs"]
mod tests;
