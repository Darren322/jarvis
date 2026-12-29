use orb_protocol::{BoardCardId, BoardColumnName};

use super::*;
use crate::features::board::parse::Check;
use crate::storage::{KeptTick, TickId};

use BoardColumnName::{Bin, Doing, Done, Todo, Waiting};

fn id(text: &str) -> BoardCardId {
    BoardCardId::try_from(text.to_owned()).expect("a card's id")
}

fn file(name: &str, status: TicketStatus, checks: &[(&str, bool)]) -> TicketFile {
    TicketFile {
        id: id(&format!("e/{name}")),
        name: name.to_owned(),
        ticket: Ticket {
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
        },
    }
}

/// The epic "e" with `tickets`, or a planned spec with none.
fn epic(tickets: Vec<TicketFile>) -> Epic {
    Epic {
        slug: "e".to_owned(),
        id: Some(id("e")),
        spec: Some(Spec {
            title: None,
            is_parked: tickets.is_empty(),
            problem: None,
        }),
        has_ticket_files: !tickets.is_empty(),
        tickets,
    }
}

fn moved(row: i64, card: &str, to: KeptPlace, file_said: &str) -> KeptMove {
    KeptMove {
        id: MoveId(row),
        card: card.to_owned(),
        to,
        file_said: file_said.to_owned(),
    }
}

fn ticked(row: i64, card: &str, check_text: &str, met: bool) -> KeptTick {
    KeptTick {
        id: TickId(row),
        card: card.to_owned(),
        check_text: check_text.to_owned(),
        met,
    }
}

fn kept(moves: Vec<KeptMove>, ticks: Vec<KeptTick>) -> KeptChanges {
    KeptChanges { moves, ticks }
}

fn places(merged: &Merged<'_>) -> Vec<(String, BoardColumnName, bool)> {
    merged
        .cards
        .iter()
        .map(|card| {
            (
                card.id.as_str().to_owned(),
                card.column,
                card.moved.is_some(),
            )
        })
        .collect()
}

#[test]
fn a_move_holds_while_the_file_says_the_same_status() {
    use TicketStatus as S;
    // (the status now, what the row kept, the row's place, where the card is,
    // whether the row is finished). The row was made when the file said
    // "ready-for-agent".
    let cases = [
        (S::ReadyForAgent, KeptPlace::Doing, Some(Doing), false),
        (S::ReadyForAgent, KeptPlace::Bin, Some(Bin), false),
        (S::ReadyForAgent, KeptPlace::Done, Some(Done), false),
        // Another status of the same column: the file wins all the same.
        (S::NeedsTriage, KeptPlace::Doing, Some(Todo), true),
        (S::InProgress, KeptPlace::Bin, Some(Doing), true),
        // Off the board, and the row with it.
        (S::Wontfix, KeptPlace::Doing, None, true),
    ];
    for (status, to, column, is_finished) in cases {
        let epics = [epic(vec![file("01-a", status, &[])])];
        let rows = kept(vec![moved(7, "e/01-a", to, "ready-for-agent")], vec![]);

        let merged = merge(&epics, &rows);

        let card = merged.cards.first().map(|card| card.column);
        assert_eq!(card, column, "{status:?} {to:?}");
        let expected = if is_finished { vec![MoveId(7)] } else { vec![] };
        assert_eq!(merged.finished.moves, expected, "{status:?} {to:?}");
        if let Some(card) = merged.cards.first() {
            assert_eq!(card.moved.is_some(), !is_finished, "{status:?} {to:?}");
        }
    }
}

#[test]
fn a_move_to_where_the_file_puts_the_card_is_finished() {
    let epics = [epic(vec![file("01-a", TicketStatus::InProgress, &[])])];
    let rows = kept(
        vec![moved(7, "e/01-a", KeptPlace::Doing, "in-progress")],
        vec![],
    );

    let merged = merge(&epics, &rows);

    assert_eq!(places(&merged), [("e/01-a".to_owned(), Doing, false)]);
    assert_eq!(merged.finished.moves, [MoveId(7)]);
}

#[test]
fn a_planned_specs_move_holds_until_it_is_no_longer_a_planned_card() {
    let rows = || kept(vec![moved(7, "e", KeptPlace::Waiting, "planned")], vec![]);

    let still_planned = [epic(vec![])];
    let merged = merge(&still_planned, &rows());
    assert_eq!(places(&merged), [("e".to_owned(), Waiting, true)]);
    assert!(merged.finished.is_empty());

    let mut not_parked = epic(vec![]);
    not_parked.spec.as_mut().expect("has a spec").is_parked = false;
    let with_tickets = epic(vec![file("01-a", TicketStatus::ReadyForAgent, &[])]);
    let mut with_a_broken_ticket = epic(vec![]);
    with_a_broken_ticket.has_ticket_files = true;
    for epics in [[not_parked], [with_tickets], [with_a_broken_ticket]] {
        let merged = merge(&epics, &rows());

        assert!(merged.cards.iter().all(|card| card.column != Waiting));
        assert_eq!(merged.finished.moves, [MoveId(7)]);
    }
}

#[test]
fn a_tick_holds_until_the_file_has_caught_up_or_lost_the_check() {
    // (the file's checks, the kept tick's value, what the card shows, finished)
    type Case = (&'static [(&'static str, bool)], bool, &'static [bool], bool);
    let cases: [Case; 7] = [
        (&[("x", false)], true, &[true], false),
        (&[("x", true)], false, &[false], false),
        (&[("x", true)], true, &[true], true),
        (&[("y", false)], true, &[false], true),
        (&[], true, &[], true),
        // Checks that read the same are ticked together, and the row stays until
        // the file has all of them.
        (&[("x", false), ("x", false)], true, &[true, true], false),
        (&[("x", true), ("x", false)], true, &[true, true], false),
    ];
    for (checks, met, shown, is_finished) in cases {
        let epics = [epic(vec![file("01-a", TicketStatus::InProgress, checks)])];
        let rows = kept(vec![], vec![ticked(9, "e/01-a", "x", met)]);

        let merged = merge(&epics, &rows);

        let card: Vec<bool> = merged.cards[0].checks.iter().map(|c| c.met).collect();
        assert_eq!(card, shown, "{checks:?} {met}");
        let expected = if is_finished { vec![TickId(9)] } else { vec![] };
        assert_eq!(merged.finished.ticks, expected, "{checks:?} {met}");
    }
}

/// Only what was read can finish a row.
#[test]
fn the_rows_of_files_that_were_not_read_stay() {
    let rows = kept(
        vec![
            moved(1, "e/01-gone", KeptPlace::Bin, "done"),
            moved(2, "e", KeptPlace::Bin, "planned"),
            moved(3, "other/01-a", KeptPlace::Bin, "done"),
        ],
        vec![ticked(4, "e/01-gone", "x", true)],
    );
    let mut unread_spec = epic(vec![]);
    unread_spec.spec = None;

    for epics in [vec![], vec![unread_spec]] {
        let merged = merge(&epics, &rows);

        assert!(merged.cards.is_empty());
        assert_eq!(merged.finished, FinishedRows::default());
    }
}
