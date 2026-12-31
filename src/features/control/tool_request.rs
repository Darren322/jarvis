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

/// Questions about the Pi's state, in the same form. "Your uptime" and "how much
/// RAM is free" called `system_status` unforced at first, and stopped with facts
/// saved: "I will run a status check now", and no call.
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
    "how fast are you",
    "how fast do you answer",
    "how long do you take to answer",
    "how long does it take you to answer",
    "your uptime",
    "the uptime",
    "the pi uptime",
    "how much ram is free",
    "how much ram is left",
    "how much ram are you using",
    "how much memory is free",
    "how much memory is left",
    "how much disk space is free",
    "how much disk space is left",
    "how much storage is free",
    "how much storage is left",
    "the cpu temperature",
    "your cpu temperature",
    "the cpu load",
    "your cpu load",
];

/// Questions about the timers that do not name them, in the same form. With one
/// running, Gemma answered "how long is left" with "I do not have any timers set".
const TIMER_QUESTIONS: &[&str] = &[
    "how long is left",
    "how long left",
    "how much time is left",
    "how much time left",
    "how long do i have left",
    "how much time do i have left",
    "how long have i got left",
    "how much time have i got left",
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

/// Words that may come before a question about the calendar without changing it.
pub(super) const QUESTION_OPENERS: &[&str] = &[
    "jarvis", "hey", "hi", "ok", "okay", "so", "and", "oh", "um", "well", "right", "alright",
    "please",
];

/// Ways of asking that lead into the question proper.
const QUESTION_LEADS: &[&str] = &[
    "can you tell me",
    "could you tell me",
    "do you know",
    "tell me",
];

/// How a question that names the calendar itself may start.
const CALENDAR_STARTS: &[&str] = &[
    "what", "when", "where", "anything", "is", "are", "am", "do", "does", "how", "show", "read",
    "check", "any",
];

/// What the calendar may be called, after "my" or "the".
const CALENDAR_NAMES: &[&str] = &["calendar", "schedule", "diary", "agenda"];

/// Questions that are about the calendar when only a time follows them: "what's
/// on tonight", not "what's on TV tonight".
const BEFORE_A_TIME: &[&str] = &[
    "what on",
    "what is on",
    "anything on",
    "is there anything on",
    "do i have anything",
    "have i got anything",
    "what do i have",
    "what have i got",
    "what am i doing",
    "am i doing anything",
    "do i have plans",
    "do i have any plans",
    "have i got any plans",
    "what are my plans",
    "what my plans",
];

/// Questions that are about the calendar when a time is named anywhere after them.
const FREE_OR_BUSY: &[&str] = &["am i free", "am i busy"];

/// Questions that are complete with no time named: "am I free later?", not "am I
/// free to go?" and not "what have I got on my list?".
const COMPLETE_WITHOUT_A_DAY: &[&str] = &[
    "am i free",
    "am i busy",
    "what have i got on",
    "what do i have on",
];

/// Who or what an appointment is with, said without the word "appointment".
/// These are not [`EVENT_NOUNS`], which would also take "do I have a doctor?",
/// so the whole question must have one of the two shapes below.
const VISITS: &[&str] = &[
    "dentist",
    "doctor",
    "doctors",
    "optician",
    "physio",
    "vet",
    "barber",
    "hairdresser",
    "car service",
];

/// Before a visit: "when do I see the doctor?".
const WHEN_IS_A_VISIT: &[&str] = &[
    "when my",
    "when the",
    "when is my",
    "when is the",
    "when do i see my",
    "when do i see the",
];

/// Before a visit, with a day after it: "where is the dentist?" asks for an address.
const WHERE_IS_A_VISIT: &[&str] = &["where my", "where is my"];

/// Words that may end a "when" question about a visit without naming a time.
const VISIT_FILLERS: &[&str] = &["next", "again", "please", "jarvis"];

/// Questions that are about the calendar when an event is named after them.
const BEFORE_AN_EVENT: &[&str] = &[
    "when",
    "where",
    "what time",
    "what day",
    "do i have a",
    "do i have an",
    "do i have any",
    "have i got a",
    "have i got any",
    "when do i have",
    "what is my next",
    "what my next",
];

/// How a question about when something is starts.
const ASKS_WHEN: &[&str] = &[
    "when",
    "what day",
    "what time",
    "what date",
    "which day",
    "which date",
];

/// Words of such a question that name no event.
#[rustfmt::skip]
const NAMES_NO_EVENT: &[&str] = &[
    "a", "an", "the", "my", "our", "your", "his", "her", "their", "its", "i", "we", "you", "he",
    "she", "they", "it", "that", "this", "there", "one", "some", "any", "all",
    "is", "are", "am", "be", "being", "do", "does", "will", "would", "can", "could", "shall",
    "should", "may", "might", "must", "have", "has", "need", "supposed",
    "to", "at", "in", "on", "of", "for", "with", "from", "by", "and", "or", "so", "about", "up",
    "off", "out", "over",
    "next", "again", "first", "then", "now", "please", "jarvis", "sir", "actually", "exactly",
    "time", "day", "date",
    "go", "goes", "going", "come", "comes", "coming", "get", "gets", "getting", "see", "seeing",
    "leave", "leaves", "leaving", "arrive", "arrives", "arriving", "start", "starts",
    "starting", "begin", "begins", "beginning", "end", "ends", "ending", "finish", "finishes",
    "land", "lands", "landing", "depart", "departs", "departing", "board", "boards",
    "boarding", "happen", "happens", "happening", "take", "takes", "taking", "due", "booked",
    "scheduled", "planned", "pick", "picking", "drop", "meet", "visit", "visiting",
];

/// Beside [`EVENT_NOUNS`] and [`MEALS`], what else is only a kind of event.
const OTHER_KINDS: &[&str] = &[
    "birthday", "call", "trip", "train", "bus", "car", "hotel", "drinks", "coffee",
];

/// The months that are only ever months. See [`BEFORE_MAY`] for the other one.
const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

/// The days of a month as speech-to-text may spell them, after "the" or a month.
/// The words before "first" in "twenty first" are [`NUMBER_WORDS`].
const DAY_ORDINALS: &[&str] = &[
    "first",
    "second",
    "third",
    "fourth",
    "fifth",
    "sixth",
    "seventh",
    "eighth",
    "ninth",
    "tenth",
    "eleventh",
    "twelfth",
    "thirteenth",
    "fourteenth",
    "fifteenth",
    "sixteenth",
    "seventeenth",
    "eighteenth",
    "nineteenth",
    "twentieth",
    "thirtieth",
];

/// "May" is the month after one of these or beside a number: not in "may I".
const BEFORE_MAY: &[&str] = &["in", "of", "on", "this", "next", "for", "until"];

/// Words for one event. A meal is not one by itself (see [`MEALS`]).
const EVENT_NOUNS: &[&str] = &[
    "meeting",
    "meetings",
    "appointment",
    "appointments",
    "event",
    "events",
    "flight",
    "flights",
    "interview",
    "haircut",
    "reservation",
    "booking",
    "class",
    "lesson",
    "lecture",
    "exam",
    "party",
    "wedding",
    "concert",
];

/// A meal is an event after "next" or "birthday": "mum's birthday dinner".
const MEALS: &[&str] = &["breakfast", "brunch", "lunch", "dinner"];

/// Words that say when: a day, a part of one, or a longer stretch.
const TIMES: &[&str] = &[
    "today",
    "tonight",
    "tomorrow",
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
    "morning",
    "afternoon",
    "evening",
    "week",
    "weekend",
    "month",
    "year",
];

/// Words that may stand beside [`TIMES`] in a phrase that says only when.
const TIME_JOINERS: &[&str] = &[
    "this", "next", "on", "in", "of", "the", "at", "for", "coming", "later", "now", "please",
    "jarvis",
];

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
        || prompt.split(['.', '?', '!']).any(asks_clock_pi_or_timers)
        || time_to(prompt) == Some(TimeTo::AtAGivenTime)
}

