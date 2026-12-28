//! The calendar Panel (calendar 04): its message and its limits.

use orb_protocol::{
    CalendarDay, CalendarEvent, CalendarPanel, CalendarPanelError, MAX_CALENDAR_DAYS,
    MAX_CALENDAR_LABEL_CHARS, MAX_CALENDAR_TEXT_CHARS, MAX_CALENDAR_TITLE_CHARS,
    MAX_TO_ORB_LINE_BYTES, PanelName, ProtocolError, ToOrb,
};

/// `ui/tests/link/protocol.test.ts` reads this same line.
const A_WEEK: &str = r#"{"type":"show_calendar","title":"This week","days":[{"label":"Today","events":[{"time":"All day","title":"Mum's birthday","next":false},{"time":"2:00 PM to 3:00 PM","title":"Dentist","place":"Gurney Plaza","next":true}]},{"label":"Friday 1 January","events":[{"time":"All day","title":"Busy","next":false}]}],"has_more":true}"#;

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
fn a_strangers_title_with_quotes_newlines_and_markup_survives_the_wire_on_one_line() {
    let message = ToOrb::ShowCalendar(
        CalendarPanel::new(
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
        (
            r#"[{"time":"All day","title":"Busy","next":false}]"#,
            r#"[]"#,
        ),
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

    let title = |count: usize| (chars('a', count), days_of(&[1]));
    let counts = |counts: &[usize]| ("T".to_owned(), days_of(counts));
    let label = |text: String| ("T".to_owned(), second_day(|day| day.label = text));
    let time = |text: String| ("T".to_owned(), second_day(|day| day.events[0].time = text));
    let event_title = |text: String| ("T".to_owned(), second_day(|day| day.events[0].title = text));
    let place = |text: String| {
        let days = second_day(|day| day.events[0].place = Some(text));
        ("T".to_owned(), days)
    };
    let next = |flags: [bool; 2]| {
        let mut days = days_of(&[1, 1]);
        for (day, flag) in days.iter_mut().zip(flags) {
            day.events[0].next = flag;
        }
        ("T".to_owned(), days)
    };

    let cases = [
        ("title of 40", title(40), None),
        (
            "title of 41",
            title(41),
            Some(E::TitleTooLong { chars: 41 }),
        ),
        ("0 days", counts(&[]), Some(E::NoDays)),
        ("1 day", counts(&[1]), None),
        ("8 days", counts(&[1; 8]), None),
        ("9 days", counts(&[1; 9]), Some(E::TooManyDays { days: 9 })),
        ("0 events", counts(&[1, 0]), Some(E::EmptyDay { day: 2 })),
        ("8 events on one day", counts(&[8]), None),
        (
            "9 events on one day",
            counts(&[9]),
            Some(E::TooManyEvents { events: 9 }),
        ),
        ("8 events over three days", counts(&[3, 3, 2]), None),
        (
            "9 events over three days",
            counts(&[3, 3, 3]),
            Some(E::TooManyEvents { events: 9 }),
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
    for (name, (title, days), expected) in cases {
        let built = CalendarPanel::new(title, days, false);
        assert_eq!(built.err(), expected, "{name}");
    }
}

#[test]
fn the_widest_calendar_fits_the_line_limit_to_the_orb() {
    // JSON writes U+0001 widest: six bytes.
    let widest = |count: usize| chars('\u{1}', count);
    let event = CalendarEvent {
        time: widest(MAX_CALENDAR_LABEL_CHARS),
        title: widest(MAX_CALENDAR_TEXT_CHARS),
        place: Some(widest(MAX_CALENDAR_TEXT_CHARS)),
        next: false,
    };
    let day = CalendarDay {
        label: widest(MAX_CALENDAR_LABEL_CHARS),
        events: vec![event],
    };
    let message = ToOrb::ShowCalendar(
        CalendarPanel::new(
            widest(MAX_CALENDAR_TITLE_CHARS),
            vec![day; MAX_CALENDAR_DAYS],
            false,
        )
        .expect("within the limits"),
    );
    let line = message.encode().expect("the widest calendar encodes");
    // The built Panel is still the wider of the two and sets the limit.
    assert!(line.trim_end().len() < MAX_TO_ORB_LINE_BYTES);
    assert_eq!(ToOrb::decode(&line).expect("decodes"), message);
}
