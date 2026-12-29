//! The calendar Panel (calendar 04): its message and its limits.

use orb_protocol::{
    CalendarDay, CalendarEvent, CalendarPanel, CalendarPanelError, CalendarView, MAX_CALENDAR_DAYS,
    MAX_CALENDAR_LABEL_CHARS, MAX_CALENDAR_TEXT_CHARS, MAX_CALENDAR_TITLE_CHARS, MAX_RING_EVENTS,
    MAX_TO_ORB_LINE_BYTES, PanelName, ProtocolError, ToOrb,
};

/// `ui/tests/link/protocol.test.ts` reads this same line.
const A_WEEK: &str = r#"{"type":"show_calendar","view":"list","title":"This week","days":[{"label":"Today","events":[{"time":"All day","title":"Mum's birthday","next":false},{"time":"2:00 PM to 3:00 PM","title":"Dentist","place":"Gurney Plaza","next":true}]},{"label":"Friday 1 January","events":[{"time":"All day","title":"Busy","next":false}]}],"has_more":true}"#;

/// `ui/tests/link/protocol.test.ts` reads this same line too.
const A_RING: &str = r#"{"type":"show_calendar","view":"ring","title":"This week","days":[{"label":"Today","events":[{"time":"2:00 PM to 3:00 PM","title":"Dentist","next":true}]},{"label":"Tomorrow","events":[]},{"label":"Thursday 31 December","events":[{"time":"Until 2 January","title":"Camp","next":false}]}],"has_more":false}"#;

fn event(time: &str, title: &str) -> CalendarEvent {
    CalendarEvent {
        time: time.to_owned(),
        title: title.to_owned(),
        place: None,
        next: false,
    }
}

fn day(label: &str, events: Vec<CalendarEvent>) -> CalendarDay {
    CalendarDay {
        label: label.to_owned(),
        events,
    }
}

fn a_week() -> CalendarPanel {
    CalendarPanel::new(
        CalendarView::List,
        "This week".to_owned(),
        vec![
            day(
                "Today",
                vec![
                    event("All day", "Mum's birthday"),
                    CalendarEvent {
                        place: Some("Gurney Plaza".to_owned()),
                        next: true,
                        ..event("2:00 PM to 3:00 PM", "Dentist")
                    },
                ],
            ),
            day("Friday 1 January", vec![event("All day", "Busy")]),
        ],
        true,
    )
    .expect("within the limits")
}

#[test]
fn the_calendar_message_has_its_documented_line_and_round_trips() {
    let message = ToOrb::ShowCalendar(a_week());
    assert_eq!(
        message.encode().expect("encodes"),
        format!("{A_WEEK}\n"),
        "an event without a place omits the key"
    );
    assert_eq!(ToOrb::decode(A_WEEK).expect("decodes"), message);
}

#[test]
fn a_ring_with_an_empty_day_has_its_documented_line_and_round_trips() {
    let dentist = CalendarEvent {
        next: true,
        ..event("2:00 PM to 3:00 PM", "Dentist")
    };
    let ring = CalendarPanel::new(
        CalendarView::Ring,
        "This week".to_owned(),
        vec![
            day("Today", vec![dentist]),
            day("Tomorrow", vec![]),
            day(
                "Thursday 31 December",
                vec![event("Until 2 January", "Camp")],
            ),
        ],
        false,
    )
    .expect("within the limits");
    assert_eq!(ring.view(), CalendarView::Ring);
    let message = ToOrb::ShowCalendar(ring);
    assert_eq!(message.encode().expect("encodes"), format!("{A_RING}\n"));
    assert_eq!(ToOrb::decode(A_RING).expect("decodes"), message);
}

#[test]
fn a_strangers_title_with_quotes_newlines_and_markup_survives_the_wire_on_one_line() {
    let message = ToOrb::ShowCalendar(
        CalendarPanel::new(
            CalendarView::List,
            "Today".to_owned(),
            vec![day(
                "Today",
                vec![event("All day", "<b>\"Party\"</b>\nline two\u{1}")],
            )],
            false,
        )
        .expect("within the limits"),
    );
    let line = message.encode().expect("encodes");
    assert_eq!(line.matches('\n').count(), 1, "only the terminator: {line}");
    assert_eq!(ToOrb::decode(&line).expect("decodes"), message);
}

