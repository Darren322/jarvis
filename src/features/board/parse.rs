//! One ticket file and one spec file, read from their text
//! (the shapes in `docs/agents/issue-tracker.md`).

use thiserror::Error;

use super::text::{closing, plain};

/// The `Status:` of a ticket file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TicketStatus {
    NeedsTriage,
    NeedsInfo,
    ReadyForAgent,
    ReadyForHuman,
    InProgress,
    InReview,
    Done,
    Wontfix,
}

impl TicketStatus {
    fn from_word(word: &str) -> Option<Self> {
        Some(match word {
            "needs-triage" => Self::NeedsTriage,
            "needs-info" => Self::NeedsInfo,
            "ready-for-agent" => Self::ReadyForAgent,
            "ready-for-human" => Self::ReadyForHuman,
            // `claimed` and `resolved` are the tracker's words for a map's tickets.
            "in-progress" | "claimed" => Self::InProgress,
            "in-review" => Self::InReview,
            "done" | "resolved" => Self::Done,
            "wontfix" => Self::Wontfix,
            _ => return None,
        })
    }

    /// Its word, the tracker's other words apart.
    pub(super) const fn word(self) -> &'static str {
        match self {
            Self::NeedsTriage => "needs-triage",
            Self::NeedsInfo => "needs-info",
            Self::ReadyForAgent => "ready-for-agent",
            Self::ReadyForHuman => "ready-for-human",
            Self::InProgress => "in-progress",
            Self::InReview => "in-review",
            Self::Done => "done",
            Self::Wontfix => "wontfix",
        }
    }
}

/// What a ticket file says, as plain lines that are not yet cut to any limit.
#[derive(Debug, Eq, PartialEq)]
pub(super) struct Ticket {
    pub(super) status: TicketStatus,
    /// What stands in brackets after the status.
    pub(super) note: Option<String>,
    /// The first heading, without its number.
    pub(super) title: Option<String>,
    /// The first paragraph of "What to build".
    pub(super) goal: Option<String>,
    /// The acceptance criteria, in the order of the file.
    pub(super) checks: Vec<Check>,
}

/// One acceptance criterion as its file has it, not cut.
#[derive(Debug, Eq, PartialEq)]
pub(super) struct Check {
    pub(super) text: String,
    pub(super) met: bool,
}

/// Why a ticket file cannot be placed on the board.
#[derive(Debug, Error, Eq, PartialEq)]
pub(crate) enum TicketError {
    #[error("it has no Status line")]
    NoStatus,
    #[error("its status {0:?} is not one the board knows")]
    UnknownStatus(String),
}

/// What a `spec.md` says that the board needs.
#[derive(Debug, Default, Eq, PartialEq)]
pub(super) struct Spec {
    pub(super) title: Option<String>,
    /// Planned and put aside: without ticket files it is a card of its own.
    pub(super) is_parked: bool,
    /// The first paragraph of the Problem Statement.
    pub(super) problem: Option<String>,
}

const GOAL_LABEL: &str = "**What to build:**";
const CRITERIA_HEADING: &str = "## Acceptance criteria";
const PROBLEM_HEADING: &str = "## Problem Statement";

pub(super) fn ticket(text: &str) -> Result<Ticket, TicketError> {
    let (word, rest) = status_line(text).ok_or(TicketError::NoStatus)?;
    let status =
        TicketStatus::from_word(word).ok_or_else(|| TicketError::UnknownStatus(word.to_owned()))?;
    let mut lines = text.lines();
    let goal = lines
        .find_map(|line| line.strip_prefix(GOAL_LABEL))
        .and_then(|inline| paragraph(inline, lines));
    Ok(Ticket {
        status,
        note: note(rest),
        title: title(text).map(|title| plain(without_number(title))),
        goal,
        checks: checks(text),
    })
}

pub(super) fn spec(text: &str) -> Spec {
    let mut lines = text.lines();
    let problem = lines
        .find(|line| line.trim_end() == PROBLEM_HEADING)
        .and_then(|_| paragraph("", lines));
    Spec {
        title: title(text).map(plain),
        is_parked: status_line(text).is_some_and(|(word, _)| word == "parked"),
        problem,
    }
}

