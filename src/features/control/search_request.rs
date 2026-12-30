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

/// Words of a sentence about his own life, which stays at home.
const HIS_OWN: &[&str] = &[
    "my",
    "mine",
    "our",
    "ours",
    "mum",
    "mom",
    "mummy",
    "mommy",
    "mama",
    "mother",
    "dad",
    "daddy",
    "papa",
    "father",
    "birthday",
    "birthdays",
    "anniversary",
    "appointment",
    "appointments",
];

/// Whether what he said may be sent to a search engine, whatever the model picks
/// (web-search W10): not a question about his calendar, nor one with a word of
/// [`HIS_OWN`], unless he asks for the search in so many words. A name alone is
/// not seen.
pub(crate) fn may_search_for(prompt: &str) -> bool {
    asks_to_search(prompt)
        || !asks_the_calendar(prompt)
            && !words(prompt)
                .iter()
                .any(|word| HIS_OWN.contains(&word.as_str()))
}

/// What "how much is ..." may ask about at home: this is no price.
const NO_PRICE: &[&str] = &[
    "memory", "ram", "disk", "space", "storage", "battery", "time", "left", "timer", "timers",
    "plus", "minus", "times", "percent", "you", "jarvis", "pi", "that", "this", "it",
];

/// How a question about what there is somewhere starts.
const PLACE_OPENERS: &[&str] = &[
    "what",
    "where",
    "which",
    "any",
    "anything",
    "things",
    "places",
    "recommend",
    "best",
];
/// What one does somewhere.
const PLACE_VERBS: &[&str] = &[
    "do", "see", "visit", "eat", "go", "stay", "buy", "try", "drink",
];
/// After "in", these are no place: "in the meeting", "in case".
const NO_PLACE: &[&str] = &[
    "the", "a", "an", "case", "this", "that", "it", "general", "jarvis",
];

/// How else it starts: "show me what to do in Korea", "is there anything fun in".
const MORE_OPENERS: &[&str] = &["what's", "tell", "show", "is", "are"];
const FUN: &[&str] = &["fun", "famous", "popular"];

/// "What are some things I can do in Korea?", "tell me what's fun in Korea".
fn asks_what_is_there(words: &[&str]) -> bool {
    let words = REQUEST_LEADS
        .iter()
        .find_map(|lead| words.strip_prefix(*lead))
        .unwrap_or(words);
    let does = words.windows(3).any(|three| {
        PLACE_VERBS.contains(&three[2])
            && matches!(
                three[..2],
                ["i" | "we", "can" | "could" | "should"]
                    | ["can" | "could" | "should", "i" | "we"]
                    | [
                        "things" | "places" | "anything" | "somewhere" | "what" | "where",
                        "to"
                    ]
            )
    });
    let somewhere = words
        .windows(2)
        .any(|pair| matches!(pair[0], "in" | "near" | "around") && !NO_PLACE.contains(&pair[1]));
    let is_fun = words.iter().any(|word| FUN.contains(word));
    words.first().is_some_and(|first| {
        let opens = PLACE_OPENERS.contains(first);
        (opens || MORE_OPENERS.contains(first)) && (does || is_fun)
    }) && somewhere
}

/// Whether `prompt` asks what there is to do somewhere, for a price, for opening
/// hours, news or a winner, which only the web knows. Gemma promised to look them up,
/// or said "I found", and called nothing (measured on the real model on 2026-12-30),
/// so the caller forces a call, under the same conditions as for [`asks_to_search`].
pub(crate) fn needs_the_web(prompt: &str) -> bool {
    may_search_for(prompt) && only_the_web_knows(prompt)
}

/// The words of [`needs_the_web`] alone, whether or not they may be sent: what
/// stays at home is asked about instead (web-search 03).
pub(crate) fn only_the_web_knows(prompt: &str) -> bool {
    let Some(asked) = after_the_name(prompt) else {
        return false;
    };
    asked.split(['.', '?', '!']).any(|sentence| {
        let words = words(sentence);
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let start = words
            .iter()
            .position(|word| !QUESTION_OPENERS.contains(word))
            .unwrap_or(words.len());
        let is_open = |word: &&str| matches!(*word, "open" | "closed");
        if asks_what_is_there(&words[start..]) {
            return true;
        }
        match &words[start..] {
            ["how", "much", "is" | "are" | "does" | "do", rest @ ..] => {
                !rest.is_empty() && !rest.iter().any(|word| NO_PRICE.contains(word))
            }
            // "Is the Louvre open on Mondays?", but not "is it open?".
            ["is" | "are", "the", _, rest @ ..] => rest.iter().any(is_open),
            ["any", "news", ..] | ["who", "won", ..] => true,
            ["when" | "what", rest @ ..] => {
                rest.contains(&"news")
                    || rest.windows(2).any(|pair| pair == ["opening", "hours"])
                    || rest.contains(&"does")
                        && matches!(rest.last(), Some(&("open" | "close" | "cost")))
            }
            _ => false,
        }
    })
}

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