/// Whether `prompt` asks what is on the calendar. Gemma answers some of these
/// with "I do not have access to your personal calendar" (calendar 03).
///
/// A sentence counts by how it starts, so "did I tell you when my dentist
/// appointment is" does not. It forces nothing by itself: the caller also checks
/// that the tool is there and that the prompt searches no memory.
pub(crate) fn asks_the_calendar(prompt: &str) -> bool {
    !mentions_timer(prompt) && prompt.split(['.', '?', '!']).any(is_a_calendar_question)
}

/// The words that name the event in a prompt that asks when something to come is,
/// for `calendar` to search by (memory-quality 16). `None` for any other prompt.
/// Empty when it asks when and names nothing.
///
/// They are Darren's own words, not the model's `about`: left to it, "when am I
/// flying to Osaka?" may be searched as "flying", which no title holds.
pub(crate) fn asked_when(prompt: &str) -> Option<Vec<String>> {
    if must_call_tool(prompt) {
        return None;
    }
    let sentences = prompt.split(['.', '?', '!']).map(question_of);
    let (asked, rest) = sentences
        .filter_map(|question| {
            let rest = ASKS_WHEN
                .iter()
                .find_map(|opening| after(&question, opening))?
                .to_vec();
            Some((question, rest))
        })
        .next()?;
    if asks_about_the_past(&asked) || names_a_year(&asked) {
        return None;
    }
    Some(
        (0..rest.len())
            .filter(|&at| !is_time_word(&rest, at))
            .map(|at| event_word(&rest[at]))
            .filter(|word| !NAMES_NO_EVENT.contains(word))
            .map(str::to_owned)
            .collect(),
    )
}

