use std::num::NonZeroU32;

use orb_protocol::{BoardCardId, BoardColumnName};

use super::*;
use crate::features::board::{
    merge::{Epic, TicketFile, merge},
    parse::{Check, Spec, Ticket, TicketStatus},
};
use crate::storage::{KeptChanges, KeptMove, MoveId};

use BoardColumnName::{Bin, Doing, Done, Todo, Waiting};

fn id(text: &str) -> BoardCardId {
    BoardCardId::try_from(text.to_owned()).expect("a card's id")
}

fn epic(status: TicketStatus, checks: &[(&str, bool)]) -> [Epic; 1] {
    let ticket = Ticket {
        status,
        note: None,
        title: None,
        goal: None,
        checks: checks
            .iter()
            .map(|&(text, met)| Check {
                text: text.to_owned(),
                met,
            })
            .collect(),
    };
    [Epic {
        slug: "e".to_owned(),
        id: Some(id("e")),
        spec: Some(Spec::default()),
        tickets: vec![TicketFile {
            id: id("e/01-a"),
            name: "01-a".to_owned(),
            ticket,
        }],
        has_ticket_files: true,
    }]
}

/// The kept move of "e/01-a", or none.
fn rows(moved: Option<(KeptPlace, &str)>) -> KeptChanges {
    KeptChanges {
        moves: moved
            .map(|(to, file_said)| KeptMove {
                id: MoveId(1),
                card: "e/01-a".to_owned(),
                to,
                file_said: file_said.to_owned(),
            })
            .into_iter()
            .collect(),
        ticks: vec![],
    }
}

fn decided(
    epics: &[Epic],
    kept: &KeptChanges,
    change: &BoardChange,
) -> Result<Option<BoardEdit>, Refusal> {
    decide(&merge(epics, kept).cards, change)
}

fn move_to(to: BoardColumnName) -> BoardChange {
    BoardChange::Move {
        card: id("e/01-a"),
        to,
    }
}

fn tick(number: u32, met: bool) -> BoardChange {
    BoardChange::Tick {
        card: id("e/01-a"),
        number: NonZeroU32::new(number).expect("counted from 1"),
        met,
    }
}

fn keep(to: KeptPlace, file_said: &str) -> Option<BoardEdit> {
    Some(BoardEdit::KeepMove {
        card: "e/01-a".to_owned(),
        to,
        file_said: file_said.to_owned(),
    })
}

fn drop_move() -> Option<BoardEdit> {
    Some(BoardEdit::DropMove {
        card: "e/01-a".to_owned(),
    })
}

#[test]
fn a_move_is_kept_with_what_the_file_says_or_takes_the_row_away() {
    let epics = epic(TicketStatus::NeedsInfo, &[]);
    let binned = Some((KeptPlace::Bin, "needs-info"));
    let cases = [
        (None, Todo, keep(KeptPlace::Todo, "needs-info")),
        (None, Doing, keep(KeptPlace::Doing, "needs-info")),
        (None, Done, keep(KeptPlace::Done, "needs-info")),
        (None, Bin, keep(KeptPlace::Bin, "needs-info")),
        (binned, Doing, keep(KeptPlace::Doing, "needs-info")),
        // Back to where the file has it.
        (binned, Waiting, drop_move()),
        (None, Waiting, drop_move()),
        // Where it already is.
        (binned, Bin, None),
    ];
    for (row, to, expected) in cases {
        assert_eq!(
            decided(&epics, &rows(row), &move_to(to)),
            Ok(expected),
            "{row:?} {to:?}"
        );
    }
}

#[test]
fn to_done_is_refused_while_checks_are_open() {
    let two_open = [("a", false), ("b", true), ("c", false)];
    assert_eq!(
        decided(
            &epic(TicketStatus::InProgress, &two_open),
            &rows(None),
            &move_to(Done)
        ),
        Err(Refusal::NotDone { open: 2 })
    );
    // Darren's own ticks count.
    let epics = epic(TicketStatus::InProgress, &[("a", false)]);
    let mut ticked = rows(None);
    ticked.ticks.push(crate::storage::KeptTick {
        id: crate::storage::TickId(1),
        card: "e/01-a".to_owned(),
        check_text: "a".to_owned(),
        met: true,
    });
    assert_eq!(
        decided(&epics, &ticked, &move_to(Done)),
        Ok(keep(KeptPlace::Done, "in-progress"))
    );
}

/// Undo of a binned card whose file says done must work, open checks or not.
#[test]
fn a_binned_card_goes_back_to_the_done_its_file_says() {
    let epics = epic(TicketStatus::Done, &[("a", false)]);
    let binned = rows(Some((KeptPlace::Bin, "done")));

    assert_eq!(decided(&epics, &binned, &move_to(Done)), Ok(drop_move()));
}

#[test]
fn an_unknown_card_or_check_is_refused() {
    let epics = epic(TicketStatus::InProgress, &[("a", false), ("b", false)]);
    let other = BoardChange::Move {
        card: id("e/02-b"),
        to: Bin,
    };
    let cases = [
        (other, true),
        (tick(2, true), false),
        (tick(3, true), true),
        (tick(u32::MAX, true), true),
    ];
    for (change, is_gone) in cases {
        let decision = decided(&epics, &rows(None), &change);
        assert_eq!(decision == Err(Refusal::Gone), is_gone, "{change:?}");
    }
    // A wontfix ticket is off the board.
    let epics = epic(TicketStatus::Wontfix, &[("a", false)]);
    for change in [move_to(Todo), tick(1, true)] {
        assert_eq!(
            decided(&epics, &rows(None), &change),
            Err(Refusal::Gone),
            "{change:?}"
        );
    }
}

#[test]
fn a_tick_is_kept_by_the_checks_text_unless_the_file_has_it_so() {
    let keep_tick = |text: &str, met| BoardEdit::KeepTick {
        card: "e/01-a".to_owned(),
        check_text: text.to_owned(),
        met,
    };
    let drop_tick = |text: &str| BoardEdit::DropTick {
        card: "e/01-a".to_owned(),
        check_text: text.to_owned(),
    };
    let checks = [("a", false), ("b", true), ("c", true), ("c", false)];
    let epics = epic(TicketStatus::InProgress, &checks);
    let cases = [
        (1, true, keep_tick("a", true)),
        (1, false, drop_tick("a")),
        (2, false, keep_tick("b", false)),
        (2, true, drop_tick("b")),
        // One of the two "c" differs from the wish, whichever was tapped.
        (3, true, keep_tick("c", true)),
        (4, false, keep_tick("c", false)),
    ];
    for (number, met, expected) in cases {
        assert_eq!(
            decided(&epics, &rows(None), &tick(number, met)),
            Ok(Some(expected)),
            "{number} {met}"
        );
    }
}
