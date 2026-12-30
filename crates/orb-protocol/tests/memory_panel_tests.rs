//! The Memory page (memory-quality 11): its messages and their limits.

use orb_protocol::{
    FromOrb, MAX_MEMORY_DAY_CHARS, MAX_MEMORY_FACT_CHARS, MAX_MEMORY_FACTS,
    MAX_MEMORY_REASON_CHARS, MAX_TO_ORB_LINE_BYTES, MemoryFact, MemoryOrigin, MemoryPanel,
    MemoryPanelError, MenuPanel, PanelName, RemovedFact, ToOrb,
};

/// The example of ticket 11. The UI is built from the same one.
const TICKET_SHOW_MEMORY: &str = concat!(
    r#"{"type":"show_memory","#,
    r#""facts":[{"id":13,"text":"The user has a job.","origin":"noted","day":"29 December"}],"#,
    r#""removed":{"id":16,"text":"The user is weak."}}"#,
);

fn fact(text: String, day: String) -> MemoryFact {
    MemoryFact {
        id: 13,
        text,
        origin: MemoryOrigin::Noted,
        day,
    }
}

fn plain() -> MemoryFact {
    fact("The user has a job.".to_owned(), "29 December".to_owned())
}

fn removed(text: String) -> RemovedFact {
    RemovedFact { id: 16, text }
}

#[test]
fn the_tickets_messages_are_read_and_written_as_they_stand() {
    let message = ToOrb::decode(TICKET_SHOW_MEMORY).expect("decodes");
    let ToOrb::ShowMemory(panel) = &message else {
        panic!("it is the memory page");
    };
    assert_eq!(panel.facts(), [plain()]);
    assert_eq!(
        panel.removed(),
        Some(&removed("The user is weak.".to_owned()))
    );
    assert_eq!(
        message.encode().expect("encodes"),
        format!("{TICKET_SHOW_MEMORY}\n")
    );

    for (line, expected) in [
        (
            r#"{"type":"forget_fact","id":16}"#,
            FromOrb::ForgetFact { id: 16 },
        ),
        (
            r#"{"type":"restore_fact","id":16}"#,
            FromOrb::RestoreFact { id: 16 },
        ),
        (
            r#"{"type":"open_panel","panel":"memory"}"#,
            FromOrb::OpenPanel {
                panel: MenuPanel::Memory,
            },
        ),
    ] {
        assert_eq!(FromOrb::decode(line).expect("decodes"), expected);
        assert_eq!(expected.encode().expect("encodes"), format!("{line}\n"));
    }

    let line = r#"{"type":"memory_refused","reason":"..."}"#;
    let refused = ToOrb::MemoryRefused {
        reason: "...".to_owned(),
    };
    assert_eq!(ToOrb::decode(line).expect("decodes"), refused);
    assert_eq!(refused.encode().expect("encodes"), format!("{line}\n"));
}

