//! A month on the screen (calendar 08): its messages and their limits.

use orb_protocol::{
    CalendarEvent, CalendarMonth, CalendarPanelError, FromOrb, MAX_CALENDAR_LABEL_CHARS,
    MAX_CALENDAR_REASON_CHARS, MAX_CALENDAR_TEXT_CHARS, MAX_CALENDAR_TITLE_CHARS,
    MAX_MONTH_DAY_EVENTS, MAX_TO_ORB_LINE_BYTES, MenuPanel, MonthDay, MonthPanel, MonthPanelError,
    ToOrb,
};

/// The ticket's `show_month` line, with the whole month where it writes "...".
/// `ui/` is to read this same line.
const DECEMBER: &str = r#"{"type":"show_month","month":"2026-12","title":"December 2026","previous":"2026-11","next":"2027-01","blanks":1,"known_days":31,"days":[{"label":"Tuesday 1 December","today":false,"total":0,"events":[]},{"label":"Wednesday 2 December","today":false,"total":1,"events":[{"time":"2:00 PM to 3:00 PM","title":"Dentist","next":false}]},{"label":"Thursday 3 December","today":false,"total":0,"events":[]},{"label":"Friday 4 December","today":false,"total":0,"events":[]},{"label":"Saturday 5 December","today":false,"total":0,"events":[]},{"label":"Sunday 6 December","today":false,"total":0,"events":[]},{"label":"Monday 7 December","today":false,"total":0,"events":[]},{"label":"Tuesday 8 December","today":false,"total":0,"events":[]},{"label":"Wednesday 9 December","today":false,"total":0,"events":[]},{"label":"Thursday 10 December","today":false,"total":0,"events":[]},{"label":"Friday 11 December","today":false,"total":0,"events":[]},{"label":"Saturday 12 December","today":false,"total":0,"events":[]},{"label":"Sunday 13 December","today":false,"total":0,"events":[]},{"label":"Monday 14 December","today":false,"total":0,"events":[]},{"label":"Tuesday 15 December","today":false,"total":0,"events":[]},{"label":"Wednesday 16 December","today":false,"total":0,"events":[]},{"label":"Thursday 17 December","today":false,"total":0,"events":[]},{"label":"Friday 18 December","today":false,"total":0,"events":[]},{"label":"Saturday 19 December","today":false,"total":0,"events":[]},{"label":"Sunday 20 December","today":false,"total":0,"events":[]},{"label":"Monday 21 December","today":false,"total":0,"events":[]},{"label":"Tuesday 22 December","today":false,"total":0,"events":[]},{"label":"Wednesday 23 December","today":false,"total":0,"events":[]},{"label":"Thursday 24 December","today":false,"total":0,"events":[]},{"label":"Friday 25 December","today":false,"total":0,"events":[]},{"label":"Saturday 26 December","today":false,"total":0,"events":[]},{"label":"Sunday 27 December","today":false,"total":0,"events":[]},{"label":"Monday 28 December","today":false,"total":0,"events":[]},{"label":"Tuesday 29 December","today":false,"total":0,"events":[]},{"label":"Wednesday 30 December","today":false,"total":0,"events":[]},{"label":"Thursday 31 December","today":false,"total":0,"events":[]}]}"#;

/// The ticket's `month_refused` line.
const REFUSED: &str =
    r#"{"type":"month_refused","month":"2027-01","reason":"I can't reach your calendar."}"#;

fn month(year: u16, month: u8) -> CalendarMonth {
    CalendarMonth::new(year, month).expect("a month")
}

fn event(time: &str, title: &str) -> CalendarEvent {
    CalendarEvent {
        time: time.to_owned(),
        title: title.to_owned(),
        place: None,
        next: false,
    }
}

fn day(label: &str, events: Vec<CalendarEvent>) -> MonthDay {
    MonthDay {
        label: label.to_owned(),
        today: false,
        total: u32::try_from(events.len()).expect("few events"),
        events,
    }
}