/// The word a calendar title has for what `word` says is done.
fn event_word(word: &str) -> &str {
    match word {
        "fly" | "flies" | "flying" => "flight",
        "marry" | "marries" | "married" | "marrying" => "wedding",
        _ => word,
    }
}

/// Whether `word` only says what kind of event one is, as "flight" does.
pub(crate) fn is_a_kind_of_event(word: &str) -> bool {
    [EVENT_NOUNS, MEALS, OTHER_KINDS]
        .iter()
        .any(|kinds| kinds.contains(&word))
}

/// A sentence as [`words`], from where the question in it starts.
fn question_of(sentence: &str) -> Vec<String> {
    let words: Vec<String> = words(sentence)
        .into_iter()
        .map(|word| match word.as_str() {
            "whats" => "what".to_owned(),
            "whens" => "when".to_owned(),
            "wheres" => "where".to_owned(),
            _ => word,
        })
        .collect();
    let mut question = words.as_slice();
    loop {
        if let Some(rest) = QUESTION_LEADS.iter().find_map(|lead| after(question, lead)) {
            question = rest;
        } else if let Some((first, rest)) = question.split_first()
            && QUESTION_OPENERS.contains(&first.as_str())
        {
            question = rest;
        } else {
            break;
        }
    }
    question.to_vec()
}

fn is_a_calendar_question(sentence: &str) -> bool {
    let question = question_of(sentence);
    let question = question.as_slice();
    if asks_about_the_past(question) || names_a_year(question) {
        return false;
    }
    names_the_calendar(question)
        || BEFORE_A_TIME
            .iter()
            .filter_map(|opening| after(question, opening))
            .any(says_only_when)
        || FREE_OR_BUSY
            .iter()
            .filter_map(|opening| after(question, opening))
            .any(names_a_day)
        || COMPLETE_WITHOUT_A_DAY
            .iter()
            .filter_map(|opening| after(question, opening))
            .any(adds_only_when)
        || BEFORE_AN_EVENT
            .iter()
            .filter_map(|opening| after(question, opening))
            .any(names_an_event)
        || asks_about_a_visit(question)
        || asks_how_it_looks(question)
}

/// Whether a forced call would do worse than leaving the model to answer, as
/// `calendar` reads from today on. "Did" asks what was said or done. "Was" and
/// "were" are about the past, and with no "yesterday" to hand on, "when was my
/// last meeting?" would be answered with the next one. "Last March" would be
/// answered with the coming one.
fn asks_about_the_past(words: &[String]) -> bool {
    let has = |wanted: &str| words.iter().any(|word| word == wanted);
    has("did")
        || (has("was") || has("were")) && !has("yesterday")
        || words.windows(2).any(|pair| {
            let stretch = pair[1].as_str();
            pair[0] == "last"
                && (matches!(stretch, "week" | "weekend" | "month" | "year" | "may")
                    || MONTHS.contains(&stretch))
        })
}

/// A year such as 2028, which `calendar` takes none of: it would answer about the
/// coming month or date. After "at", the number is a clock time.
fn names_a_year(words: &[String]) -> bool {
    let is_year = |word: &str| {
        word.len() == 4
            && (word.starts_with("19") || word.starts_with("20"))
            && word.bytes().all(|byte| byte.is_ascii_digit())
    };
    (0..words.len()).any(|at| is_year(&words[at]) && (at == 0 || words[at - 1] != "at"))
}

/// Whether the word at `at` says when: a day or a longer stretch, a month, or
/// the number of a date.
fn is_time_word(words: &[String], at: usize) -> bool {
    let word = words[at].as_str();
    TIMES.contains(&word)
        || MONTHS.contains(&word)
        || is_ordinal(word)
        || is_the_month_may(words, at)
        || is_day_number(words, at)
}

