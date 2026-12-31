use orb_protocol::PanelName;

use super::{fact_match::words, timer::TimerAnswer};
use crate::features::conversation::WhichConversation;
use crate::storage::{FactId, MemoryId, SessionId, WakeWordSwitch};

/// What one line of user input asks for. Parsed the same way whether it was
/// typed or (later) transcribed from speech.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum Command {
    Exit,
    Stop,
    /// Record from the microphone and send what was said. Whichever interface
    /// owns the microphone runs it.
    Listen,
    /// `/reset`, "new conversation", "start over" and their fixed variants: end the
    /// conversation; facts, memories and timers stay. No model call.
    Reset,
    /// "go back to our last conversation", its fixed variants and `/continue
    /// [number]`: carry on an earlier conversation (sessions 03). No model call.
    Continue(WhichConversation),
    Help,
    /// `/report`: how the last answer went and the recent averages. Printed only.
    Report,
    Memory(MemoryCommand),
    /// "close it" or "hide that": hide the panel on the orb screen. No model call.
    Close,
    /// "bring up the stats", "show the camera" and their fixed variants: show a
    /// panel. No model call.
    Show(PanelName),
    /// "show the board" and its fixed variants: the work board, read from the
    /// ticket files. No model call.
    ShowBoard,
    /// "show the activity", its fixed variants and `/activity`: the latest
    /// answers and where the time went. No model call.
    ShowActivity,
    /// What Jarvis told Darren by himself (speaks-first 07).
    ShowAlerts,
    /// "show my conversations", its fixed variants and `/conversations`: the past
    /// conversations (sessions 02). No model call.
    ShowConversations,
    /// "delete all our conversations" and its fixed variants: asks, and a yes
    /// deletes every past conversation (sessions 08). No model call.
    DeleteAllConversations,
    /// "what can you do" and its fixed variants: two spoken sentences, and the
    /// list of abilities on the screen. No model call.
    Abilities,
    /// "what's on the screen" and its fixed variants: Gemma, told what shows,
    /// opened the stats over it. No model call.
    WhatIsShown,
    /// "are you online" and its fixed variants: a check of the internet, then a
    /// fixed answer. No model call.
    Online,
    /// `/backup`, "when was the last backup" and their fixed variants: the stats,
    /// and what the copies show (observability 03). No model call.
    Backup,
    /// `/summary`, "give me my summary" and their fixed variants: what is left of
    /// today and what waits (speaks-first 08). No model call.
    Summary,
    /// `/name on`, `/name off`, "stop listening for your name" and their fixed
    /// variants: switch "Hey Jarvis" (wake-word W5). No model call.
    ListenForName(WakeWordSwitch),
    /// `/code <question>`: ask a cloud model about Jarvis's code. A spoken
    /// question that names the code is a `Prompt`, which the interface sends the
    /// same way (see `asks_about_the_code`).
    Code(String),
    /// `/code-model`: list the cloud models, or switch to the one named.
    CodeModel(Option<String>),
    /// `/recall <question>`: run the question as a prompt with a memory search forced.
    Recall(String),
    /// `/remember <fact>` or "remember that <fact>": save the fact as stated. No model call
    /// and no memory search.
    Remember(String),
    /// A recognized command with unusable arguments; holds the usage hint.
    Usage(&'static str),
    /// "yes" or "no" on its own (timers D4). It answers the pending timer if there
    /// is one, or else the question whether to search (web-search 03); otherwise
    /// `text` goes to the model as an ordinary prompt.
    TimerAnswer {
        answer: TimerAnswer,
        text: String,
    },
    Prompt(String),
}

#[derive(Debug, Eq, PartialEq)]
pub(crate) enum MemoryCommand {
    List(Option<String>),
    Forget(MemoryId),
    /// `/memory facts` and the questions that ask what Jarvis remembers: the memory
    /// page, or without a screen the facts with their numbers.
    Facts,
    /// `/memory forget <number>`: remove the fact with that number.
    ForgetFact(FactId),
    ForgetFocus,
    ForgetDetail(String),
    Import(String),
    Status,
    Rebuild,
}

impl MemoryCommand {
    /// Whether the reply is short enough to say aloud: the fact and forget commands,
    /// whose only audible answer is on a screenless Pi. Memory listings, imports, status
    /// and rebuild are long or technical, so they are only printed.
    pub(crate) fn is_spoken(&self) -> bool {
        match self {
            Self::Facts | Self::ForgetFact(_) | Self::ForgetFocus | Self::ForgetDetail(_) => true,
            Self::List(_) | Self::Forget(_) | Self::Import(_) | Self::Status | Self::Rebuild => {
                false
            }
        }
    }
}

