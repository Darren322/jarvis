//! The board Panel (work-board 01): its message and its limits.

use orb_protocol::{
    BoardCard, BoardCheck, BoardColumn, BoardColumnName, BoardPanel, BoardPanelError,
    MAX_BOARD_AREA_CHARS, MAX_BOARD_AS_OF_CHARS, MAX_BOARD_CARDS, MAX_BOARD_CHECK_CHARS,
    MAX_BOARD_CHECKS, MAX_BOARD_GOAL_CHARS, MAX_BOARD_NOTE_CHARS, MAX_BOARD_TITLE_CHARS,
    MAX_TO_ORB_LINE_BYTES, PanelName, ProtocolError, ToOrb,
};

/// The UI's tests read this same line.
const A_BOARD: &str = r#"{"type":"show_board","as_of":"Files of 29 December","todo":{"total":3,"cards":[{"area":"Timers 11","title":"Rename a running timer","goal":"A running timer can get another name.","checks":[{"text":"The new name shows at once","met":false}],"met":0,"total":1},{"area":"Planned","title":"Touching the Panels","note":"Not planned in detail yet","checks":[],"met":0,"total":0}]},"doing":{"total":0,"cards":[]},"waiting":{"total":1,"cards":[{"area":"Google Calendar 04","title":"The Calendar Panel","note":"Darren sees it on the real screen","goal":"a Panel made for events.","checks":[{"text":"Darren has seen it","met":false},{"text":"It opens over the camera","met":true}],"met":1,"total":2}]},"done":70}"#;

fn check(text: &str, met: bool) -> BoardCheck {
    BoardCheck {
        text: text.to_owned(),
        met,
    }
}

fn card(area: &str, title: &str) -> BoardCard {
    BoardCard {
        area: area.to_owned(),
        title: title.to_owned(),
        note: None,
        goal: None,
        checks: vec![],
        met: 0,
        total: 0,
    }
}

fn column(total: u32, cards: Vec<BoardCard>) -> BoardColumn {
    BoardColumn { total, cards }
}

fn a_board() -> BoardPanel {
    let timer = BoardCard {
        goal: Some("A running timer can get another name.".to_owned()),
        checks: vec![check("The new name shows at once", false)],
        total: 1,
        ..card("Timers 11", "Rename a running timer")
    };
    let planned = BoardCard {
        note: Some("Not planned in detail yet".to_owned()),
        ..card("Planned", "Touching the Panels")
    };
    let calendar = BoardCard {
        note: Some("Darren sees it on the real screen".to_owned()),
        goal: Some("a Panel made for events.".to_owned()),
        checks: vec![
            check("Darren has seen it", false),
            check("It opens over the camera", true),
        ],
        met: 1,
        total: 2,
        ..card("Google Calendar 04", "The Calendar Panel")
    };
    BoardPanel::new(
        "Files of 29 December".to_owned(),
        column(3, vec![timer, planned]),
        column(0, vec![]),
        column(1, vec![calendar]),
        70,
    )
    .expect("within the limits")
}

#[test]
fn the_board_message_has_its_documented_line_and_round_trips() {
    let message = ToOrb::ShowBoard(a_board());
    assert_eq!(
        message.encode().expect("encodes"),
        format!("{A_BOARD}\n"),
        "a card without a note or a goal omits the key"
    );
    assert_eq!(ToOrb::decode(A_BOARD).expect("decodes"), message);
}