#[test]
fn a_malformed_calendar_line_is_rejected() {
    // Each replaces the first match in the valid line.
    let cases = [
        (r#""view":"list","#, ""),
        (r#""view":"list""#, r#""view":null"#),
        (r#""view":"list""#, r#""view":"grid""#),
        (r#""view":"list""#, r#""view":"Ring""#),
        (r#""title":"This week","#, ""),
        (r#","has_more":true"#, ""),
        (r#""has_more":true"#, r#""has_more":1"#),
        (r#""has_more":true"#, r#""has_more":null"#),
        (r#""has_more":true"#, r#""has_more":true,"extra":1"#),
        (r#""label":"Today","#, ""),
        (r#""label":"Today","#, r#""label":"Today","date":"x","#),
        (r#""time":"All day","#, ""),
        (r#""title":"Mum's birthday","#, ""),
        (r#""title":"Mum's birthday","#, r#""title":null,"#),
        (r#","next":false"#, ""),
        (r#""next":false"#, r#""next":"no""#),
        (r#""place":"Gurney Plaza""#, r#""place":null"#),
        (r#""next":true"#, r#""next":true,"guests":[]"#),
        // The limits hold on the wire too.
        (r#""next":false"#, r#""next":true"#),
    ];
    for (from, to) in cases {
        let line = A_WEEK.replacen(from, to, 1);
        assert_ne!(line, A_WEEK, "{from} is in the line");
        assert!(
            matches!(ToOrb::decode(&line), Err(ProtocolError::Invalid(_))),
            "{line}"
        );
    }
}

#[test]
fn the_calendar_is_named_on_the_wire_but_never_opened_by_name() {
    assert_eq!(
        serde_json::to_string(&PanelName::Calendar).expect("encodes"),
        r#""calendar""#
    );
    assert!(matches!(
        ToOrb::decode(r#"{"type":"show_panel","panel":"calendar"}"#),
        Err(ProtocolError::Invalid(_))
    ));
}

/// `count` characters of `unit`, as a `String`.
fn chars(unit: char, count: usize) -> String {
    std::iter::repeat_n(unit, count).collect()
}

/// Days with these numbers of events, all within the text limits.
fn days_of(counts: &[usize]) -> Vec<CalendarDay> {
    counts
        .iter()
        .map(|&count| day("Today", vec![event("All day", "Busy"); count]))
        .collect()
}

/// Two days with one event each; `change` edits the second day.
fn second_day(change: impl FnOnce(&mut CalendarDay)) -> Vec<CalendarDay> {
    let mut days = days_of(&[1, 1]);
    change(&mut days[1]);
    days
}

/// Limits as literals, not the constants: the table is the ticket's, so a
/// changed constant fails it. 🍎 is 4 bytes, so a limit counted in bytes fails.
#[test]
fn every_limit_accepts_its_last_value_and_rejects_the_first_one_over() {
    use CalendarPanelError as E;
    use CalendarView::{List, Ring};

    let title = |count: usize| (List, chars('a', count), days_of(&[1]));
    let counts = |view, counts: &[usize]| (view, "T".to_owned(), days_of(counts));
    let second = |days| (List, "T".to_owned(), days);
    let label = |text: String| second(second_day(|day| day.label = text));
    let time = |text: String| second(second_day(|day| day.events[0].time = text));
    let event_title = |text: String| second(second_day(|day| day.events[0].title = text));
    let place = |text: String| second(second_day(|day| day.events[0].place = Some(text)));
    let next = |flags: [bool; 2]| {
        let mut days = days_of(&[1, 1]);
        for (day, flag) in days.iter_mut().zip(flags) {
            day.events[0].next = flag;
        }
        second(days)
    };
    let too_many = |events, limit| Some(E::TooManyEvents { events, limit });

    let cases = [
        ("title of 40", title(40), None),
        (
            "title of 41",
            title(41),
            Some(E::TitleTooLong { chars: 41 }),
        ),
        ("0 days", counts(List, &[]), Some(E::NoDays)),
        ("1 day", counts(List, &[1]), None),
        ("8 days", counts(List, &[1; 8]), None),
        (
            "9 days",
            counts(List, &[1; 9]),
            Some(E::TooManyDays { days: 9 }),
        ),
        ("a day with no event", counts(List, &[1, 0]), None),
        ("a list with no event", counts(List, &[0]), None),
        ("a ring with no event", counts(Ring, &[0, 0]), None),
        ("a list of 8 on one day", counts(List, &[8]), None),
        ("a list of 9 on one day", counts(List, &[9]), too_many(9, 8)),
        (
            "a list of 8 over three days",
            counts(List, &[3, 3, 2]),
            None,
        ),
        (
            "a list of 9 over three days",
            counts(List, &[3, 3, 3]),
            too_many(9, 8),
        ),
        ("a ring of 9", counts(Ring, &[9]), None),
        ("a ring of 16 on one day", counts(Ring, &[16]), None),
        (
            "a ring of 17 on one day",
            counts(Ring, &[17]),
            too_many(17, 16),
        ),
        (
            "a ring of 16 over three days",
            counts(Ring, &[6, 6, 4]),
            None,
        ),
        (
            "a ring of 17 over three days",
            counts(Ring, &[6, 6, 5]),
            too_many(17, 16),
        ),
        ("no next event", next([false, false]), None),
        ("1 next event", next([false, true]), None),
        (
            "2 next events",
            next([true, true]),
            Some(E::SeveralNext { events: 2 }),
        ),
        ("label of 40", label(chars('🍎', 40)), None),
        (
            "label of 41",
            label(chars('a', 41)),
            Some(E::DayLabelTooLong { day: 2, chars: 41 }),
        ),
        ("time of 40", time(chars('🍎', 40)), None),
        (
            "time of 41",
            time(chars('a', 41)),
            Some(E::TimeTooLong {
                day: 2,
                event: 1,
                chars: 41,
            }),
        ),
        ("event title of 120", event_title(chars('🍎', 120)), None),
        (
            "event title of 121",
            event_title(chars('a', 121)),
            Some(E::EventTitleTooLong {
                day: 2,
                event: 1,
                chars: 121,
            }),
        ),
        ("place of 120", place(chars('🍎', 120)), None),
        (
            "place of 121",
            place(chars('a', 121)),
            Some(E::PlaceTooLong {
                day: 2,
                event: 1,
                chars: 121,
            }),
        ),
    ];
    for (name, (view, title, days), expected) in cases {
        let built = CalendarPanel::new(view, title, days, false);
        assert_eq!(built.err(), expected, "{name}");
    }
}

#[test]
fn a_broken_event_limit_is_said_with_the_limit_of_the_view() {
    for (view, events, said) in [
        (
            CalendarView::List,
            9,
            "a calendar has at most 8 events, not 9",
        ),
        (
            CalendarView::Ring,
            17,
            "a calendar has at most 16 events, not 17",
        ),
    ] {
        let error = CalendarPanel::new(view, "T".to_owned(), days_of(&[events]), false)
            .expect_err("over the limit");
        assert_eq!(error.to_string(), said);
    }
}

/// All the events on one day and none on the others is the widest shape: it has
/// the most commas between events.
#[test]
fn the_widest_ring_fits_in_a_line_to_the_orb() {
    // JSON writes U+0001 widest: six bytes.
    let widest = |count: usize| chars('\u{1}', count);
    let event = CalendarEvent {
        time: widest(MAX_CALENDAR_LABEL_CHARS),
        title: widest(MAX_CALENDAR_TEXT_CHARS),
        place: Some(widest(MAX_CALENDAR_TEXT_CHARS)),
        next: false,
    };
    let empty = CalendarDay {
        label: widest(MAX_CALENDAR_LABEL_CHARS),
        events: vec![],
    };
    let mut days = vec![empty; MAX_CALENDAR_DAYS];
    days[0].events = vec![event; MAX_RING_EVENTS];
    let message = ToOrb::ShowCalendar(
        CalendarPanel::new(
            CalendarView::Ring,
            widest(MAX_CALENDAR_TITLE_CHARS),
            days,
            false,
        )
        .expect("within the limits"),
    );
    let line = message.encode().expect("the widest calendar encodes");
    let widest_line = line.trim_end_matches('\n');
    // The board is wider, and sets the limit.
    assert!(widest_line.len() < MAX_TO_ORB_LINE_BYTES);
    assert_eq!(ToOrb::decode(&line).expect("decodes"), message);
}