/// The single list of commands; `help_text` is generated from it.
#[rustfmt::skip]
pub(super) const COMMANDS: &[(&str, &str)] = &[
    ("/memories [text]", "list recent memories, optionally filtered by text"),
    ("/forget <id>",     "forget a memory and everything built from it"),
    ("forget that",      "forget the last answer, the single listed memory, or the fact just saved or noted"),
    ("forget <detail>",  "forget the one memory or fact that matches <detail>"),
    ("/recall <question>", "answer <question> after searching old conversations"),
    ("/code <question>", "ask a cloud model about my code (\"how does your code handle timers?\" works too)"),
    ("/code-model [name]", "list the cloud models for /code, or switch until the next start"),
    ("/remember <fact>", "save a fact about you (\"remember that <fact>\" works too)"),
    ("/import <path>",   "remember a .txt or .md file (up to 1 MiB)"),
    ("/memory facts",   "show the facts I hold about you on the screen, or read them out without one (\"what do you remember about me\" works too)"),
    ("/memory forget <number>", "forget the fact with that number (numbers stay the same as facts come and go)"),
    ("/memory status",   "show memory counts and embedder state"),
    ("/memory rebuild",  "re-embed every memory while idle"),
    ("/report",          "show how long the last answer took, and the recent averages"),
    ("/reset",           "start a new conversation (\"new conversation\" and \"start over\" work too)"),
    ("/continue [number]", "carry on an earlier conversation (\"go back to our last conversation\" works too)"),
    ("/listen",          "speak instead of typing; Enter sends what you said"),
    ("bring up the stats", "show the stats on the screen (\"show the stats\" works too)"),
    ("show the camera",  "put the camera's live picture on the screen (\"bring up the camera\" works too)"),
    ("show the board",   "put the tickets on the screen as a board (\"what's on the board\" works too)"),
    ("/activity",        "show my latest answers and where the time went (\"show the activity\" works too)"),
    ("what can you do",  "hear it in two sentences, with the full list on the screen"),
    ("what's on the screen", "hear which panel is on the screen"),
    ("are you online",   "hear whether there is internet, and what must wait without it"),
    ("/backup",          "hear when the database and your files were last copied (\"when was the last backup\" works too)"),
    ("/summary",         "hear what is left today and what waits for you (\"give me my summary\" works too)"),
    ("/alerts",          "show what I told you by myself (\"what did I miss\" works too)"),
    ("/conversations",   "show our past conversations (\"show my conversations\" works too)"),
    ("delete all our conversations", "delete every past conversation, after a yes (\"clear all my chats\" works too)"),
    ("/name on|off",     "listen for \"Hey Jarvis\", or stop (\"stop listening for your name\" works too)"),
    ("close it",         "hide the panel on the screen (\"hide that\" works too)"),
    ("yes / no",         "answer what Jarvis just asked: a timer, a web search, or a delete (otherwise sent to the model)"),
    ("/stop",            "stop speaking"),
    ("/help",            "show this list"),
    ("/exit",            "quit"),
];

pub(crate) fn help_text() -> String {
    let width = COMMANDS
        .iter()
        .map(|(usage, _)| usage.len())
        .max()
        .unwrap_or(0);
    let mut text = String::from("Commands:");
    for (usage, summary) in COMMANDS {
        text.push_str(&format!("\n  {usage:<width$}  {summary}"));
    }
    text.push_str("\nNatural forgetting only proceeds for one current target or one unique match.");
    text
}

