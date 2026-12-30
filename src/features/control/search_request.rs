//! Which prompts ask for a web search in so many words, and so must call a tool
//! (web-search 01). A question that merely needs the web is left to the model.

use super::command::after_the_name;
use super::fact_match::words;
use super::tool_request::{QUESTION_OPENERS, asks_the_calendar};

/// Ways of asking for something, before what is asked for.
const REQUEST_LEADS: &[&[&str]] = &[
    &["can", "you"],
    &["could", "you"],
    &["would", "you"],
    &["will", "you"],
    &["i", "want", "you", "to"],
    &["i", "need", "you", "to"],
];

/// How a request to search may start; what to search for follows.
const SEARCH_OPENINGS: &[&[&str]] = &[
    &["search", "the", "web", "for"],
    &["search", "online", "for"],
];

/// After "google", these make it the company or one of its services.
const NOT_GOOGLED: &[&str] = &["is", "was", "has", "calendar"];

/// Words that may follow "online" in "look up ... online".
const AFTER_ONLINE: &[&str] = &["now", "please", "jarvis"];

/// What he calls his calendar, after "my". The web does not hold it.
const CALENDAR_NAMES: &[&str] = &["calendar", "schedule", "diary", "agenda"];

/// Whether `prompt` asks for a web search in so many words. A request about the
/// calendar is none. The caller also checks that the run searches no memory and
/// that there is a tool to call.
pub(crate) fn asks_to_search(prompt: &str) -> bool {
    let Some(prompt) = after_the_name(prompt) else {
        return false;
    };
    let names_his_calendar = words(prompt)
        .windows(2)
        .any(|pair| pair[0] == "my" && CALENDAR_NAMES.contains(&pair[1].as_str()));
    !names_his_calendar
        && !asks_the_calendar(prompt)
        && prompt.split(['.', '?', '!']).any(is_a_search_request)
}

fn is_a_search_request(sentence: &str) -> bool {
    let words = words(sentence);
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let mut request = words.as_slice();
    loop {
        if let Some(rest) = REQUEST_LEADS
            .iter()
            .find_map(|lead| request.strip_prefix(*lead))
        {
            request = rest;
        } else if let Some((first, rest)) = request.split_first()
            && QUESTION_OPENERS.contains(first)
        {
            request = rest;
        } else {
            break;
        }
    }
    match request {
        ["google", next, ..] => !NOT_GOOGLED.contains(next),
        ["look", "up", rest @ ..] => ends_online(rest),
        _ => SEARCH_OPENINGS.iter().any(|opening| {
            request
                .strip_prefix(*opening)
                .is_some_and(|rest| !rest.is_empty())
        }),
    }
}

/// Whether `words` name something and then say "online".
fn ends_online(words: &[&str]) -> bool {
    let end = words
        .iter()
        .rposition(|word| !AFTER_ONLINE.contains(word))
        .map_or(0, |last| last + 1);
    matches!(&words[..end], [_, .., "online"])
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/search_request_tests.rs"]
mod tests;
