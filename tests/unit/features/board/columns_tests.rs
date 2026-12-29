use jiff::{Timestamp, tz::TimeZone};
use std::num::NonZeroU32;

use orb_protocol::{BoardCard, BoardCardId, BoardCheck, BoardColumn};

use super::*;
use crate::features::board::{
    merge::{Epic, TicketFile, merge},
    parse::{Check, Spec, Ticket, TicketStatus},
};
use crate::storage::{KeptChanges, KeptMove, KeptPlace, MoveId};

fn id(text: &str) -> BoardCardId {
    BoardCardId::try_from(text.to_owned()).expect("a card's id")
}

fn number(number: u32) -> NonZeroU32 {
    NonZeroU32::new(number).expect("counted from 1")
}

fn ticket(status: TicketStatus, title: &str) -> Ticket {
    Ticket {
        status,
        note: None,
        title: Some(title.to_owned()),
        goal: None,
        checks: vec![],
    }
}

fn file(name: &str, ticket: Ticket) -> TicketFile {
    TicketFile {
        id: id(&format!("e/{name}")),
        name: name.to_owned(),
        ticket,
    }
}

fn epic(slug: &str, title: &str, tickets: Vec<TicketFile>) -> Epic {
    Epic {
        slug: slug.to_owned(),
        id: Some(id(slug)),
        spec: Some(Spec {
            title: Some(title.to_owned()),
            is_parked: false,
            problem: None,
        }),
        has_ticket_files: !tickets.is_empty(),
        tickets,
    }
}

fn parked(slug: &str, title: &str) -> Epic {
    let mut epic = epic(slug, title, vec![]);
    let spec = epic.spec.as_mut().expect("has a spec");
    spec.is_parked = true;
    spec.problem = Some("It is not there yet.".to_owned());
    epic
}

fn board(epics: Vec<Epic>) -> BoardPanel {
    panel(
        &merge(&epics, &KeptChanges::default()).cards,
        "Files of today".to_owned(),
    )
}

fn titles(column: &BoardColumn) -> Vec<&str> {
    column
        .cards
        .iter()
        .map(|card| card.title.as_str())
        .collect()
}

#[test]
fn every_status_lands_in_its_column() {
    use TicketStatus as S;
    // (status, column of its card)
    let cases = [
        (S::NeedsTriage, Some(0)),
        (S::ReadyForAgent, Some(0)),
        (S::InProgress, Some(1)),
        (S::ReadyForHuman, Some(2)),
        (S::NeedsInfo, Some(2)),
        (S::InReview, Some(2)),
        (S::Done, Some(3)),
        (S::Wontfix, None),
    ];
    for (status, column) in cases {
        let board = board(vec![epic(
            "e",
            "E",
            vec![file("01-a", ticket(status, "A"))],
        )]);
        let columns = [
            board.todo(),
            board.doing(),
            board.waiting(),
            board.done(),
            board.bin(),
        ];
        for (index, shown) in columns.into_iter().enumerate() {
            let expected = u32::from(column == Some(index));
            assert_eq!(shown.total, expected, "{status:?} column {index}");
            assert_eq!(shown.cards.len(), expected as usize, "{status:?}");
        }
    }
}

#[test]
fn a_column_is_in_the_order_of_epics_and_numbers_with_planned_specs_last() {
    let todo = |title: &str| ticket(TicketStatus::ReadyForAgent, title);
    let board = board(vec![
        parked("a-planned", "Planned first by name"),
        epic(
            "timers",
            "Timers",
            vec![file("10-c", todo("t10")), file("9-b", todo("t9"))],
        ),
        epic("calendar", "Calendar", vec![file("02-a", todo("c2"))]),
        parked("z-planned", "Planned last by name"),
    ]);

    assert_eq!(
        titles(board.todo()),
        [
            "c2",
            "t9",
            "t10",
            "Planned first by name",
            "Planned last by name"
        ]
    );
}

