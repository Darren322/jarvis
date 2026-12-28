//! Which prompts must call a tool.
//!
//! With any fact saved, Gemma answers some questions from nothing instead of
//! calling the tool that knows ("It's 10:45 AM.", measured on the Pi on
//! 2026-12-28; current-time ticket 02). These prompts run with
//! [`crate::features::assistant::ToolUse::Required`]. That forces *a* call and
//! never says which, so a prompt that needs no tool must not match: "It's time to
//! go to bed" would propose a timer.

use super::fact_match::words;

/// Questions the Pi's clock answers, as [`words`] leaves them (lowercase, no
/// punctuation, no "'s": "what's the time" is "what the time").
const CLOCK_QUESTIONS: &[&str] = &[
    "what time is it",
    "what time it is",
    "what is the time",
    "what the time",
    "whats the time",
    "what the time is",
    "tell me the time",
    "do you have the time",
    "the current time",
    "what day is it",
    "what day it is",
    "what day is today",
    "what day of the week is it",
    "what is the day",
    "what the day",
    "what is the date",
    "what the date",
    "whats the date",
    "what the date is",
    "what date is it",
    "what date is today",
    "tell me the date",
    "today date",
    "the current date",
    "what month is it",
    "what year is it",
    "what day is it tomorrow",
    "what day is tomorrow",
    "what day will it be tomorrow",
    "what day of the week is it tomorrow",
    "what is the date tomorrow",
    "what the date tomorrow",
    "whats the date tomorrow",
    "what date is it tomorrow",
    "what date is tomorrow",
    "tomorrow date",
    "the date and time",
    "the time and date",
];

/// General questions about the Pi's health, in the same form. Questions about
/// disk space, RAM and uptime called `system_status` unforced, so they are not here.
const PI_STATUS_QUESTIONS: &[&str] = &[
    "how is the pi",
    "how the pi",
    "hows the pi",
    "how is the pi doing",
    "how the pi doing",
    "hows the pi doing",
    "how the pi is doing",
    "how hot is the pi",
    "is the pi ok",
    "is the pi okay",
];

/// Words that may follow a question without changing it. Anything else does
/// change it: "what time is it in Tokyo" is not for the Pi's clock. "Tomorrow" is not
/// one of these, because only the date questions can be asked about it.
const TRAILING_WORDS: &[&str] = &["now", "right", "today", "please", "jarvis"];

/// Whether `prompt` asks for something only a tool can answer or do.
pub(crate) fn must_call_tool(prompt: &str) -> bool {
    mentions_timer(prompt) || prompt.split(['.', '?', '!']).any(asks_the_clock_or_the_pi)
}

/// A whole-word match on "timer" or "timers" in any case.
fn mentions_timer(text: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .any(|word| word.eq_ignore_ascii_case("timer") || word.eq_ignore_ascii_case("timers"))
}

/// Whether `sentence` ends with one of the questions, give or take
/// [`TRAILING_WORDS`]. What comes before is free ("do you know what time it is"):
/// speech-to-text often mishears "Jarvis".
fn asks_the_clock_or_the_pi(sentence: &str) -> bool {
    let words: Vec<String> = words(sentence)
        .into_iter()
        .filter(|word| word != "raspberry")
        .collect();
    let mut rest = words.as_slice();
    loop {
        if CLOCK_QUESTIONS
            .iter()
            .chain(PI_STATUS_QUESTIONS)
            .any(|question| ends_with(rest, question))
        {
            return true;
        }
        match rest.split_last() {
            Some((last, before)) if TRAILING_WORDS.contains(&last.as_str()) => rest = before,
            _ => return false,
        }
    }
}

fn ends_with(words: &[String], question: &str) -> bool {
    let mut words = words.iter().rev();
    question
        .split(' ')
        .rev()
        .all(|expected| words.next().is_some_and(|word| word == expected))
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/tool_request_tests.rs"]
mod tests;