/// The parts of a month, for a test to change one of.
struct Parts {
    title: String,
    blanks: u8,
    known_days: u8,
    days: Vec<MonthDay>,
}

impl Parts {
    /// A month of `days` empty days, all of them read.
    fn of(days: u8) -> Self {
        Self {
            title: "December 2026".to_owned(),
            blanks: 1,
            known_days: days,
            days: (0..days).map(|_| day("A day", Vec::new())).collect(),
        }
    }

    fn built(self) -> Result<MonthPanel, MonthPanelError> {
        MonthPanel::new(
            month(2026, 12),
            self.title,
            Some(month(2026, 11)),
            Some(month(2027, 1)),
            self.blanks,
            self.known_days,
            self.days,
        )
    }
}

/// What a month of 31 days with `change` made to it says.
fn changed(change: impl FnOnce(&mut Parts)) -> Result<MonthPanel, MonthPanelError> {
    let mut parts = Parts::of(31);
    change(&mut parts);
    parts.built()
}

/// The same, for a change to the second day.
fn second_day(change: impl FnOnce(&mut MonthDay)) -> Result<MonthPanel, MonthPanelError> {
    changed(|parts| change(&mut parts.days[1]))
}

fn chars(unit: char, count: usize) -> String {
    std::iter::repeat_n(unit, count).collect()
}

#[test]
fn the_ticket_month_has_its_line_and_round_trips() {
    let decoded = ToOrb::decode(DECEMBER).expect("decodes");
    let ToOrb::ShowMonth(shown) = &decoded else {
        panic!("a month, got {decoded:?}");
    };

    assert_eq!(shown.month(), month(2026, 12));
    assert_eq!(shown.title(), "December 2026");
    assert_eq!(shown.previous(), Some(month(2026, 11)));
    assert_eq!(shown.next(), Some(month(2027, 1)));
    assert_eq!((shown.blanks(), shown.known_days()), (1, 31));
    assert_eq!(shown.days().len(), 31);
    assert_eq!(
        shown.days()[1],
        day(
            "Wednesday 2 December",
            vec![event("2:00 PM to 3:00 PM", "Dentist")]
        )
    );
    assert_eq!(decoded.encode().expect("encodes"), format!("{DECEMBER}\n"));
}

#[test]
fn an_end_of_what_can_be_opened_leaves_its_month_out() {
    let parts = Parts::of(28);
    let shown = MonthPanel::new(month(2027, 2), parts.title, None, None, 0, 28, parts.days)
        .expect("within the limits");

    let line = ToOrb::ShowMonth(shown.clone()).encode().expect("encodes");

    assert!(
        line.starts_with(
            r#"{"type":"show_month","month":"2027-02","title":"December 2026","blanks":0,"#
        ),
        "{line}"
    );
    assert_eq!(
        ToOrb::decode(&line).expect("decodes"),
        ToOrb::ShowMonth(shown)
    );
}

#[test]
fn a_refused_month_has_its_line_and_round_trips() {
    let message = ToOrb::MonthRefused {
        month: month(2027, 1),
        reason: "I can't reach your calendar.".to_owned(),
    };

    assert_eq!(message.encode().expect("encodes"), format!("{REFUSED}\n"));
    assert_eq!(ToOrb::decode(REFUSED).expect("decodes"), message);

    assert_eq!(MAX_CALENDAR_REASON_CHARS, 120);
    let with_reason = |count| {
        ToOrb::decode(&format!(
            r#"{{"type":"month_refused","month":"2027-01","reason":"{}"}}"#,
            chars('é', count)
        ))
    };
    assert!(with_reason(MAX_CALENDAR_REASON_CHARS).is_ok());
    assert!(with_reason(MAX_CALENDAR_REASON_CHARS + 1).is_err());
}