/// "May" after one of [`BEFORE_MAY`] or beside a number.
fn is_the_month_may(words: &[String], at: usize) -> bool {
    words[at] == "may"
        && (words[..at]
            .last()
            .is_some_and(|before| BEFORE_MAY.contains(&before.as_str()) || is_number(before))
            || words.get(at + 1).is_some_and(|after| is_number(after)))
}

/// A date's number with no ending, or spelled out. It is one only after "the" or
/// beside a month: "my first meeting" is no date.
fn is_day_number(words: &[String], at: usize) -> bool {
    let is_month = |word: &String| MONTHS.contains(&word.as_str()) || word == "may";
    if !is_number(&words[at]) && !DAY_ORDINALS.contains(&words[at].as_str()) {
        return false;
    }
    // "The twenty first" has a number between.
    words[..at]
        .iter()
        .rev()
        .find(|word| !NUMBER_WORDS.contains(&word.as_str()))
        .is_some_and(|before| before == "the" || is_month(before))
        || words.get(at + 1).is_some_and(is_month)
}

/// "5th", "22nd".
fn is_ordinal(word: &str) -> bool {
    word.starts_with(|first: char| first.is_ascii_digit())
        && ["st", "nd", "rd", "th"]
            .iter()
            .any(|ending| word.ends_with(ending))
}

/// "When is the dentist?", "where is my car service on Friday?".
fn asks_about_a_visit(words: &[String]) -> bool {
    WHEN_IS_A_VISIT
        .iter()
        .filter_map(|opening| after(words, opening))
        .filter_map(after_a_visit)
        .any(|rest| {
            says_only_when(rest)
                || rest
                    .iter()
                    .all(|word| VISIT_FILLERS.contains(&word.as_str()))
        })
        || WHERE_IS_A_VISIT
            .iter()
            .filter_map(|opening| after(words, opening))
            .filter_map(after_a_visit)
            .any(says_only_when)
}

/// The words after "dentist" or "next car service", when `words` start so.
fn after_a_visit(words: &[String]) -> Option<&[String]> {
    let words = after(words, "next").unwrap_or(words);
    VISITS.iter().find_map(|visit| after(words, visit))
}

/// The words after `opening`, when `words` start with it.
fn after<'a>(words: &'a [String], opening: &str) -> Option<&'a [String]> {
    let mut rest = words;
    for expected in opening.split(' ') {
        let (first, after) = rest.split_first()?;
        if first != expected {
            return None;
        }
        rest = after;
    }
    Some(rest)
}

/// "What's in my diary", "is there anything on the calendar".
fn names_the_calendar(words: &[String]) -> bool {
    words
        .first()
        .is_some_and(|first| CALENDAR_STARTS.contains(&first.as_str()))
        && words.windows(2).any(|pair| {
            (pair[0] == "my" || pair[0] == "the") && CALENDAR_NAMES.contains(&pair[1].as_str())
        })
}

/// Whether `words` name a day, a longer stretch, a month or a date.
fn names_a_day(words: &[String]) -> bool {
    (0..words.len()).any(|at| is_time_word(words, at))
}

fn says_only_when(words: &[String]) -> bool {
    names_a_day(words) && adds_only_when(words)
}

/// Whether `words` are none at all, or only say when.
fn adds_only_when(words: &[String]) -> bool {
    (0..words.len()).all(|at| TIME_JOINERS.contains(&words[at].as_str()) || is_time_word(words, at))
}

fn names_an_event(words: &[String]) -> bool {
    words
        .iter()
        .any(|word| EVENT_NOUNS.contains(&word.as_str()))
        || words.windows(2).any(|pair| {
            (pair[0] == "next" || pair[0] == "birthday") && MEALS.contains(&pair[1].as_str())
        })
}

/// "What does my week look like", "what's my day like".
fn asks_how_it_looks(words: &[String]) -> bool {
    let asks = words
        .first()
        .is_some_and(|first| first == "what" || first == "how");
    let about_my_time = (1..words.len())
        .any(|at| words[at - 1] == "my" && (words[at] == "day" || is_time_word(words, at)));
    let like = words
        .iter()
        .any(|word| matches!(word.as_str(), "look" | "looks" | "looking" | "like"));
    asks && about_my_time && like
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
fn asks_clock_pi_or_timers(sentence: &str) -> bool {
    let words: Vec<String> = words(sentence)
        .into_iter()
        .filter(|word| word != "raspberry")
        .collect();
    let mut rest = words.as_slice();
    loop {
        if CLOCK_QUESTIONS
            .iter()
            .chain(PI_STATUS_QUESTIONS)
            .chain(TIMER_QUESTIONS)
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