pub(crate) fn parse(input: String) -> Command {
    let trimmed = input.trim();
    match trimmed {
        "/exit" => return Command::Exit,
        "/stop" => return Command::Stop,
        "/listen" => return Command::Listen,
        "/reset" => return Command::Reset,
        "/continue" => return Command::Continue(WhichConversation::Last),
        "/help" => return Command::Help,
        "/report" => return Command::Report,
        "/activity" => return Command::ShowActivity,
        "/alerts" => return Command::ShowAlerts,
        "/conversations" => return Command::ShowConversations,
        "/backup" => return Command::Backup,
        "/summary" => return Command::Summary,
        "/recall" => return Command::Usage(RECALL_USAGE),
        "/remember" => return Command::Usage(REMEMBER_USAGE),
        "/code" => return Command::Usage(CODE_USAGE),
        "/code-model" => return Command::CodeModel(None),
        "/name" => return Command::Usage(NAME_USAGE),
        "/name on" => return Command::ListenForName(WakeWordSwitch::On),
        "/name off" => return Command::ListenForName(WakeWordSwitch::Off),
        "/memories" => return Command::Memory(MemoryCommand::List(None)),
        "/forget" => return Command::Usage(FORGET_USAGE),
        "/memory facts" => return Command::Memory(MemoryCommand::Facts),
        "/memory forget" => return Command::Usage(FORGET_FACT_USAGE),
        "/memory status" => return Command::Memory(MemoryCommand::Status),
        "/memory rebuild" => return Command::Memory(MemoryCommand::Rebuild),
        _ => {}
    }

    if is_close_phrase(trimmed) {
        return Command::Close;
    }
    // "Hey Jarvis, yes" answers too: a call by name brings the name with it.
    if let Some(answer) = after_the_name(trimmed).and_then(timer_answer) {
        return Command::TimerAnswer {
            answer,
            text: trimmed.to_owned(),
        };
    }
    if let Some(panel) = shown_by_phrase(trimmed) {
        return Command::Show(panel);
    }
    if is_board_request(trimmed) {
        return Command::ShowBoard;
    }
    if is_activity_request(trimmed) {
        return Command::ShowActivity;
    }
    if is_alerts_request(trimmed) {
        return Command::ShowAlerts;
    }
    if is_conversations_request(trimmed) {
        return Command::ShowConversations;
    }
    if is_delete_all_request(trimmed) {
        return Command::DeleteAllConversations;
    }
    if is_abilities_question(trimmed) {
        return Command::Abilities;
    }
    if is_screen_question(trimmed) {
        return Command::WhatIsShown;
    }
    if is_online_question(trimmed) {
        return Command::Online;
    }
    if is_summary_request(trimmed) {
        return Command::Summary;
    }
    if is_new_conversation_request(trimmed) {
        return Command::Reset;
    }
    if is_last_conversation_request(trimmed) {
        return Command::Continue(WhichConversation::Last);
    }
    if let Some(switch) = switched_by_phrase(trimmed) {
        return Command::ListenForName(switch);
    }

    if is_list_facts_phrase(trimmed) || is_memory_question(trimmed) {
        return Command::Memory(MemoryCommand::Facts);
    }

    if let Some(query) = trimmed.strip_prefix("/memories ") {
        return Command::Memory(MemoryCommand::List(Some(query.trim().to_owned())));
    }
    if let Some(id) = trimmed.strip_prefix("/forget ") {
        return match id.trim().parse::<i64>() {
            Ok(id) => Command::Memory(MemoryCommand::Forget(MemoryId(id))),
            Err(_) => Command::Usage(FORGET_USAGE),
        };
    }
    if let Some(number) = trimmed.strip_prefix("/memory forget ") {
        return match number.trim().parse::<i64>() {
            Ok(number) => Command::Memory(MemoryCommand::ForgetFact(FactId(number))),
            Err(_) => Command::Usage(FORGET_FACT_USAGE),
        };
    }
    if let Some(question) = trimmed.strip_prefix("/code ") {
        return Command::Code(question.trim().to_owned());
    }
    if let Some(number) = trimmed.strip_prefix("/continue ") {
        return match number.trim().parse::<i64>() {
            Ok(id) => Command::Continue(WhichConversation::Chosen(SessionId(id))),
            Err(_) => Command::Usage(CONTINUE_USAGE),
        };
    }
    if trimmed.starts_with("/name ") {
        return Command::Usage(NAME_USAGE);
    }
    if let Some(name) = trimmed.strip_prefix("/code-model ") {
        return Command::CodeModel(Some(name.trim().to_owned()));
    }
    if let Some(question) = trimmed.strip_prefix("/recall ") {
        return Command::Recall(question.trim().to_owned());
    }
    if let Some(fact) = trimmed.strip_prefix("/remember ") {
        return Command::Remember(fact.trim().to_owned());
    }
    if let Some(command) = spoken_remember(trimmed) {
        return command;
    }
    if let Some(path) = input.trim_start().strip_prefix("/import ") {
        return Command::Memory(MemoryCommand::Import(path.trim_start().to_owned()));
    }

    // "Can you forget that ..." is a forget too: as a prompt, Gemma would only claim
    // it had forgotten.
    let request = strip_request_prefixes(trimmed);
    if let Some(suffix) = strip_leading_phrase(request, "forget that")
        && is_deictic_suffix(suffix)
    {
        return Command::Memory(MemoryCommand::ForgetFocus);
    }
    if let Some(detail) = strip_leading_phrase(request, "forget ") {
        let detail = detail.trim();
        if !detail.is_empty() {
            return Command::Memory(MemoryCommand::ForgetDetail(detail.to_owned()));
        }
    }

    // After "remember that ..." and "forget ...", which may end the same way.
    if is_backup_question(trimmed) {
        return Command::Backup;
    }

    if is_unknown_command(trimmed) {
        return Command::Usage(UNKNOWN_COMMAND);
    }

    Command::Prompt(input)
}

/// Shown for `/forget` with no ID or one that is not a number.
const FORGET_USAGE: &str = "Use /forget followed by a numeric memory ID.";

/// Shown for `/memory forget` with no number or one that is not a number. Memories use
/// `/forget <id>`; facts have their own numbers, from `/memory facts`.
const FORGET_FACT_USAGE: &str =
    "Use /memory forget followed by a fact number from /memory facts. (Memories use /forget <id>.)";

const CONTINUE_USAGE: &str = "Use /continue, alone or followed by a conversation's number.";

const NAME_USAGE: &str = "Use /name on or /name off.";

const CODE_USAGE: &str = "Use /code followed by your question about my code.";

const RECALL_USAGE: &str = "Use /recall followed by what you want to remember.";

/// Shown when a save has nothing after the phrase: `/remember` or "remember that" alone.
pub(super) const REMEMBER_USAGE: &str =
    "Use /remember followed by the fact, or say \"remember that\" and the fact.";

/// Words that, right after "remember that", make the line a question about the past
/// ("remember that time we...") and not a fact to save. Matched as whole words.
const PAST_WORDS: &[&str] = &["time", "day", "night", "one"];

/// Words a spoken line may start with before "remember that", each followed by a
/// space or punctuation: "Hey Jarvis, remember that ...".
const SPOKEN_PREFIXES: &[&str] = &["hey jarvis", "jarvis", "okay", "ok", "please"];