#[test]
fn a_page_with_nothing_to_undo_leaves_removed_out() {
    let empty = MemoryPanel::new(Vec::new(), None).expect("within limits");
    assert_eq!(
        ToOrb::ShowMemory(empty).encode().expect("encodes"),
        "{\"type\":\"show_memory\",\"facts\":[]}\n"
    );
    let told = MemoryFact {
        origin: MemoryOrigin::Told,
        ..plain()
    };
    let line = ToOrb::ShowMemory(MemoryPanel::new(vec![told], None).expect("within limits"))
        .encode()
        .expect("encodes");
    assert!(line.contains(r#""origin":"told""#), "{line}");
}

#[test]
fn unknown_fields_and_values_are_refused() {
    let to_orb = [
        r#"{"type":"show_memory","facts":[],"more":1}"#,
        r#"{"type":"show_memory","facts":[],"removed":null}"#,
        r#"{"type":"show_memory","facts":[{"id":1,"text":"a","origin":"guessed","day":"d"}]}"#,
        r#"{"type":"show_memory","facts":[{"id":1,"text":"a","origin":"told","day":"d","x":1}]}"#,
        r#"{"type":"show_memory","facts":[{"id":-1,"text":"a","origin":"told","day":"d"}]}"#,
        r#"{"type":"show_memory","facts":[],"removed":{"id":1,"text":"a","x":1}}"#,
        r#"{"type":"memory_refused","reason":"r","x":1}"#,
        r#"{"type":"show_panel","panel":"memory"}"#,
    ];
    for line in to_orb {
        assert!(ToOrb::decode(line).is_err(), "{line}");
    }
    let from_orb = [
        r#"{"type":"forget_fact","id":-1}"#,
        r#"{"type":"forget_fact","id":1,"text":"a"}"#,
        r#"{"type":"restore_fact"}"#,
    ];
    for line in from_orb {
        assert!(FromOrb::decode(line).is_err(), "{line}");
    }
    // It opens with its facts, never by name.
    assert!(serde_json::from_str::<PanelName>(r#""memory""#).is_err());
}

/// The limits are written out, so that a changed one is noticed here.
#[test]
fn every_limit_accepts_its_last_value_and_refuses_the_next() {
    let text = |chars: usize| "é".repeat(chars);
    assert_eq!(
        (
            MAX_MEMORY_FACTS,
            MAX_MEMORY_FACT_CHARS,
            MAX_MEMORY_DAY_CHARS
        ),
        (400, 200, 40)
    );
    let facts = |count: usize| MemoryPanel::new(vec![plain(); count], None);
    assert!(facts(400).is_ok());
    assert_eq!(
        facts(401),
        Err(MemoryPanelError::TooManyFacts { facts: 401 })
    );

    let with_text = |chars| MemoryPanel::new(vec![fact(text(chars), "d".to_owned())], None);
    assert!(with_text(200).is_ok());
    assert_eq!(
        with_text(201),
        Err(MemoryPanelError::TextTooLong {
            fact: 1,
            chars: 201
        })
    );

    let with_day = |chars| MemoryPanel::new(vec![fact("a".to_owned(), text(chars))], None);
    assert!(with_day(40).is_ok());
    assert_eq!(
        with_day(41),
        Err(MemoryPanelError::DayTooLong { fact: 1, chars: 41 })
    );

    let with_removed = |chars| MemoryPanel::new(Vec::new(), Some(removed(text(chars))));
    assert!(with_removed(200).is_ok());
    assert_eq!(
        with_removed(201),
        Err(MemoryPanelError::RemovedTooLong { chars: 201 })
    );
}

/// Parsing checks the limits too.
#[test]
fn a_line_over_a_limit_is_not_decoded() {
    let fact_line = |chars: usize| {
        format!(
            r#"{{"type":"show_memory","facts":[{{"id":1,"text":"{}","origin":"told","day":"d"}}]}}"#,
            "a".repeat(chars)
        )
    };
    assert!(ToOrb::decode(&fact_line(200)).is_ok());
    assert!(ToOrb::decode(&fact_line(201)).is_err());

    let refused = |chars: usize| {
        format!(
            r#"{{"type":"memory_refused","reason":"{}"}}"#,
            "a".repeat(chars)
        )
    };
    assert_eq!(MAX_MEMORY_REASON_CHARS, 120);
    assert!(ToOrb::decode(&refused(120)).is_ok());
    assert!(ToOrb::decode(&refused(121)).is_err());
}

#[test]
fn the_widest_page_fits_in_one_line() {
    // A control character is six bytes on the wire.
    let text = "\u{1}".repeat(MAX_MEMORY_FACT_CHARS);
    let widest = MemoryFact {
        id: u64::MAX,
        ..fact(text.clone(), "\u{1}".repeat(MAX_MEMORY_DAY_CHARS))
    };
    let panel = MemoryPanel::new(
        vec![widest; MAX_MEMORY_FACTS],
        Some(RemovedFact { id: u64::MAX, text }),
    )
    .expect("within limits");

    let message = ToOrb::ShowMemory(panel);
    let line = message.encode().expect("encodes");

    assert!(line.len() - 1 <= MAX_TO_ORB_LINE_BYTES);
    assert_eq!(ToOrb::decode(&line).expect("decodes"), message);
}