#[test]
fn a_parked_spec_without_ticket_files_is_one_planned_card() {
    let mut with_a_broken_file = parked("broken", "Broken");
    with_a_broken_file.has_ticket_files = true;
    let mut active = parked("active", "Active");
    active.spec.as_mut().expect("has a spec").is_parked = false;
    let started = {
        let mut epic = parked("started", "Started");
        epic.tickets = vec![file("01-a", ticket(TicketStatus::Done, "A"))];
        epic.has_ticket_files = true;
        epic
    };

    let board = board(vec![
        parked("panel-touch", "Touching the Panels"),
        with_a_broken_file,
        active,
        started,
    ]);

    assert_eq!(
        board.todo().cards,
        [BoardCard {
            id: id("panel-touch"),
            area: "Planned".to_owned(),
            title: "Touching the Panels".to_owned(),
            note: Some("Not planned in detail yet".to_owned()),
            goal: Some("It is not there yet.".to_owned()),
            checks: vec![],
            met: 0,
            total: 0,
        }]
    );
    assert_eq!(titles(board.done()), ["A"]);
}

#[test]
fn a_card_holds_its_ticket_with_the_open_checks_first() {
    let check = |text: &str, met| Check {
        text: text.to_owned(),
        met,
    };
    let sent = |place: u32, text: &str, met| BoardCheck {
        number: number(place),
        text: text.to_owned(),
        met,
    };
    let full = Ticket {
        note: Some("after the deploy".to_owned()),
        goal: Some("a Panel.".to_owned()),
        checks: vec![
            check("met 1", true),
            check("open 1", false),
            check("met 2", true),
            check("open 2", false),
        ],
        ..ticket(TicketStatus::ReadyForHuman, "The Calendar Panel")
    };

    let board = board(vec![epic(
        "calendar",
        "Google Calendar",
        vec![file("04-calendar-panel", full)],
    )]);

    assert_eq!(
        board.waiting().cards,
        [BoardCard {
            id: id("e/04-calendar-panel"),
            area: "Google Calendar 04".to_owned(),
            title: "The Calendar Panel".to_owned(),
            note: Some("after the deploy".to_owned()),
            goal: Some("a Panel.".to_owned()),
            // Each keeps its number in the file.
            checks: vec![
                sent(2, "open 1", false),
                sent(4, "open 2", false),
                sent(1, "met 1", true),
                sent(3, "met 2", true),
            ],
            met: 2,
            total: 4,
        }]
    );
}

#[test]
fn the_done_column_sends_its_first_100_cards_and_counts_them_all() {
    for (count, sent) in [(100, 100), (101, 100)] {
        let tickets = (1..=count)
            .map(|number| {
                let title = format!("t{number}");
                file(
                    &format!("{number:03}-x"),
                    ticket(TicketStatus::Done, &title),
                )
            })
            .collect();

        let board = board(vec![epic("e", "E", tickets)]);

        assert_eq!(board.done().total, count);
        assert_eq!(board.done().cards.len(), sent);
        assert_eq!(board.done().cards[99].title, "t100");
    }
}

/// So that a column's limit never hides what was just moved there.
#[test]
fn a_moved_card_comes_first_in_its_column_the_newest_move_first() {
    let tickets = (1..=14)
        .map(|number| {
            let status = if number > 12 {
                TicketStatus::ReadyForAgent
            } else {
                TicketStatus::InProgress
            };
            file(
                &format!("{number:02}-x"),
                ticket(status, &format!("t{number}")),
            )
        })
        .collect();
    let moved = |row, name: &str| KeptMove {
        id: MoveId(row),
        card: format!("e/{name}"),
        to: KeptPlace::Doing,
        file_said: "ready-for-agent".to_owned(),
    };
    let kept = KeptChanges {
        moves: vec![moved(1, "13-x"), moved(2, "14-x")],
        ticks: vec![],
    };
    let epics = [epic("e", "E", tickets)];

    let board = panel(&merge(&epics, &kept).cards, "Files of today".to_owned());

    assert_eq!(board.doing().total, 14);
    assert_eq!(titles(board.doing())[..4], ["t14", "t13", "t1", "t2"]);
    assert_eq!(titles(board.doing())[11], "t10");
}

#[test]
fn a_column_sends_its_first_12_cards_and_counts_them_all() {
    for (count, sent) in [(12, 12), (13, 12)] {
        let tickets = (1..=count)
            .map(|number| {
                let title = format!("t{number}");
                file(
                    &format!("{number:02}-x"),
                    ticket(TicketStatus::InProgress, &title),
                )
            })
            .collect();

        let board = board(vec![epic("e", "E", tickets)]);

        assert_eq!(board.doing().total, count);
        assert_eq!(board.doing().cards.len(), sent);
        assert_eq!(board.doing().cards[11].title, "t12");
    }
}