/// The status word of the header, the lines above the first section, and what
/// follows it on its line.
fn status_line(text: &str) -> Option<(&str, &str)> {
    let value = text
        .lines()
        .take_while(|line| !line.starts_with("## "))
        .find_map(|line| line.strip_prefix("Status:"))?
        .trim();
    let end = value
        .find(|character: char| character.is_whitespace() || "(;,".contains(character))
        .unwrap_or(value.len());
    Some(value.split_at(end))
}

/// The words in the brackets that follow the status, if it has any.
fn note(rest: &str) -> Option<String> {
    let bracketed = rest.trim_start();
    if !bracketed.starts_with('(') {
        return None;
    }
    let end = closing(bracketed, '(', ')').unwrap_or(bracketed.len());
    Some(plain(&bracketed[1..end])).filter(|note| !note.is_empty())
}

fn title(text: &str) -> Option<&str> {
    text.lines().find_map(|line| line.strip_prefix("# "))
}

/// "04: The Calendar Panel" without "04:".
fn without_number(title: &str) -> &str {
    match title.split_once(':') {
        Some((number, rest)) if number.chars().all(|digit| digit.is_ascii_digit()) => rest,
        _ => title,
    }
}

/// The paragraph that begins with `inline`, the words after its label, and goes
/// on in `lines`. When it is a list, its first item.
fn paragraph<'a>(inline: &'a str, lines: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut words = vec![inline.trim()];
    words.retain(|word| !word.is_empty());
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            if words.is_empty() {
                continue;
            }
            break;
        }
        if line.starts_with('#') || line.starts_with("```") {
            break;
        }
        match list_item(line) {
            Some(item) if words.is_empty() => words.push(item),
            Some(_) => break,
            None => words.push(line),
        }
    }
    Some(plain(&words.join(" "))).filter(|paragraph| !paragraph.is_empty())
}

/// The words of a list item, without its bullet or number.
fn list_item(line: &str) -> Option<&str> {
    if let Some(item) = ["- ", "* ", "+ "]
        .iter()
        .find_map(|bullet| line.strip_prefix(bullet))
    {
        return Some(item);
    }
    let (number, item) = line.split_once(". ")?;
    (!number.is_empty() && number.chars().all(|digit| digit.is_ascii_digit())).then_some(item)
}

/// A criterion that begins on this line: whether its box is ticked, and its words.
fn checkbox(line: &str) -> Option<(bool, &str)> {
    let boxed = line.trim_start().strip_prefix("- [")?;
    let mut characters = boxed.chars();
    let met = match characters.next()? {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    Some((met, characters.as_str().strip_prefix(']')?))
}

/// The criteria of the "Acceptance criteria" section, each with the lines that
/// carry it on.
fn checks(text: &str) -> Vec<Check> {
    let section = text
        .lines()
        .skip_while(|line| line.trim_end() != CRITERIA_HEADING)
        .skip(1)
        .take_while(|line| !line.starts_with("## "));
    let mut found: Vec<(bool, String)> = Vec::new();
    // Whether the next line can still belong to the last criterion.
    let mut is_open = false;
    for line in section {
        if let Some((met, words)) = checkbox(line) {
            found.push((met, words.to_owned()));
            is_open = true;
            continue;
        }
        let words = line.trim();
        let is_indented = line.starts_with(char::is_whitespace);
        let starts_something_else =
            !is_indented && (list_item(words).is_some() || words.starts_with('#'));
        is_open &= !words.is_empty() && !starts_something_else;
        if is_open && let Some((_, criterion)) = found.last_mut() {
            criterion.push(' ');
            criterion.push_str(list_item(words).unwrap_or(words));
        }
    }
    found
        .into_iter()
        .map(|(met, words)| Check {
            text: plain(&words),
            met,
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/features/board/parse_tests.rs"]
mod tests;