#[test]
fn a_board_line_that_is_not_exactly_the_message_is_invalid() {
    let cases = [
        (r#","done":70"#, ""),
        (r#""done":70"#, r#""done":-1"#),
        (r#""done":70"#, r#""done":70,"left":1"#),
        (r#""doing":{"total":0,"cards":[]},"#, ""),
        (
            r#"{"total":0,"cards":[]}"#,
            r#"{"total":0,"cards":[],"x":1}"#,
        ),
        (r#""area":"Timers 11","#, ""),
        (r#""area":"Timers 11""#, r#""area":"Timers 11","id":1"#),
        (
            r#""goal":"A running timer can get another name.""#,
            r#""goal":null"#,
        ),
        (r#""note":"Not planned in detail yet""#, r#""note":null"#),
        (r#""met":false}"#, r#""met":false,"x":1}"#),
        // The limits hold on the wire too.
        (r#""total":3,"#, r#""total":1,"#),
    ];
    for (from, to) in cases {
        let line = A_BOARD.replacen(from, to, 1);
        assert_ne!(line, A_BOARD, "{from} is in the line");
        assert!(
            matches!(ToOrb::decode(&line), Err(ProtocolError::Invalid(_))),
            "{line}"
        );
    }
}

#[test]
fn the_board_is_named_on_the_wire_but_never_opened_by_name() {
    assert_eq!(
        serde_json::to_string(&PanelName::Board).expect("encodes"),
        r#""board""#
    );
    assert!(matches!(
        ToOrb::decode(r#"{"type":"show_panel","panel":"board"}"#),
        Err(ProtocolError::Invalid(_))
    ));
}

/// `count` characters of `unit`, as a `String`.
fn chars(unit: char, count: usize) -> String {
    std::iter::repeat_n(unit, count).collect()
}

struct Parts {
    as_of: String,
    todo: BoardColumn,
    doing: BoardColumn,
    waiting: BoardColumn,
}

impl Parts {
    fn built(self) -> Result<BoardPanel, BoardPanelError> {
        BoardPanel::new(self.as_of, self.todo, self.doing, self.waiting, 0)
    }
}

fn parts() -> Parts {
    Parts {
        as_of: "Files of today".to_owned(),
        todo: column(0, vec![]),
        doing: column(0, vec![]),
        waiting: column(0, vec![]),
    }
}

/// Parts whose second card in "In progress" is `change`d.
fn second_card(change: impl FnOnce(&mut BoardCard)) -> Parts {
    let mut cards = vec![card("A", "t"), card("B", "u")];
    change(&mut cards[1]);
    Parts {
        doing: column(2, cards),
        ..parts()
    }
}

/// Limits as literals, not the constants: the table is the ticket's, so a
/// changed constant fails it. 🍎 is 4 bytes, so a limit counted in bytes fails.
#[test]
fn every_limit_accepts_its_last_value_and_rejects_the_first_one_over() {
    use BoardColumnName::{Doing, Todo, Waiting};
    use BoardPanelError as E;

    let as_of = |text: String| Parts {
        as_of: text,
        ..parts()
    };
    let cards = |name: BoardColumnName, count: usize, total: u32| {
        let full = column(total, vec![card("A", "t"); count]);
        match name {
            Todo => Parts {
                todo: full,
                ..parts()
            },
            Doing => Parts {
                doing: full,
                ..parts()
            },
            Waiting => Parts {
                waiting: full,
                ..parts()
            },
        }
    };
    let checks = |count: usize, total: u32| {
        second_card(|card| {
            card.checks = vec![check("c", false); count];
            card.total = total;
        })
    };
    let met = |met: u32, total: u32| {
        second_card(|card| {
            card.met = met;
            card.total = total;
        })
    };
    let second_check = |text: String| {
        second_card(|card| {
            card.checks = vec![check("c", false), check(&text, true)];
            card.met = 1;
            card.total = 2;
        })
    };

    let cases = [
        ("as_of of 40", as_of(chars('🍎', 40)), None),
        (
            "as_of of 41",
            as_of(chars('a', 41)),
            Some(E::AsOfTooLong { chars: 41 }),
        ),
        ("12 cards to do", cards(Todo, 12, 12), None),
        (
            "13 cards to do",
            cards(Todo, 13, 13),
            Some(E::TooManyCards {
                column: Todo,
                cards: 13,
            }),
        ),
        (
            "13 cards in progress",
            cards(Doing, 13, 13),
            Some(E::TooManyCards {
                column: Doing,
                cards: 13,
            }),
        ),
        (
            "13 cards waiting",
            cards(Waiting, 13, 13),
            Some(E::TooManyCards {
                column: Waiting,
                cards: 13,
            }),
        ),
        ("more cards counted than sent", cards(Todo, 2, 90), None),
        ("as many counted as sent", cards(Waiting, 2, 2), None),
        (
            "fewer counted than sent",
            cards(Waiting, 2, 1),
            Some(E::TotalBelowCards {
                column: Waiting,
                total: 1,
                cards: 2,
            }),
        ),
        (
            "area of 40",
            second_card(|card| card.area = chars('🍎', 40)),
            None,
        ),
        (
            "area of 41",
            second_card(|card| card.area = chars('a', 41)),
            Some(E::AreaTooLong {
                column: Doing,
                card: 2,
                chars: 41,
            }),
        ),
        (
            "title of 90",
            second_card(|card| card.title = chars('🍎', 90)),
            None,
        ),
        (
            "title of 91",
            second_card(|card| card.title = chars('a', 91)),
            Some(E::TitleTooLong {
                column: Doing,
                card: 2,
                chars: 91,
            }),
        ),
        (
            "note of 160",
            second_card(|card| card.note = Some(chars('🍎', 160))),
            None,
        ),
        (
            "note of 161",
            second_card(|card| card.note = Some(chars('a', 161))),
            Some(E::NoteTooLong {
                column: Doing,
                card: 2,
                chars: 161,
            }),
        ),
        (
            "goal of 400",
            second_card(|card| card.goal = Some(chars('🍎', 400))),
            None,
        ),
        (
            "goal of 401",
            second_card(|card| card.goal = Some(chars('a', 401))),
            Some(E::GoalTooLong {
                column: Doing,
                card: 2,
                chars: 401,
            }),
        ),
        ("12 checks", checks(12, 12), None),
        (
            "13 checks",
            checks(13, 13),
            Some(E::TooManyChecks {
                column: Doing,
                card: 2,
                checks: 13,
            }),
        ),
        ("more checks counted than sent", checks(2, 30), None),
        (
            "fewer checks counted than sent",
            checks(2, 1),
            Some(E::TotalBelowChecks {
                column: Doing,
                card: 2,
                total: 1,
                checks: 2,
            }),
        ),
        ("all met", met(5, 5), None),
        (
            "more met than there are",
            met(6, 5),
            Some(E::MetOverTotal {
                column: Doing,
                card: 2,
                met: 6,
                total: 5,
            }),
        ),
        ("check of 160", second_check(chars('🍎', 160)), None),
        (
            "check of 161",
            second_check(chars('a', 161)),
            Some(E::CheckTooLong {
                column: Doing,
                card: 2,
                check: 2,
                chars: 161,
            }),
        ),
    ];
    for (name, parts, expected) in cases {
        assert_eq!(parts.built().err(), expected, "{name}");
    }
}

#[test]
fn a_broken_limit_is_said_with_the_column_and_the_card() {
    let error = second_card(|card| card.title = chars('a', 91))
        .built()
        .expect_err("over the limit");
    assert_eq!(
        error.to_string(),
        "doing, card 2: a title has at most 90 characters, not 91"
    );
}

#[test]
fn the_line_limit_to_the_orb_is_the_size_of_the_widest_board() {
    // JSON writes U+0001 widest: six bytes.
    let widest = |count: usize| chars('\u{1}', count);
    let widest_card = BoardCard {
        area: widest(MAX_BOARD_AREA_CHARS),
        title: widest(MAX_BOARD_TITLE_CHARS),
        note: Some(widest(MAX_BOARD_NOTE_CHARS)),
        goal: Some(widest(MAX_BOARD_GOAL_CHARS)),
        // `false` is one byte longer than `true`.
        checks: vec![check(&widest(MAX_BOARD_CHECK_CHARS), false); MAX_BOARD_CHECKS],
        met: u32::MAX,
        total: u32::MAX,
    };
    let full = column(u32::MAX, vec![widest_card; MAX_BOARD_CARDS]);
    let message = ToOrb::ShowBoard(
        BoardPanel::new(
            widest(MAX_BOARD_AS_OF_CHARS),
            full.clone(),
            full.clone(),
            full,
            u32::MAX,
        )
        .expect("within the limits"),
    );
    let line = message.encode().expect("the widest board encodes");
    let widest_line = line.trim_end_matches('\n');
    assert_eq!(widest_line.len(), MAX_TO_ORB_LINE_BYTES);
    assert_eq!(ToOrb::decode(&line).expect("decodes"), message);
    // One byte more (a space is valid JSON) is rejected before parsing.
    assert!(matches!(
        ToOrb::decode(&format!("{widest_line} ")),
        Err(ProtocolError::LineTooLong { len, limit })
            if len == MAX_TO_ORB_LINE_BYTES + 1 && limit == MAX_TO_ORB_LINE_BYTES
    ));
}
