//! Whether a prompt is a question about Jarvis's code, which goes to a cloud
//! model (code-questions S6). Code decides, never a model, and everything that is
//! in doubt stays home. `/code` asks without any of these rules.

use super::{Notice, fact_match::words, tool_request::QUESTION_OPENERS};
use crate::features::{code_questions::CodeQuestions, memory::RecallMode};

/// What the code may be called, after "your" or "your own".
const CODE_NAMES: &[&str] = &["code", "codebase", "repo"];

/// Words that make "your code" something else: "your code of conduct", "your
/// code name", "your code for the door".
const NOT_THE_CODE_BEFORE: &[&str] = &["of", "for", "name", "word", "words"];

/// Words that bring up the past, what was said, or memory itself.
const ABOUT_WHAT_WAS_SAID: &[&str] = &[
    "did",
    "said",
    "say",
    "says",
    "told",
    "remember",
    "remembers",
    "remembered",
    "remind",
    "reminded",
    "mentioned",
    "asked",
    "talked",
    "forget",
    "forgets",
    "forgot",
    "forgotten",
];

/// Ways of asking to keep something.
const ASKS_TO_STORE: &[&str] = &[
    "save that",
    "save this",
    "save it",
    "store that",
    "store this",
    "store it",
    "note that",
    "note this",
    "make a note",
    "write down",
    "write that",
    "keep in mind",
];

/// Ways of asking that may lead into the question proper.
const LEADS: &[&str] = &[
    "can you",
    "could you",
    "would you",
    "will you",
    "do you know",
    "please",
];

/// Requests to explain.
const EXPLAIN: &[&str] = &[
    "explain",
    "describe",
    "walk me through",
    "tell me about",
    "tell me how",
    "tell me why",
    "tell me where",
    "tell me what",
    "tell me which",
    "show me how",
    "show me where",
];

/// Words that start a question by themselves.
const QUESTION_STARTS: &[&str] = &["how", "why", "where", "what", "which", "does", "is", "are"];

/// What "when" must be followed by to ask: "when I read your code" is no
/// question.
const AFTER_WHEN: &[&str] = &["does", "do", "is", "are"];

/// Whether `prompt` is one question about, or request to explain, Jarvis's code,
/// which it names ("your code", "your repo").
///
/// It refuses anything about what was said, told or remembered, anything that
/// would search memory, and anything that asks to store or forget: such a prompt
/// stays with the model at home. So does a prompt that holds a second sentence,
/// because the whole prompt would be sent.
pub(crate) fn asks_about_the_code(prompt: &str) -> bool {
    if RecallMode::for_prompt(prompt) != RecallMode::Skip {
        return false;
    }
    let all = words(prompt);
    // "Tell me how ..." asks now; any other "tell" is about the past or a chore.
    let told = all
        .iter()
        .enumerate()
        .any(|(at, word)| word == "tell" && all.get(at + 1).is_none_or(|next| next != "me"));
    if told
        || all
            .iter()
            .any(|word| ABOUT_WHAT_WAS_SAID.contains(&word.as_str()))
        || ASKS_TO_STORE.iter().any(|phrase| holds(&all, phrase))
    {
        return false;
    }
    // A greeting is no sentence of its own: "Hey Jarvis. How does ...".
    let mut sentences = sentences(prompt).filter(|sentence| !only_openers(&words(sentence)));
    match (sentences.next(), sentences.next()) {
        (Some(sentence), None) => asks_about_it(sentence),
        _ => false,
    }
}

/// Runs `Command::CodeModel`: switches to the named model, or lists them.
pub(crate) fn code_model(code: &CodeQuestions, name: Option<&str>) -> Notice {
    let unknown = name.filter(|name| !code.select(name));
    let (models, selected) = match code.models() {
        Ok(models) => models,
        Err(off) => return Notice::Warning(off.to_owned()),
    };
    if name.is_some() && unknown.is_none() {
        return Notice::Info(format!(
            "/code now asks {} ({}) until the next start.",
            selected.name, selected.id
        ));
    }
    let list: Vec<String> = models
        .iter()
        .map(|model| {
            if model == selected {
                format!("{} (in use)", model.name)
            } else {
                model.name.clone()
            }
        })
        .collect();
    let list = format!(
        "Cloud models: {}. Switch with /code-model <name>.",
        list.join(", ")
    );
    Notice::Info(match unknown {
        Some(unknown) => format!("No model is called {unknown}. {list}"),
        None => list,
    })
}

/// The parts of `text` that end in ".", "?" or "!" before a space or the end, so
/// that "main.rs" stays whole.
fn sentences(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text.trim();
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest
            .char_indices()
            .find(|(at, c)| {
                matches!(c, '.' | '?' | '!')
                    && rest[at + 1..]
                        .chars()
                        .next()
                        .is_none_or(char::is_whitespace)
            })
            .map_or(rest.len(), |(at, _)| at + 1);
        let (sentence, after) = rest.split_at(end);
        rest = after.trim_start();
        Some(sentence)
    })
}

fn only_openers(words: &[String]) -> bool {
    words
        .iter()
        .all(|word| QUESTION_OPENERS.contains(&word.as_str()))
}

fn asks_about_it(sentence: &str) -> bool {
    // "What a lovely repo!" and "I love your code!" ask nothing.
    if sentence.ends_with('!') {
        return false;
    }
    let words = words(sentence);
    if !names_the_code(&words) {
        return false;
    }
    let mut question = words.as_slice();
    loop {
        if let Some(rest) = LEADS.iter().find_map(|lead| after(question, lead)) {
            question = rest;
        } else if let Some((first, rest)) = question.split_first()
            && QUESTION_OPENERS.contains(&first.as_str())
        {
            question = rest;
        } else if let Some(rest) = after(question, "in").and_then(after_the_code_name) {
            // "In your code, how are timers handled?"
            question = rest;
        } else {
            break;
        }
    }
    if EXPLAIN
        .iter()
        .any(|request| after(question, request).is_some())
    {
        return true;
    }
    let Some((first, rest)) = question.split_first() else {
        return false;
    };
    let second = rest.first().map(String::as_str);
    match first.as_str() {
        // "What a mess", "how nice": exclamations without their mark.
        "what" | "how" if matches!(second, Some("a" | "an" | "nice")) => false,
        "when" => second.is_some_and(|second| AFTER_WHEN.contains(&second)),
        first => QUESTION_STARTS.contains(&first),
    }
}

/// Whether "your code", or another of its names, stands in `words` and means the
/// source code.
fn names_the_code(words: &[String]) -> bool {
    (0..words.len()).any(|at| {
        after_the_code_name(&words[at..]).is_some_and(|rest| {
            rest.first()
                .is_none_or(|next| !NOT_THE_CODE_BEFORE.contains(&next.as_str()))
        })
    })
}

/// The words after "your code", "your own source code", "your repo" and so on,
/// when `words` start so.
fn after_the_code_name(words: &[String]) -> Option<&[String]> {
    let mut rest = after(words, "your")?;
    rest = after(rest, "own").unwrap_or(rest);
    rest = after(rest, "source").unwrap_or(rest);
    let (name, rest) = rest.split_first()?;
    CODE_NAMES.contains(&name.as_str()).then_some(rest)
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

/// Whether `phrase` stands anywhere in `words`.
fn holds(words: &[String], phrase: &str) -> bool {
    (0..words.len()).any(|at| after(&words[at..], phrase).is_some())
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/code_question_tests.rs"]
mod tests;
