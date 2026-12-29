//! The board Panel (work-board 01, 03): its messages and their limits.

use std::num::NonZeroU32;

use orb_protocol::{
    BoardCard, BoardCardId, BoardCheck, BoardColumn, BoardColumnName, BoardPanel, BoardPanelError,
    FromOrb, MAX_BOARD_AREA_CHARS, MAX_BOARD_AS_OF_CHARS, MAX_BOARD_CARD_ID_CHARS, MAX_BOARD_CARDS,
    MAX_BOARD_CHECK_CHARS, MAX_BOARD_CHECKS, MAX_BOARD_DONE_CARDS, MAX_BOARD_GOAL_CHARS,
    MAX_BOARD_NOTE_CHARS, MAX_BOARD_REASON_CHARS, MAX_BOARD_TITLE_CHARS, MAX_LINE_BYTES,
    MAX_TO_ORB_LINE_BYTES, PanelName, ProtocolError, ToOrb,
};

/// Every part of a card and every column.
const A_BOARD: &str = r#"{"type":"show_board","as_of":"Files of 29 December","todo":{"total":3,"cards":[{"id":"timers/11-rename-a-running-timer","area":"Timers 11","title":"Rename a running timer","goal":"A running timer can get another name.","checks":[{"number":1,"text":"The new name shows at once","met":false}],"met":0,"total":1},{"id":"panel-touch","area":"Planned","title":"Touching the Panels","note":"Not planned in detail yet","checks":[],"met":0,"total":0}]},"doing":{"total":0,"cards":[]},"waiting":{"total":1,"cards":[{"id":"calendar/04-calendar-panel","area":"Google Calendar 04","title":"The Calendar Panel","note":"Darren sees it on the real screen","goal":"a Panel made for events.","checks":[{"number":2,"text":"Darren has seen it","met":false},{"number":1,"text":"It opens over the camera","met":true}],"met":1,"total":2}]},"done":{"total":70,"cards":[]},"bin":{"total":0,"cards":[]}}"#;

/// The four examples of ticket 03, word for word. The UI tests the same ones.
const TICKET_SHOW_BOARD: &str = r#"{"type":"show_board","as_of":"Files of 29 December","todo":{"total":1,"cards":[{"id":"panel-touch","area":"Planned","title":"Touching the Panels","note":"Not planned in detail yet","checks":[],"met":0,"total":0}]},"doing":{"total":0,"cards":[]},"waiting":{"total":0,"cards":[]},"done":{"total":1,"cards":[{"id":"work-board/01-read-and-send-the-board","area":"The work board 01","title":"Read the ticket files and send the board","goal":"a board.","checks":[{"number":2,"text":"It opens","met":true}],"met":1,"total":1}]},"bin":{"total":0,"cards":[]}}"#;
const TICKET_REFUSED: &str = r#"{"type":"board_refused","card":"work-board/02-the-board-on-the-screen","reason":"Not done yet. 2 checks are still open."}"#;
const TICKET_MOVE: &str =
    r#"{"type":"move_card","card":"work-board/02-the-board-on-the-screen","to":"doing"}"#;
const TICKET_TICK: &str =
    r#"{"type":"tick_check","card":"work-board/02-the-board-on-the-screen","number":3,"met":true}"#;

fn id(text: &str) -> BoardCardId {
    BoardCardId::try_from(text.to_owned()).expect("a card's id")
}

fn number(number: u32) -> NonZeroU32 {
    NonZeroU32::new(number).expect("counted from 1")
}

fn check(place: u32, text: &str, met: bool) -> BoardCheck {
    BoardCheck {
        number: number(place),
        text: text.to_owned(),
        met,
    }
}

