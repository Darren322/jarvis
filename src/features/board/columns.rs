//! The merged cards sorted into the board's columns, every text and list cut to
//! what the message holds (work-board B1, B4).

use std::{cmp::Reverse, num::NonZeroU32};

use jiff::{Timestamp, tz::TimeZone};
use orb_protocol::{
    BoardCard, BoardCheck, BoardColumn, BoardColumnName, BoardPanel, MAX_BOARD_AREA_CHARS,
    MAX_BOARD_CHECK_CHARS, MAX_BOARD_CHECKS, MAX_BOARD_GOAL_CHARS, MAX_BOARD_NOTE_CHARS,
    MAX_BOARD_TITLE_CHARS,
};

use super::{
    merge::{Card, MergedCheck, Source},
    text::cut,
};

const PLANNED_AREA: &str = "Planned";
const PLANNED_NOTE: &str = "Not planned in detail yet";

/// The board of `cards`: in each column the cards Darren moved there first, the
/// newest move first, and then the rest as they come.
pub(super) fn panel(cards: &[Card<'_>], as_of: String) -> BoardPanel {
    let column = |name: BoardColumnName| {
        let mut here: Vec<&Card<'_>> = cards.iter().filter(|card| card.column == name).collect();
        here.sort_by_key(|card| Reverse(card.moved));
        BoardColumn {
            total: count(here.len()),
            cards: here.into_iter().take(name.max_cards()).map(face).collect(),
        }
    };
    BoardPanel::new(
        as_of,
        column(BoardColumnName::Todo),
        column(BoardColumnName::Doing),
        column(BoardColumnName::Waiting),
        column(BoardColumnName::Done),
        column(BoardColumnName::Bin),
    )
    .expect("every text and list was cut to its limit")
}

/// "Files of 29 December": the day of the newest change, where the Pi is.
pub(super) fn as_of(newest: Option<Timestamp>, zone: TimeZone) -> String {
    match newest {
        Some(changed) => changed
            .to_zoned(zone)
            .strftime("Files of %-d %B")
            .to_string(),
        None => "Files of an unknown day".to_owned(),
    }
}

/// How many of `count` there are, as the message counts.
fn count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The epic's title and the ticket's number. A long title gives way, so that
/// the number stays.
fn area(epic: &str, number: &str) -> String {
    if number.is_empty() {
        return cut(epic, MAX_BOARD_AREA_CHARS);
    }
    let room = MAX_BOARD_AREA_CHARS.saturating_sub(number.len() + 1);
    cut(
        &format!("{} {number}", cut(epic, room)),
        MAX_BOARD_AREA_CHARS,
    )
}

/// The card as the screen gets it.
fn face(card: &Card<'_>) -> BoardCard {
    let (area, title, note, goal) = match card.source {
        Source::Ticket { epic, file } => {
            let ticket = &file.ticket;
            (
                area(epic, file.number()),
                ticket.title.as_deref().unwrap_or(&file.name),
                ticket.note.as_deref(),
                ticket.goal.as_deref(),
            )
        }
        Source::Planned { title, problem } => {
            (PLANNED_AREA.to_owned(), title, Some(PLANNED_NOTE), problem)
        }
    };
    BoardCard {
        id: card.id.clone(),
        area,
        title: cut(title, MAX_BOARD_TITLE_CHARS),
        note: note.map(|note| cut(note, MAX_BOARD_NOTE_CHARS)),
        goal: goal.map(|goal| cut(goal, MAX_BOARD_GOAL_CHARS)),
        checks: checks(&card.checks),
        met: count(card.checks.len() - card.open_checks()),
        total: count(card.checks.len()),
    }
}

/// The checks that are sent: open ones first, each group in the order of the
/// file, each with its number there.
fn checks(checks: &[MergedCheck<'_>]) -> Vec<BoardCheck> {
    let mut numbered: Vec<(NonZeroU32, &MergedCheck<'_>)> = (0..)
        .map(|index| NonZeroU32::MIN.saturating_add(index))
        .zip(checks)
        .collect();
    numbered.sort_by_key(|(_, check)| check.met);
    numbered
        .into_iter()
        .take(MAX_BOARD_CHECKS)
        .map(|(number, check)| BoardCheck {
            number,
            text: cut(check.text, MAX_BOARD_CHECK_CHARS),
            met: check.met,
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/features/board/columns_tests.rs"]
mod tests;