#[test]
fn what_the_orb_asks_for_has_its_line_and_round_trips() {
    for (message, line) in [
        (
            FromOrb::OpenMonth {
                month: month(2027, 1),
            },
            r#"{"type":"open_month","month":"2027-01"}"#,
        ),
        (
            FromOrb::OpenPanel {
                panel: MenuPanel::Calendar,
            },
            r#"{"type":"open_panel","panel":"calendar"}"#,
        ),
        (
            FromOrb::OpenPanel {
                panel: MenuPanel::CalendarWeek,
            },
            r#"{"type":"open_panel","panel":"calendar_week"}"#,
        ),
    ] {
        assert_eq!(message.encode().expect("encodes"), format!("{line}\n"));
        assert_eq!(FromOrb::decode(line).expect("decodes"), message);
    }
}

#[test]
fn a_month_is_four_digits_a_dash_and_two_from_1970_to_9999() {
    let decoded =
        |text: &str| FromOrb::decode(&format!(r#"{{"type":"open_month","month":"{text}"}}"#)).ok();
    for (text, year, number) in [
        ("1970-01", 1970, 1),
        ("2028-02", 2028, 2),
        ("9999-12", 9999, 12),
    ] {
        assert_eq!(
            decoded(text),
            Some(FromOrb::OpenMonth {
                month: month(year, number)
            }),
            "{text}"
        );
        assert_eq!(month(year, number).to_string(), text);
        assert_eq!(
            (month(year, number).year(), month(year, number).month()),
            (year, number)
        );
    }
    for text in [
        "1969-12",
        "10000-01",
        "2026-00",
        "2026-13",
        "2026-1",
        "2026-001",
        "026-01",
        "+026-01",
        "2026-+1",
        "2026/01",
        "202601",
        "2026-01-01",
        " 2026-01",
        "2026-01 ",
        "December",
        "",
    ] {
        assert_eq!(decoded(text), None, "{text:?}");
    }
    assert!(CalendarMonth::new(1969, 12).is_err());
    assert!(CalendarMonth::new(10_000, 1).is_err());
    assert!(CalendarMonth::new(2026, 0).is_err());
    assert!(CalendarMonth::new(2026, 13).is_err());
}

#[test]
fn a_malformed_month_line_is_rejected() {
    for broken in [
        DECEMBER.replace(r#""previous":"2026-11""#, r#""previous":null"#),
        DECEMBER.replace(r#""next":"2027-01""#, r#""next":"2027-13""#),
        DECEMBER.replace(r#""blanks":1"#, r#""blanks":7"#),
        DECEMBER.replace(r#""known_days":31,"#, ""),
        DECEMBER.replace(r#""blanks":1"#, r#""blanks":1,"extra":1"#),
        DECEMBER.replacen(r#""today":false,"#, "", 1),
    ] {
        assert_ne!(broken, DECEMBER);
        assert!(ToOrb::decode(&broken).is_err(), "{broken}");
    }
}

#[test]
fn every_limit_accepts_its_last_value_and_rejects_the_first_one_over() {
    assert_eq!(MAX_MONTH_DAY_EVENTS, 8);
    for days in [28, 31] {
        assert!(Parts::of(days).built().is_ok(), "{days} days");
    }
    for days in [27, 32] {
        assert_eq!(
            Parts::of(days).built(),
            Err(MonthPanelError::DayCount { days: days.into() })
        );
    }

    assert!(changed(|parts| parts.blanks = 0).is_ok());
    assert!(changed(|parts| parts.blanks = 6).is_ok());
    assert_eq!(
        changed(|parts| parts.blanks = 7),
        Err(MonthPanelError::TooManyBlanks { blanks: 7 })
    );

    assert!(changed(|parts| parts.known_days = 0).is_ok());
    assert!(changed(|parts| parts.known_days = 31).is_ok());
    assert_eq!(
        changed(|parts| parts.known_days = 32),
        Err(MonthPanelError::KnownDaysOverDays {
            known_days: 32,
            days: 31
        })
    );

    let title = |count| changed(move |parts| parts.title = chars('é', count));
    assert!(title(MAX_CALENDAR_TITLE_CHARS).is_ok());
    assert_eq!(
        title(MAX_CALENDAR_TITLE_CHARS + 1),
        Err(MonthPanelError::TitleTooLong {
            chars: MAX_CALENDAR_TITLE_CHARS + 1
        })
    );

    let events = |count: usize| {
        second_day(move |day| {
            day.events = vec![event("All day", "Busy"); count];
            day.total = 100;
        })
    };
    assert!(events(MAX_MONTH_DAY_EVENTS).is_ok());
    assert_eq!(
        events(MAX_MONTH_DAY_EVENTS + 1),
        Err(MonthPanelError::TooManyDayEvents {
            day: 2,
            events: MAX_MONTH_DAY_EVENTS + 1
        })
    );

    let total = |total| {
        second_day(move |day| {
            day.events = vec![event("All day", "Busy"); 2];
            day.total = total;
        })
    };
    assert!(total(2).is_ok());
    assert!(total(3).is_ok());
    assert_eq!(
        total(1),
        Err(MonthPanelError::TotalBelowEvents {
            day: 2,
            total: 1,
            events: 2
        })
    );

    let label = |count| second_day(move |day| day.label = chars('é', count));
    assert!(label(MAX_CALENDAR_LABEL_CHARS).is_ok());
    assert_eq!(
        label(MAX_CALENDAR_LABEL_CHARS + 1),
        Err(MonthPanelError::Text(CalendarPanelError::DayLabelTooLong {
            day: 2,
            chars: MAX_CALENDAR_LABEL_CHARS + 1
        }))
    );

    let texts = |time: usize, title: usize| {
        second_day(move |day| {
            day.events = vec![event(&chars('é', time), &chars('é', title))];
            day.total = 1;
        })
    };
    assert!(texts(MAX_CALENDAR_LABEL_CHARS, MAX_CALENDAR_TEXT_CHARS).is_ok());
    assert_eq!(
        texts(MAX_CALENDAR_LABEL_CHARS + 1, 1),
        Err(MonthPanelError::Text(CalendarPanelError::TimeTooLong {
            day: 2,
            event: 1,
            chars: MAX_CALENDAR_LABEL_CHARS + 1
        }))
    );
    assert_eq!(
        texts(1, MAX_CALENDAR_TEXT_CHARS + 1),
        Err(MonthPanelError::Text(
            CalendarPanelError::EventTitleTooLong {
                day: 2,
                event: 1,
                chars: MAX_CALENDAR_TEXT_CHARS + 1
            }
        ))
    );
}

#[test]
fn a_month_has_no_places_and_one_event_that_comes_next_at_most() {
    let placed = second_day(|day| {
        day.events = vec![CalendarEvent {
            place: Some("Gurney Plaza".to_owned()),
            ..event("All day", "Busy")
        }];
        day.total = 1;
    });
    assert_eq!(placed, Err(MonthPanelError::Place { day: 2, event: 1 }));

    let next = |count| {
        second_day(move |day| {
            day.events = vec![
                CalendarEvent {
                    next: true,
                    ..event("All day", "Busy")
                };
                count
            ];
            day.total = 8;
        })
    };
    assert!(next(1).is_ok());
    assert_eq!(next(2), Err(MonthPanelError::SeveralNext { events: 2 }));
}

#[test]
fn the_widest_month_fits_in_a_line_to_the_orb() {
    // A control character is written as six bytes, the most one takes.
    let full = |count| chars('\u{1}', count);
    let widest = MonthDay {
        label: full(MAX_CALENDAR_LABEL_CHARS),
        today: false,
        total: u32::MAX,
        events: vec![
            event(
                &full(MAX_CALENDAR_LABEL_CHARS),
                &full(MAX_CALENDAR_TEXT_CHARS)
            );
            MAX_MONTH_DAY_EVENTS
        ],
    };
    let parts = Parts {
        title: full(MAX_CALENDAR_TITLE_CHARS),
        blanks: 6,
        known_days: 31,
        days: vec![widest; 31],
    };

    let line = ToOrb::ShowMonth(parts.built().expect("within the limits"))
        .encode()
        .expect("fits");

    assert!(line.len() < MAX_TO_ORB_LINE_BYTES);
}