#[test]
fn a_card_sends_its_first_12_checks_open_ones_first_and_counts_them_all() {
    for (count, sent) in [(12, 12), (13, 12)] {
        // Every second check is met, the last one among them when `count` is 13.
        let checks = (0..count)
            .map(|index| Check {
                text: format!("c{index}"),
                met: index % 2 == 0,
            })
            .collect();
        let many = Ticket {
            checks,
            ..ticket(TicketStatus::InProgress, "A")
        };

        let board = board(vec![epic("e", "E", vec![file("01-a", many)])]);

        let card = &board.doing().cards[0];
        assert_eq!(card.checks.len(), sent);
        assert_eq!(card.total, count);
        assert_eq!(card.met, count.div_ceil(2));
        assert_eq!(card.checks[0].text, "c1");
        assert!(!card.checks[0].met);
        // The one left out is the last met one.
        let has_last_met = card.checks.iter().any(|check| check.text == "c12");
        assert!(!has_last_met);
    }
}

/// The limits as literals: a text at its limit is kept whole, one character more
/// is cut with an ellipsis.
#[test]
fn every_text_is_cut_to_its_limit() {
    let card = |length: usize| {
        let text = "a".repeat(length);
        let long = Ticket {
            note: Some(text.clone()),
            title: Some(text.clone()),
            goal: Some(text.clone()),
            checks: vec![Check {
                text: text.clone(),
                met: false,
            }],
            ..ticket(TicketStatus::InProgress, "")
        };
        board(vec![epic("e", "E", vec![file("01-a", long)])])
            .doing()
            .cards[0]
            .clone()
    };
    let cut = |limit: usize| format!("{}…", "a".repeat(limit - 1));
    let whole = |limit: usize| "a".repeat(limit);

    assert_eq!(card(90).title, whole(90));
    assert_eq!(card(91).title, cut(90));
    assert_eq!(card(160).note, Some(whole(160)));
    assert_eq!(card(161).note, Some(cut(160)));
    assert_eq!(card(160).checks[0].text, whole(160));
    assert_eq!(card(161).checks[0].text, cut(160));
    assert_eq!(card(400).goal, Some(whole(400)));
    assert_eq!(card(401).goal, Some(cut(400)));
}

#[test]
fn a_long_epic_title_is_cut_so_that_the_area_keeps_its_number() {
    let area = |title: &str, name: &str| {
        let a = ticket(TicketStatus::InProgress, "A");
        board(vec![epic("e", title, vec![file(name, a)])])
            .doing()
            .cards[0]
            .area
            .clone()
    };
    let cases = [
        ("a".repeat(37), "04-x", format!("{} 04", "a".repeat(37))),
        ("a".repeat(38), "04-x", format!("{}… 04", "a".repeat(36))),
        // A file without a number is its epic's.
        ("a".repeat(40), "notes", "a".repeat(40)),
        ("a".repeat(41), "notes", format!("{}…", "a".repeat(39))),
    ];
    for (title, name, expected) in cases {
        assert_eq!(area(&title, name), expected, "{title} {name}");
    }
}

#[test]
fn a_missing_title_is_the_name_of_the_file_or_the_directory() {
    let mut untitled = ticket(TicketStatus::InProgress, "");
    untitled.title = None;
    let mut nameless = epic("work-board", "", vec![file("01-read-it", untitled)]);
    nameless.spec.as_mut().expect("has a spec").title = None;
    let mut planned = parked("self-change", "");
    planned.spec.as_mut().expect("has a spec").title = None;

    let board = board(vec![nameless, planned]);

    assert_eq!(board.doing().cards[0].area, "work-board 01");
    assert_eq!(board.doing().cards[0].title, "01-read-it");
    assert_eq!(board.todo().cards[0].title, "self-change");
}

#[test]
fn the_board_says_of_which_day_the_files_are_in_the_time_of_the_pi() {
    // 29 December 2026, 16:30 UTC: the 30th already, eight hours to the east.
    let changed: Timestamp = "2026-12-29T16:30:00Z".parse().expect("a timestamp");
    let east = TimeZone::fixed(jiff::tz::offset(8));

    assert_eq!(as_of(Some(changed), TimeZone::UTC), "Files of 29 December");
    assert_eq!(as_of(Some(changed), east), "Files of 30 December");
    assert_eq!(as_of(None, TimeZone::UTC), "Files of an unknown day");
}