/// "remember that <fact>" with any spoken prefix, as a save. `None` for a line that is
/// not a save ("remember when we...", "remember that time...", "remembering...").
/// The fact keeps the words as said, minus the punctuation joining it to the phrase.
fn spoken_remember(trimmed: &str) -> Option<Command> {
    let line = strip_spoken_prefixes(trimmed);
    let after = strip_whole_word(line, "remember that")?;
    let first_word = after.split_whitespace().next().unwrap_or_default();
    let first_word = first_word.trim_end_matches(is_punctuation);
    if PAST_WORDS
        .iter()
        .any(|word| first_word.eq_ignore_ascii_case(word))
    {
        return None;
    }
    let fact = after.trim_start_matches(|c: char| c.is_whitespace() || is_punctuation(c));
    Some(if fact.is_empty() {
        Command::Usage(REMEMBER_USAGE)
    } else {
        Command::Remember(fact.to_owned())
    })
}

/// Polite openings a spoken forget may have ("Can you forget that ..."), each a whole
/// phrase followed by a space or punctuation.
const REQUEST_PREFIXES: &[&str] = &["can you", "could you", "would you", "will you"];

/// `line` without any leading `SPOKEN_PREFIXES` or `REQUEST_PREFIXES`, in any order
/// ("Jarvis, could you please forget ..."), and the commas or spaces after them.
fn strip_request_prefixes(line: &str) -> &str {
    let mut line = strip_spoken_prefixes(line);
    while let Some(rest) = REQUEST_PREFIXES
        .iter()
        .find_map(|prefix| strip_whole_word(line, prefix))
    {
        line =
            strip_spoken_prefixes(rest.trim_start_matches(|c: char| c.is_whitespace() || c == ','));
    }
    line
}

/// `line` without any leading `SPOKEN_PREFIXES` and the commas or spaces after them.
fn strip_spoken_prefixes(line: &str) -> &str {
    let mut line = line;
    while let Some(rest) = SPOKEN_PREFIXES
        .iter()
        .find_map(|prefix| strip_whole_word(line, prefix))
    {
        line = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
    }
    line
}

/// Whether speech-to-text may write his name so. On 30 calls it gave "Jarvis",
/// "Javis", "Jivas", "Jovis" and "Jabez", and "Travis" for every "Travis"
/// (2026-12-30); "James" is not it either.
fn is_the_name(word: &str) -> bool {
    let is_vowel = |letter: u8| b"aeiou".contains(&letter);
    match word.to_ascii_lowercase().as_bytes() {
        [b'j', first, b'r', middle, second, last] | [b'j', first, middle, second, last] => {
            is_vowel(*first)
                && matches!(middle, b'v' | b'b')
                && is_vowel(*second)
                && matches!(last, b's' | b'z')
        }
        _ => false,
    }
}

/// `input` after his name, when it begins with it as a word of its own.
fn strip_the_name(input: &str) -> Option<&str> {
    let end = input
        .find(|c: char| !c.is_alphanumeric())
        .unwrap_or(input.len());
    let (word, rest) = input.split_at(end);
    (is_the_name(word) && !rest.starts_with(['\'', '’', '-'])).then_some(rest)
}

/// What joins the name to the words around it.
fn is_joining(character: char) -> bool {
    character.is_whitespace() || is_punctuation(character) || character == '…'
}

/// `input` after one call by name at its start: "hey Jarvis", or "Jarvis" set off
/// by punctuation, so that "Jarvis is slow today" is none.
fn strip_call(input: &str) -> Option<&str> {
    let after = match strip_whole_word(input, "hey") {
        Some(after_hey) => strip_the_name(after_hey.trim_start_matches(is_joining))?,
        None => strip_the_name(input).filter(|rest| {
            rest.chars()
                .next()
                .is_none_or(|c| is_punctuation(c) || c == '…')
        })?,
    };
    Some(after.trim_start_matches(is_joining))
}

/// The transcript from the call by name on; `None` when it has none, so that the
/// detector was wrong. Before a "hey Jarvis" there may be the end of what was said
/// to somebody else, as the recording begins before the name.
pub(crate) fn from_the_name(transcript: &str) -> Option<&str> {
    let transcript = transcript.trim();
    if strip_call(transcript).is_some() {
        return Some(transcript);
    }
    transcript
        .char_indices()
        .filter(|&(at, _)| !transcript[..at].ends_with(char::is_alphanumeric))
        .map(|(at, _)| &transcript[at..])
        .find(|rest| strip_whole_word(rest, "hey").is_some() && strip_call(rest).is_some())
}

/// What is said besides the calls by name in front of it; `None` when that is
/// nothing.
pub(crate) fn after_the_name(transcript: &str) -> Option<&str> {
    let mut rest = transcript.trim();
    while let Some(after) = strip_call(rest) {
        rest = after;
    }
    (!rest.is_empty()).then_some(rest)
}

/// The spoken requests to list the facts, after `request_core`-style clean-up. Anything
/// longer ("what facts do you know about the moon") is left to the model.
const LIST_FACTS_PHRASES: &[&str] = &[
    "what facts do you have",
    "what facts have you saved",
    "what facts have you noted",
    "what have you noted",
    "list my facts",
    "list the facts",
    "list facts",
    "list all my facts",
    "show my facts",
    "show me my facts",
];

