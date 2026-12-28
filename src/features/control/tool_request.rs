//! Which prompts must call a tool, and which are only remarks.
//!
//! With any fact saved, Gemma answers some questions from nothing instead of
//! calling the tool that knows ("It's 10:45 AM.", measured on the Pi on
//! 2026-12-28; current-time ticket 02). These prompts run with
//! [`crate::features::assistant::ToolUse::Required`]. That forces *a* call and
//! never says which, so a prompt that needs no tool must not match: "It's time to
//! go to bed" would propose a timer.
//!
//! That sentence has the opposite trouble: left alone, Gemma answers "I have set a
//! timer" and sets none, even with `set_timer` taken away (timers 10). It is sent as
//! a [`crate::features::assistant::ToolUse::Remark`].

use std::ops::Range;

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

/// Words that may come before "time to" in a remark: "Okay Jarvis, I think it's
/// about time to go". Any other word changes it: "the best time to visit Japan".
const REMARK_OPENERS: &[&str] = &[
    "jarvis", "hey", "ok", "okay", "right", "alright", "well", "so", "oh", "and", "now", "then",
    "i", "think", "guess", "it", "its", "is", "about", "almost", "nearly", "finally",
];

/// The most words another clause may add to a remark ("I'm tired, time to sleep").
/// A longer one may ask for something, which the remark's note would drown out.
const MAX_ASIDE_WORDS: usize = 2;

/// Numbers as speech-to-text may spell them, for "in twenty-five minutes".
const NUMBER_WORDS: &[&str] = &[
    "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve",
    "fifteen", "twenty", "thirty", "forty", "fifty", "sixty", "ninety",
];

/// Smaller amounts, which are numbers only before a unit ("in half an hour").
const SMALL_AMOUNTS: &[&str] = &["a", "an", "one", "half"];

const LENGTH_UNITS: &[&str] = &["minute", "minutes", "hour", "hours"];

/// Words of a clock time beside its number.
const CLOCK_WORDS: &[&str] = &["am", "pm", "noon", "midnight", "oclock", "o'clock"];

/// What a prompt built around "time to ..." or "time for ..." is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TimeTo {
    /// "Time to sleep": nothing is asked for.
    Remark,
    /// "In 25 minutes, time to do work" or "At 11 pm, time to sleep": a reminder is
    /// asked for.
    AtAGivenTime,
}

/// Whether `prompt` asks for something only a tool can answer or do.
pub(crate) fn must_call_tool(prompt: &str) -> bool {
    mentions_timer(prompt)
        || prompt.split(['.', '?', '!']).any(asks_the_clock_or_the_pi)
        || time_to(prompt) == Some(TimeTo::AtAGivenTime)
}

/// Whether `prompt` only says that it is time for something, and asks for nothing.
/// Check [`must_call_tool`] first.
pub(crate) fn is_time_remark(prompt: &str) -> bool {
    time_to(prompt) == Some(TimeTo::Remark)
}

/// `None` for a question, for a prompt that says more than [`MAX_ASIDE_WORDS`] beside
/// the "time to" clause, and for one that names a time in any way but "in N minutes",
/// "in N hours" or "at" a clock time: the model decides about those, as about any
/// other prompt.
fn time_to(prompt: &str) -> Option<TimeTo> {
    if prompt.contains('?') {
        return None;
    }
    let mut kind = TimeTo::Remark;
    let mut says_time_to = false;
    // Speech-to-text writes "11 p.m."; its dots end no clause.
    let prompt = prompt
        .to_lowercase()
        .replace("a.m", "am")
        .replace("p.m", "pm");
    for clause in prompt.split(['.', '!', ',', ';']) {
        let mut clause = words(clause);
        if let Some(given) = length_from_now(&clause).or_else(|| clock_time(&clause)) {
            clause.drain(given);
            kind = TimeTo::AtAGivenTime;
        }
        if clause.iter().any(|word| names_a_time(word)) {
            return None;
        }
        if opens_with_time_to(&clause) {
            says_time_to = true;
        } else if clause.len() > MAX_ASIDE_WORDS {
            return None;
        }
    }
    says_time_to.then_some(kind)
}

/// Where `clause` says "in N minutes" or "in N hours".
fn length_from_now(clause: &[String]) -> Option<Range<usize>> {
    let start = clause.iter().position(|word| word == "in")?;
    let amount = clause[start + 1..]
        .iter()
        .take_while(|word| is_number(word) || SMALL_AMOUNTS.contains(&word.as_str()))
        .count();
    let unit = start + 1 + amount;
    if amount == 0 || !LENGTH_UNITS.contains(&clause.get(unit)?.as_str()) {
        return None;
    }
    let end = unit + 1;
    let and_a_half = clause[end..]
        .iter()
        .take(3)
        .map(String::as_str)
        .eq(["and", "a", "half"]);
    Some(start..if and_a_half { end + 3 } else { end })
}

/// Where `clause` says "at 11 pm", "at 7:30", "at eleven o'clock" or "at noon".
fn clock_time(clause: &[String]) -> Option<Range<usize>> {
    let start = clause.iter().position(|word| word == "at")?;
    let length = clause[start + 1..]
        .iter()
        .take_while(|word| {
            is_number(word) || *word == "one" || CLOCK_WORDS.contains(&word.as_str())
        })
        .count();
    (length > 0).then_some(start..start + 1 + length)
}

fn names_a_time(word: &str) -> bool {
    is_number(word)
        || LENGTH_UNITS.contains(&word)
        || CLOCK_WORDS.contains(&word)
        || matches!(word, "second" | "seconds")
}

fn is_number(word: &str) -> bool {
    word.starts_with(|first: char| first.is_ascii_digit()) || NUMBER_WORDS.contains(&word)
}

/// Whether `clause` is "time to ..." or "time for ..." after nothing but
/// [`REMARK_OPENERS`]. "Is it time to go" is a question, with or without its mark.
fn opens_with_time_to(clause: &[String]) -> bool {
    let Some(time) = clause.iter().position(|word| word == "time") else {
        return false;
    };
    let (before, after) = clause.split_at(time);
    before
        .iter()
        .all(|word| REMARK_OPENERS.contains(&word.as_str()))
        && !before
            .windows(2)
            .any(|pair| pair[0] == "is" && pair[1] == "it")
        && matches!(after, [_, joiner, _, ..] if joiner == "to" || joiner == "for")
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
