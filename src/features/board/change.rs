//! What a move or a tick from the screen does to the board (work-board 03).

use std::num::NonZeroU32;

use orb_protocol::{BoardCardId, BoardColumnName};

use super::merge::Card;
use crate::storage::{BoardEdit, KeptPlace};

/// One change from the screen. Untrusted input: it can only name a card and a
/// place, or a card and one of its checks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum BoardChange {
    Move {
        card: BoardCardId,
        to: BoardColumnName,
    },
    Tick {
        card: BoardCardId,
        /// The check's place in its file.
        number: NonZeroU32,
        met: bool,
    },
}

impl BoardChange {
    pub(crate) fn card(&self) -> &BoardCardId {
        match self {
            Self::Move { card, .. } | Self::Tick { card, .. } => card,
        }
    }
}

/// Why the board does not take a change.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Refusal {
    /// The card or the check is not there.
    Gone,
    NotDone {
        open: usize,
    },
}

/// What to keep for `change`; `None` when the board is already so.
pub(super) fn decide(
    cards: &[Card<'_>],
    change: &BoardChange,
) -> Result<Option<BoardEdit>, Refusal> {
    let card = cards
        .iter()
        .find(|card| card.id == change.card())
        .ok_or(Refusal::Gone)?;
    let id = card.id.as_str().to_owned();
    match *change {
        BoardChange::Move { to, .. } => {
            // Asked first: going back to where the file has it is always allowed.
            if to == card.home {
                return Ok(Some(BoardEdit::DropMove { card: id }));
            }
            if to == card.column {
                return Ok(None);
            }
            let open = card.open_checks();
            if to == BoardColumnName::Done && open > 0 {
                return Err(Refusal::NotDone { open });
            }
            Ok(Some(BoardEdit::KeepMove {
                card: id,
                to: place(to),
                file_said: card.file_says().to_owned(),
            }))
        }
        BoardChange::Tick { number, met, .. } => {
            let check = usize::try_from(number.get() - 1)
                .ok()
                .and_then(|index| card.checks.get(index))
                .ok_or(Refusal::Gone)?;
            let check_text = check.text.to_owned();
            let file_has_it = card
                .checks
                .iter()
                .filter(|other| other.text == check.text)
                .all(|other| other.met_in_file == met);
            Ok(Some(if file_has_it {
                BoardEdit::DropTick {
                    card: id,
                    check_text,
                }
            } else {
                BoardEdit::KeepTick {
                    card: id,
                    check_text,
                    met,
                }
            }))
        }
    }
}

fn place(column: BoardColumnName) -> KeptPlace {
    match column {
        BoardColumnName::Todo => KeptPlace::Todo,
        BoardColumnName::Doing => KeptPlace::Doing,
        BoardColumnName::Waiting => KeptPlace::Waiting,
        BoardColumnName::Done => KeptPlace::Done,
        BoardColumnName::Bin => KeptPlace::Bin,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/board/change_tests.rs"]
mod tests;