/// The other whole questions that ask what Jarvis holds about Darren, after
/// `question_core` and without the words of a request. A longer one ("what do you
/// remember about the trip") is left to the model.
const MEMORY_QUESTIONS: &[&str] = &[
    "what do you remember about me",
    "what do you know about me",
    "show me what you remember",
    "what facts do you remember",
    "what are some facts that you remember",
    "what do you remember",
    "what are some facts you remember",
    "what facts do you know about me",
    "what have you remembered about me",
    "show me what you remember about me",
    "show me what you know about me",
    "show me your memory",
    "show your memory",
    "show me the memory page",
    "show the memory page",
    "open the memory page",
];

/// Whether the whole line asks what Jarvis remembers of Darren.
fn is_memory_question(trimmed: &str) -> bool {
    let core = question_core(trimmed);
    MEMORY_QUESTIONS.contains(&strip_request_prefixes(&core))
}

/// A request to list the facts, ignoring case, spoken prefixes ("hey Jarvis"),
/// closing punctuation and a trailing "please".
fn is_list_facts_phrase(trimmed: &str) -> bool {
    let line = strip_spoken_prefixes(trimmed)
        .trim_end_matches(is_punctuation)
        .to_lowercase();
    let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let line = line
        .strip_suffix(" please")
        .unwrap_or(&line)
        .trim_end_matches(|c: char| c.is_whitespace() || is_punctuation(c));
    LIST_FACTS_PHRASES.contains(&line)
}

/// `strip_leading_phrase`, but the phrase must end at a word boundary, so "ok" does not
/// match "okay" and "remember that" does not match "remember thatcher".
fn strip_whole_word<'a>(input: &'a str, phrase: &str) -> Option<&'a str> {
    let rest = strip_leading_phrase(input, phrase)?;
    rest.chars()
        .next()
        .is_none_or(|next| !(next.is_alphanumeric() || matches!(next, '\'' | '-')))
        .then_some(rest)
}

/// Shown for a mistyped command such as `/iste`, so it is not sent to the model as a prompt.
const UNKNOWN_COMMAND: &str = "Unknown command. Type /help for commands.";

/// Whether the line starts like a command: `/` then letters, digits, `-` or `_`, up to the
/// first space. A path such as `/etc/hosts` has a second `/`, so it stays a prompt; a bare
/// `/etc` or `/` followed by a word is treated as a mistyped command.
fn is_unknown_command(trimmed: &str) -> bool {
    let Some(rest) = trimmed.strip_prefix('/') else {
        return false;
    };
    let name = rest.split(char::is_whitespace).next().unwrap_or_default();
    !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '-' | '_'))
}

/// The whole answers that set a proposed timer.
const YES_PHRASES: &[&str] = &[
    "yes",
    "yes please",
    "yeah",
    "yep",
    "yup",
    "sure",
    "set it",
    "do it",
];

/// The whole answers that drop a proposed timer.
const NO_PHRASES: &[&str] = &["no", "no thanks", "no thank you", "nope", "don't", "do not"];

/// "yes" or "no" on its own (and their close variants), ignoring case and any
/// punctuation speech-to-text puts around them ("Yes." "No, thanks."). Anything
/// more ("yes I think the sky is blue") is left to the model.
fn timer_answer(trimmed: &str) -> Option<TimerAnswer> {
    let words: Vec<String> = trimmed
        .split_whitespace()
        .map(|word| word.trim_matches(is_punctuation).to_lowercase())
        .filter(|word| !word.is_empty())
        .collect();
    let phrase = words.join(" ");
    if YES_PHRASES.contains(&phrase.as_str()) {
        Some(TimerAnswer::Yes)
    } else if NO_PHRASES.contains(&phrase.as_str()) {
        Some(TimerAnswer::No)
    } else {
        None
    }
}

/// "close it" or "hide that", ignoring case and any closing punctuation. Anything
/// more ("close the stats", "don't close it yet") is left to the model.
fn is_close_phrase(trimmed: &str) -> bool {
    let phrase = trimmed.trim_end_matches(is_punctuation);
    ["close it", "hide that"]
        .iter()
        .any(|close| phrase.eq_ignore_ascii_case(close))
}

/// The requests for the stats panel that skip the model, after `request_core`.
/// Anything else ("can I see how the Pi is doing?") is left to the model and its
/// `show_panel` tool, which costs a model run.
const SHOW_STATS_PHRASES: &[&str] = &[
    "bring up the stats",
    "bring up stats",
    "bring up the dashboard",
    "show the stats",
    "show me the stats",
    "show stats",
    "show the dashboard",
    "show me the dashboard",
    "open the stats",
    "open the dashboard",
];

/// The requests for the camera panel that skip the model, after `request_core`
/// (jarvis-ui ticket 11, C5). Anything else ("what does the camera see?") is left
/// to the model.
const SHOW_CAMERA_PHRASES: &[&str] = &[
    "show the camera",
    "bring up the camera",
    "show me the camera",
];