fn card(area: &str, title: &str) -> BoardCard {
    BoardCard {
        id: id("e/01-a"),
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
        id: id("timers/11-rename-a-running-timer"),
        goal: Some("A running timer can get another name.".to_owned()),
        checks: vec![check(1, "The new name shows at once", false)],
        total: 1,
        ..card("Timers 11", "Rename a running timer")
    };
    let planned = BoardCard {
        id: id("panel-touch"),
        note: Some("Not planned in detail yet".to_owned()),
        ..card("Planned", "Touching the Panels")
    };
    let calendar = BoardCard {
        id: id("calendar/04-calendar-panel"),
        note: Some("Darren sees it on the real screen".to_owned()),
        goal: Some("a Panel made for events.".to_owned()),
        checks: vec![
            check(2, "Darren has seen it", false),
            check(1, "It opens over the camera", true),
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
        column(70, vec![]),
        column(0, vec![]),
    )
    .expect("within the limits")
}

#[test]
fn the_tickets_examples_decode_and_encode_word_for_word() {
    for line in [TICKET_SHOW_BOARD, TICKET_REFUSED] {
        let message = ToOrb::decode(line).expect("decodes");
        assert_eq!(message.encode().expect("encodes"), format!("{line}\n"));
    }
    let cases = [
        (
            TICKET_MOVE,
            FromOrb::MoveCard {
                card: id("work-board/02-the-board-on-the-screen"),
                to: BoardColumnName::Doing,
            },
        ),
        (
            TICKET_TICK,
            FromOrb::TickCheck {
                card: id("work-board/02-the-board-on-the-screen"),
                number: number(3),
                met: true,
            },
        ),
    ];
    for (line, message) in cases {
        assert_eq!(FromOrb::decode(line).expect("decodes"), message);
        assert_eq!(message.encode().expect("encodes"), format!("{line}\n"));
    }
}

#[test]
fn a_card_is_moved_to_one_of_five_places() {
    use BoardColumnName::{Bin, Doing, Done, Todo, Waiting};
    for (word, to) in [
        ("todo", Todo),
        ("doing", Doing),
        ("waiting", Waiting),
        ("done", Done),
        ("bin", Bin),
    ] {
        let line = format!(r#"{{"type":"move_card","card":"e","to":"{word}"}}"#);
        assert_eq!(
            FromOrb::decode(&line).expect("decodes"),
            FromOrb::MoveCard { card: id("e"), to }
        );
    }
}

#[test]
fn a_change_from_the_screen_that_is_not_exactly_the_message_is_invalid() {
    let cases = [
        TICKET_MOVE.replace("doing", "wontfix"),
        TICKET_MOVE.replace(r#","to":"doing""#, ""),
        TICKET_MOVE.replace(r#""to":"doing""#, r#""to":"doing","x":1"#),
        TICKET_MOVE.replace("work-board/02-the-board-on-the-screen", "../../etc/passwd"),
        TICKET_TICK.replace(r#""number":3"#, r#""number":0"#),
        TICKET_TICK.replace(r#""number":3"#, r#""number":-1"#),
        TICKET_TICK.replace(r#""number":3"#, r#""number":4294967296"#),
        TICKET_TICK.replace(r#","met":true"#, ""),
    ];
    for line in cases {
        assert!(
            matches!(FromOrb::decode(&line), Err(ProtocolError::Invalid(_))),
            "{line}"
        );
    }
}

/// Limits as literals, as the ticket writes them.
#[test]
fn a_cards_id_is_1_to_120_safe_characters_with_at_most_one_slash() {
    let cases = [
        (String::new(), false),
        ("a".to_owned(), true),
        ("a".repeat(120), true),
        ("a".repeat(121), false),
        ("Epic_1/04-a.b".to_owned(), true),
        ("a/b/c".to_owned(), false),
        ("a//b".to_owned(), false),
        ("a b".to_owned(), false),
        ("a\\b".to_owned(), false),
        ("a\u{0}".to_owned(), false),
        ("café".to_owned(), false),
    ];
    for (text, is_valid) in cases {
        assert_eq!(
            BoardCardId::try_from(text.clone()).is_ok(),
            is_valid,
            "{text:?}"
        );
    }
}

#[test]
fn the_widest_change_from_the_screen_is_under_its_line_limit() {
    let card = id(&"a".repeat(MAX_BOARD_CARD_ID_CHARS));
    for message in [
        FromOrb::MoveCard {
            card: card.clone(),
            to: BoardColumnName::Waiting,
        },
        FromOrb::TickCheck {
            card,
            number: NonZeroU32::MAX,
            met: false,
        },
    ] {
        let line = message.encode().expect("within the limit");
        assert!(line.len() <= MAX_LINE_BYTES + 1, "{line}");
        assert_eq!(FromOrb::decode(&line).expect("decodes"), message);
    }
}

#[test]
fn a_refusals_reason_is_at_most_120_characters() {
    for (chars_long, is_valid) in [(120, true), (121, false)] {
        let line = TICKET_REFUSED.replace(
            "Not done yet. 2 checks are still open.",
            &chars('🍎', chars_long),
        );
        assert_eq!(ToOrb::decode(&line).is_ok(), is_valid, "{chars_long}");
    }
    assert_eq!(MAX_BOARD_REASON_CHARS, 120);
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
        (r#","done":{"total":70,"cards":[]}"#, ""),
        (r#","bin":{"total":0,"cards":[]}"#, ""),
        (r#""done":{"total":70,"cards":[]}"#, r#""done":70"#),
        (r#""total":70"#, r#""total":-1"#),
        (r#""bin":{"total":0"#, r#""left":1,"bin":{"total":0"#),
        (r#""doing":{"total":0,"cards":[]},"#, ""),
        (
            r#"{"total":0,"cards":[]}"#,
            r#"{"total":0,"cards":[],"x":1}"#,
        ),
        (r#""area":"Timers 11","#, ""),
        (r#""area":"Timers 11""#, r#""area":"Timers 11","x":1"#),
        (r#""id":"panel-touch","#, ""),
        (r#""id":"panel-touch""#, r#""id":"panel touch""#),
        (r#""number":1,"text":"The new"#, r#""text":"The new"#),
        (
            r#""number":1,"text":"The new"#,
            r#""number":0,"text":"The new"#,
        ),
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
    done: BoardColumn,
    bin: BoardColumn,
}

impl Parts {
    fn built(self) -> Result<BoardPanel, BoardPanelError> {
        BoardPanel::new(
            self.as_of,
            self.todo,
            self.doing,
            self.waiting,
            self.done,
            self.bin,
        )
    }
}

fn parts() -> Parts {
    Parts {
        as_of: "Files of today".to_owned(),
        todo: column(0, vec![]),
        doing: column(0, vec![]),
        waiting: column(0, vec![]),
        done: column(0, vec![]),
        bin: column(0, vec![]),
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
    use BoardColumnName::{Bin, Doing, Done, Todo, Waiting};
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
            Done => Parts {
                done: full,
                ..parts()
            },
            Bin => Parts {
                bin: full,
                ..parts()
            },
        }
    };
    let checks = |count: usize, total: u32| {
        second_card(|card| {
            card.checks = vec![check(1, "c", false); count];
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
            card.checks = vec![check(1, "c", false), check(2, &text, true)];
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
        ("12 binned cards", cards(Bin, 12, 12), None),
        (
            "13 binned cards",
            cards(Bin, 13, 13),
            Some(E::TooManyCards {
                column: Bin,
                cards: 13,
            }),
        ),
        ("100 cards done", cards(Done, 100, 100), None),
        (
            "101 cards done",
            cards(Done, 101, 101),
            Some(E::TooManyCards {
                column: Done,
                cards: 101,
            }),
        ),
        (
            "fewer done counted than sent",
            cards(Done, 2, 1),
            Some(E::TotalBelowCards {
                column: Done,
                total: 1,
                cards: 2,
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
        id: id(&"a".repeat(MAX_BOARD_CARD_ID_CHARS)),
        area: widest(MAX_BOARD_AREA_CHARS),
        title: widest(MAX_BOARD_TITLE_CHARS),
        note: Some(widest(MAX_BOARD_NOTE_CHARS)),
        goal: Some(widest(MAX_BOARD_GOAL_CHARS)),
        // `false` is one byte longer than `true`.
        checks: vec![check(u32::MAX, &widest(MAX_BOARD_CHECK_CHARS), false); MAX_BOARD_CHECKS],
        met: u32::MAX,
        total: u32::MAX,
    };
    let full = column(u32::MAX, vec![widest_card.clone(); MAX_BOARD_CARDS]);
    let full_done = column(u32::MAX, vec![widest_card; MAX_BOARD_DONE_CARDS]);
    let message = ToOrb::ShowBoard(
        BoardPanel::new(
            widest(MAX_BOARD_AS_OF_CHARS),
            full.clone(),
            full.clone(),
            full.clone(),
            full_done,
            full,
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