/// Polite words around a request that do not change it: a leading "please",
/// "okay" or "jarvis", and a trailing "please" or "again".
const LEADING_FILLERS: &[&str] = &["please ", "okay ", "ok ", "jarvis "];
const TRAILING_FILLERS: &[&str] = &[" please", " again"];

/// A request without its case, closing punctuation and polite words, so
/// "Okay, bring up the stats again please." reads "bring up the stats".
fn request_core(trimmed: &str) -> String {
    let mut core = trimmed
        .trim_end_matches(is_punctuation)
        .replace(',', "")
        .to_lowercase();
    while let Some(rest) = LEADING_FILLERS
        .iter()
        .find_map(|filler| core.strip_prefix(filler))
    {
        core = rest.trim_start().to_owned();
    }
    while let Some(rest) = TRAILING_FILLERS
        .iter()
        .find_map(|filler| core.strip_suffix(filler))
    {
        core = rest.trim_end().to_owned();
    }
    core
}

/// The panel a fixed show phrase asks for, if `trimmed` is one.
fn shown_by_phrase(trimmed: &str) -> Option<PanelName> {
    let core = request_core(trimmed);
    if SHOW_STATS_PHRASES.contains(&core.as_str()) {
        Some(PanelName::Stats)
    } else if SHOW_CAMERA_PHRASES.contains(&core.as_str()) {
        Some(PanelName::Camera)
    } else {
        None
    }
}

/// The requests for the work board that skip the model, after `request_core`.
const SHOW_BOARD_PHRASES: &[&str] = &[
    "show the board",
    "show the work board",
    "show the tickets",
    "show my tasks",
    "show me the board",
    "show me the work board",
    "show me the tickets",
    "show me my tasks",
    "bring up the board",
    "bring up the work board",
    "bring up the tickets",
    "bring up my tasks",
    "open the board",
    "open the work board",
    "open the tickets",
    "open my tasks",
];

/// The whole questions that ask for the board. "What's" reads as "what" here.
const BOARD_QUESTIONS: &[&str] = &["what on the board", "what is on the board"];

/// Whether the whole line asks to see the work board.
fn is_board_request(trimmed: &str) -> bool {
    SHOW_BOARD_PHRASES.contains(&request_core(trimmed).as_str())
        || BOARD_QUESTIONS.contains(&question_core(trimmed).as_str())
}

/// The requests for the activity page that skip the model, after `request_core`.
const SHOW_ACTIVITY_PHRASES: &[&str] = &[
    "show the activity",
    "show me the activity",
    "show your activity",
    "open the activity",
    "show activity",
    "show me activity",
    "show my activity",
    "show me my activity",
    "show me your activity",
    "open activity",
    "show the activity page",
    "show me the activity page",
    "open the activity page",
];

/// Whether the whole line asks to see the activity page.
fn is_activity_request(trimmed: &str) -> bool {
    SHOW_ACTIVITY_PHRASES.contains(&request_core(trimmed).as_str())
}

/// The whole questions and requests that ask what Jarvis told by himself, after
/// `question_core` and without the words of a request. A longer one ("what did I
/// miss in the meeting?") is left to the model.
const ALERTS_PHRASES: &[&str] = &[
    "what did i miss",
    "what did i miss today",
    "what have i missed",
    "did i miss anything",
    "did i miss something",
    "have i missed anything",
    "show me my alerts",
    "show my alerts",
    "show the alerts",
    "show me the alerts",
    "show alerts",
    "show me alerts",
    "show the alerts page",
    "open the alerts",
    "open my alerts",
    "open alerts",
    "what are my alerts",
    "do i have any alerts",
    "any alerts",
];

/// Whether the whole line asks what Jarvis told by himself.
fn is_alerts_request(trimmed: &str) -> bool {
    let core = question_core(trimmed);
    ALERTS_PHRASES.contains(&strip_request_prefixes(&core))
}

/// How a request for the conversations page may begin, before one of
/// [`CONVERSATIONS_NAMES`].
const CONVERSATIONS_LEADS: &[&str] = &["show me ", "show ", "open "];

/// What the past conversations are called. "The conversation" is none of these.
const CONVERSATIONS_NAMES: &[&str] = &[
    "my conversations",
    "my past conversations",
    "my old conversations",
    "our conversations",
    "our past conversations",
    "our old conversations",
    "the conversations",
    "the past conversations",
    "the conversations page",
    "past conversations",
    "my chats",
    "my past chats",
    "my old chats",
    "our chats",
];

/// Whether the whole line asks for the list of past conversations. "Show my
/// conversations about Korea" is left to the model.
fn is_conversations_request(trimmed: &str) -> bool {
    let core = question_core(trimmed);
    let request = strip_request_prefixes(&core);
    CONVERSATIONS_LEADS
        .iter()
        .find_map(|lead| request.strip_prefix(lead))
        .is_some_and(|named| CONVERSATIONS_NAMES.contains(&named))
}

/// How a request to delete every conversation may begin, before one of
/// [`EVERY_CONVERSATION`].
const DELETE_LEADS: &[&str] = &["delete ", "clear ", "erase ", "remove "];

/// What all the past conversations are called. "This conversation", "my facts"
/// and "everything" are none of these.
const EVERY_CONVERSATION: &[&str] = &[
    "all conversations",
    "all my conversations",
    "all our conversations",
    "all the conversations",
    "all of my conversations",
    "all of our conversations",
    "all chats",
    "all my chats",
    "all our chats",
    "all the chats",
    "all of my chats",
    "all of our chats",
    "all convos",
    "all my convos",
    "all our convos",
    "all the convos",
    "chat history",
    "my chat history",
    "our chat history",
    "the chat history",
    "all chat history",
    "all my chat history",
    "conversation history",
    "my conversation history",
    "our conversation history",
    "the conversation history",
    "all my conversation history",
];

/// Whether the whole line asks to delete every past conversation. A question
/// about how to, or one that names which, is left to the model.
fn is_delete_all_request(trimmed: &str) -> bool {
    let Some(said) = after_the_name(trimmed) else {
        return false;
    };
    let core = question_core(said);
    let request = strip_request_prefixes(&core);
    DELETE_LEADS
        .iter()
        .find_map(|lead| request.strip_prefix(lead))
        .is_some_and(|named| EVERY_CONVERSATION.contains(&named))
}

/// The whole questions that ask what Jarvis can do.
const ABILITIES_PHRASES: &[&str] = &[
    "what can you do",
    "what can you do for me",
    "what are you able to do",
    "what can i ask you",
    "what can you help me with",
    "what can you help with",
];

/// The whole questions that ask which panel shows. "What's" reads as "what" here.
const SCREEN_PHRASES: &[&str] = &[
    "what on the screen",
    "what is on the screen",
    "what on your screen",
    "what is on your screen",
    "what are you showing",
    "what are you showing me",
    "what am i looking at",
];

/// The whole questions that ask whether there is internet. None asks whether it
/// is gone, so "yes" is always good news.
const ONLINE_PHRASES: &[&str] = &[
    "are you online",
    "are you on the internet",
    "are you connected to the internet",
    "are you connected to internet",
    "do you have internet",
    "do you have internet access",
    "do you have an internet connection",
    "is there internet",
    "is the internet working",
];

/// How a request for the summary of the day may begin, before one of
/// [`SUMMARY_NAMES`]. "What's" reads as "what" here.
const SUMMARY_LEADS: &[&str] = &[
    "give me ", "tell me ", "read me ", "read ", "show me ", "show ", "i want ", "what is ",
    "what ",
];

/// What the summary of the day is called. "A summary" alone is none of these: it
/// may be of what was just talked about.
const SUMMARY_NAMES: &[&str] = &[
    "my summary",
    "the summary",
    "my daily summary",
    "the daily summary",
    "my morning summary",
    "the morning summary",
    "my summary for today",
    "the summary for today",
    "a summary for today",
    "my summary of today",
    "the summary of today",
    "a summary of today",
    "my summary of the day",
    "the summary of the day",
    "a summary of the day",
    "the summary of my day",
    "a summary of my day",
];

/// The whole requests for it that name no summary.
const SUMMARY_PHRASES: &[&str] = &["summarize my day", "summarise my day", "sum up my day"];

/// Whether the whole line asks for the summary of the day.
fn is_summary_request(trimmed: &str) -> bool {
    let core = question_core(trimmed);
    let request = strip_request_prefixes(&core);
    let named = SUMMARY_LEADS
        .iter()
        .find_map(|lead| request.strip_prefix(lead))
        .unwrap_or(request);
    SUMMARY_NAMES.contains(&named) || SUMMARY_PHRASES.contains(&request)
}

/// The whole requests for a new conversation. "Let's" reads as "let" here.
const NEW_CONVERSATION_PHRASES: &[&str] = &[
    "new conversation",
    "a new conversation",
    "start a new conversation",
    "start new conversation",
    "let start a new conversation",
    "lets start a new conversation",
    "start over",
    "let start over",
    "lets start over",
];

/// Whether the whole line asks for a new conversation. "I want to start over with
/// my diet" is left to the model.
fn is_new_conversation_request(trimmed: &str) -> bool {
    let Some(said) = after_the_name(trimmed) else {
        return false;
    };
    let core = question_core(said);
    NEW_CONVERSATION_PHRASES.contains(&strip_request_prefixes(&core))
}

/// How a request to carry on the last conversation begins, before what it names.
/// "Let's" reads as "let" here.
const CONTINUE_LEADS: &[&str] = &[
    "go back to",
    "let go back to",
    "lets go back to",
    "continue",
    "let continue",
    "lets continue",
    "resume",
    "return to",
    "carry on with",
];

/// What such a request names.
const LAST_CONVERSATIONS: &[&str] = &[
    "our last conversation",
    "the last conversation",
    "my last conversation",
    "our previous conversation",
    "the previous conversation",
    "my previous conversation",
    "our last chat",
    "the last chat",
    "my last chat",
    "our previous chat",
    "the previous chat",
    "my previous chat",
];

/// Whether the whole line asks to carry on the last conversation. "Go back to
/// our last conversation about Korea" is left to the model.
fn is_last_conversation_request(trimmed: &str) -> bool {
    let Some(said) = after_the_name(trimmed) else {
        return false;
    };
    let core = question_core(said);
    let request = strip_request_prefixes(&core);
    CONTINUE_LEADS.iter().any(|lead| {
        strip_whole_word(request, lead)
            .is_some_and(|named| LAST_CONVERSATIONS.contains(&named.trim_start()))
    })
}

/// The whole questions that ask whether the backup happened.
const BACKUP_PHRASES: &[&str] = &[
    "when was the last backup",
    "is my backup okay",
    "is my backup ok",
    "are my backups working",
    "show me the backup",
    "when was my last backup",
    "is the backup okay",
    "is the backup ok",
    "is my backup working",
    "is the backup working",
    "did the backup work",
    "are my backups okay",
    "are my backups ok",
    "show the backup",
    "show my backup",
    "show me my backup",
    "show me my backups",
];

/// What a line may end in to be about the backup, whatever comes before it.
const BACKUP_ENDINGS: &[&str] = &["last backup", "latest backup"];

/// The most words of a line that is still a question about the backup alone.
const MAX_BACKUP_QUESTION_WORDS: usize = 8;

/// Whether the line asks about the backup. Speech-to-text may write "back up" for
/// it, put words before the question, and hear "when was" as "that was", so its
/// end decides. Taking too much costs little: the stats open, and nothing changes.
fn is_backup_question(trimmed: &str) -> bool {
    let core = question_core(trimmed).replace("back up", "backup");
    core.split_whitespace().count() <= MAX_BACKUP_QUESTION_WORDS
        && BACKUP_PHRASES
            .iter()
            .chain(BACKUP_ENDINGS)
            .any(|ending| ends_in_words(&core, ending))
}

/// Whether `line` ends in the whole words of `ending`.
fn ends_in_words(line: &str, ending: &str) -> bool {
    line.strip_suffix(ending)
        .is_some_and(|before| before.is_empty() || before.ends_with(' '))
}

/// The whole requests to stop listening for the name. "Stop listening" alone is
/// none of them: it may be about a recording or the music.
const NAME_OFF_PHRASES: &[&str] = &[
    "stop listening for your name",
    "don't listen for your name",
    "do not listen for your name",
];

/// The whole requests to listen for the name.
const NAME_ON_PHRASES: &[&str] = &["listen for your name", "start listening for your name"];

/// Whether the whole line switches listening for the name, with the usual polite
/// words ("Jarvis, could you please stop listening for your name?").
fn switched_by_phrase(trimmed: &str) -> Option<WakeWordSwitch> {
    let core = question_core(trimmed);
    let request = strip_request_prefixes(&core);
    if NAME_OFF_PHRASES.contains(&request) {
        Some(WakeWordSwitch::Off)
    } else if NAME_ON_PHRASES.contains(&request) {
        Some(WakeWordSwitch::On)
    } else {
        None
    }
}

/// Words that may stand before and after one of these questions.
const BEFORE_A_QUESTION: &[&str] = &["hey", "hi", "jarvis", "okay", "ok", "so", "please"];
const AFTER_A_QUESTION: &[&str] = &["jarvis", "please", "again", "now", "right"];

/// Whether the whole line asks what Jarvis can do. "What can you do about the
/// noise?" is left to the model.
fn is_abilities_question(trimmed: &str) -> bool {
    ABILITIES_PHRASES.contains(&question_core(trimmed).as_str())
}

/// Whether the whole line asks which panel is on the screen.
fn is_screen_question(trimmed: &str) -> bool {
    SCREEN_PHRASES.contains(&question_core(trimmed).as_str())
}

/// Whether the whole line asks whether there is internet. "Is Darren online?" is
/// left to the model.
fn is_online_question(trimmed: &str) -> bool {
    ONLINE_PHRASES.contains(&question_core(trimmed).as_str())
}

/// A question without its case, punctuation and the words that do not change it.
fn question_core(trimmed: &str) -> String {
    let words = words(trimmed);
    let mut core = words.as_slice();
    while let Some((first, rest)) = core.split_first()
        && BEFORE_A_QUESTION.contains(&first.as_str())
    {
        core = rest;
    }
    while let Some((last, rest)) = core.split_last()
        && AFTER_A_QUESTION.contains(&last.as_str())
    {
        core = rest;
    }
    core.join(" ")
}

/// "forget that", optionally followed by punctuation and/or "please".
fn is_deictic_suffix(suffix: &str) -> bool {
    let suffix = suffix
        .trim()
        .trim_start_matches(is_punctuation)
        .trim_start();
    suffix.is_empty()
        || strip_leading_phrase(suffix, "please")
            .is_some_and(|rest| rest.trim().chars().all(is_punctuation))
}

fn is_punctuation(character: char) -> bool {
    ".!?,;:".contains(character)
}

fn strip_leading_phrase<'a>(input: &'a str, phrase: &str) -> Option<&'a str> {
    input
        .get(..phrase.len())
        .filter(|prefix| prefix.eq_ignore_ascii_case(phrase))
        .map(|_| &input[phrase.len()..])
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/command_tests.rs"]
mod tests;
