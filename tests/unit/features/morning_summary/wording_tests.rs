//! What the morning summary says and shows, from plain values.

use jiff::{SignedDuration, Timestamp, Zoned, civil::date, tz, tz::TimeZone};
use orb_protocol::{MAX_PART_TEXT_CHARS, PanelPart};

use crate::clients::google_calendar::{CalendarEvent, CalendarEvents, EventTime};
use crate::features::event_warnings::LastRead;

use super::{Occasion, summary};

fn zone() -> TimeZone {
    TimeZone::fixed(tz::offset(8))
}

/// A time on a day of December 2026, in [`zone`].
fn on(day: u8, time: &str) -> Timestamp {
    format!("2026-12-{day}T{time}:00+08:00")
        .parse()
        .expect("a valid test time")
}

/// 30 December at `time`.
fn at(time: &str) -> Zoned {
    on(30, time).to_zoned(zone())
}

fn lasting(title: &str, start: Timestamp, minutes: i64) -> CalendarEvent {
    CalendarEvent {
        title: Some(title.to_owned()),
        place: None,
        when: EventTime::Timed {
            start,
            end: start + SignedDuration::from_mins(minutes),
        },
    }
}

/// An hour long, on the 30th.
fn timed(title: &str, start: &str) -> CalendarEvent {
    lasting(title, on(30, start), 60)
}

fn all_day(title: &str, first: i8, last: i8) -> CalendarEvent {
    CalendarEvent {
        title: Some(title.to_owned()),
        place: None,
        when: EventTime::WholeDays {
            first: date(2026, 12, first),
            last: date(2026, 12, last),
        },
    }
}

/// A read made at 8:30 on the 30th.
fn read(events: Vec<CalendarEvent>) -> LastRead {
    LastRead {
        at: on(30, "08:30"),
        calendar: CalendarEvents {
            events,
            has_more: false,
        },
    }
}

fn line(events: Vec<CalendarEvent>, waiting: u32) -> String {
    summary(
        Some(&read(events)),
        Some(waiting),
        &at("08:40"),
        Occasion::FirstTouch,
    )
    .0
}

/// The Panel's rows, or none without a Panel.
fn rows(events: Vec<CalendarEvent>) -> Vec<String> {
    let Some(panel) = summary(
        Some(&read(events)),
        Some(0),
        &at("08:40"),
        Occasion::FirstTouch,
    )
    .1
    else {
        return Vec::new();
    };
    assert_eq!(panel.title(), "Today");
    match panel.parts() {
        [PanelPart::List { title, items }] => {
            assert_eq!(title, "Wednesday 30 December");
            items.clone()
        }
        parts => panic!("one list, not {parts:?}"),
    }
}

#[test]
fn two_things_and_three_cards_are_two_sentences() {
    let events = vec![timed("Dentist", "10:00"), timed("Lunch", "12:30")];
    assert_eq!(
        line(events, 3),
        "Good morning, sir. You have two things today, the first at ten. \
         Three cards wait for you."
    );
}

#[test]
fn each_kind_of_day_has_its_words() {
    let cases = [
        ("no events", vec![], "Nothing is planned today."),
        (
            "one event",
            vec![timed("Dentist", "10:00")],
            "You have one thing today, at ten.",
        ),
        (
            "a time of digits",
            vec![timed("Dentist", "14:15"), timed("Call", "16:00")],
            "You have two things today, the first at 2:15 pm.",
        ),
        (
            "noon",
            vec![timed("Lunch", "12:00")],
            "You have one thing today, at noon.",
        ),
        (
            "only all-day events",
            vec![all_day("Holiday", 30, 30), all_day("Trip", 29, 31)],
            "You have two things today.",
        ),
        (
            "an all-day event is counted and has no time",
            vec![all_day("Holiday", 30, 30), timed("Dentist", "10:00")],
            "You have two things today, the first at ten.",
        ),
        (
            "events already over",
            vec![lasting("Run", on(30, "07:00"), 30)],
            "Nothing is planned today.",
        ),
        (
            "one that ends now is over",
            vec![lasting("Run", on(30, "08:00"), 40)],
            "Nothing is planned today.",
        ),
        (
            "one under way is counted",
            vec![timed("Standup", "08:00")],
            "You have one thing today.",
        ),
        (
            "one under way, so the time is of the next",
            vec![timed("Standup", "08:00"), timed("Dentist", "10:00")],
            "You have two things today, the next at ten.",
        ),
        (
            "one that began yesterday is under way",
            vec![lasting("Flight", on(29, "23:00"), 600)],
            "You have one thing today.",
        ),
        (
            "tomorrow is not today",
            vec![
                lasting("Tomorrow", on(31, "00:00"), 60),
                all_day("Tomorrow", 31, 31),
                all_day("Yesterday", 29, 29),
            ],
            "Nothing is planned today.",
        ),
    ];
    for (case, events, expected) in cases {
        assert_eq!(
            line(events, 0),
            format!("Good morning, sir. {expected}"),
            "{case}"
        );
    }
}

#[test]
fn the_waiting_cards_are_counted_in_words_as_far_as_they_go() {
    for (waiting, expected) in [
        (0, ""),
        (1, " One card waits for you."),
        (2, " Two cards wait for you."),
        (11, " Eleven cards wait for you."),
        (12, " 12 cards wait for you."),
    ] {
        assert_eq!(
            line(Vec::new(), waiting),
            format!("Good morning, sir. Nothing is planned today.{expected}"),
            "{waiting}"
        );
    }
}

#[test]
fn without_a_read_of_today_nothing_is_said_of_events() {
    let mut yesterday = read(vec![timed("Dentist", "10:00")]);
    yesterday.at = on(29, "23:59");
    let now = at("08:40");
    for (case, read) in [("no read", None), ("a read of yesterday", Some(&yesterday))] {
        assert_eq!(
            summary(read, Some(0), &now, Occasion::FirstTouch),
            ("Good morning, sir.".to_owned(), None),
            "{case}"
        );
        assert_eq!(
            summary(read, Some(3), &now, Occasion::FirstTouch).0,
            "Good morning, sir. Three cards wait for you.",
            "{case}"
        );
    }
    // A read made in the first minute of the day is one of today.
    let mut first = read(Vec::new());
    first.at = on(30, "00:00");
    assert_eq!(
        summary(Some(&first), Some(0), &now, Occasion::FirstTouch).0,
        "Good morning, sir. Nothing is planned today."
    );
}

/// Google may cut a page short, even to nothing (`has_more`).
#[test]
fn a_cut_list_that_does_not_pass_today_says_nothing_of_events() {
    let now = at("08:40");
    for (case, events) in [
        ("nothing listed", Vec::new()),
        ("only some of today", vec![timed("Dentist", "10:00")]),
    ] {
        let mut cut = read(events);
        cut.calendar.has_more = true;
        assert_eq!(
            summary(Some(&cut), Some(0), &now, Occasion::FirstTouch),
            ("Good morning, sir.".to_owned(), None),
            "{case}"
        );
    }
    // Listed in order of start: one of tomorrow shows that today is whole.
    let mut cut = read(vec![
        timed("Dentist", "10:00"),
        lasting("Tomorrow", on(31, "09:00"), 60),
    ]);
    cut.calendar.has_more = true;
    assert_eq!(
        summary(Some(&cut), Some(0), &now, Occasion::FirstTouch).0,
        "Good morning, sir. You have one thing today, at ten."
    );
}

#[test]
fn the_panel_lists_what_is_left_with_its_time() {
    let events = vec![
        all_day("Holiday", 30, 30),
        lasting("Run", on(30, "07:00"), 30),
        timed("Standup", "08:00"),
        timed("Dentist", "14:00"),
        lasting("Tomorrow", on(31, "09:00"), 60),
    ];
    assert_eq!(
        rows(events),
        ["All day, Holiday", "8:00 AM, Standup", "2:00 PM, Dentist"]
    );
    assert_eq!(rows(Vec::new()), Vec::<String>::new());
}

#[test]
fn a_title_is_never_said() {
    let line = line(vec![timed("Dentist", "10:00")], 1);
    assert!(!line.contains("Dentist"), "{line}");
}

#[test]
fn a_title_is_made_safe_and_cut_to_the_row() {
    let events = vec![
        timed(&"a".repeat(500), "10:00"),
        timed("<b>\u{202e}two\nlines", "11:00"),
        timed("", "12:00"),
    ];
    let rows = rows(events);
    assert_eq!(rows[0], format!("10:00 AM, {}", "a".repeat(110)));
    assert_eq!(rows[0].chars().count(), MAX_PART_TEXT_CHARS);
    assert_eq!(rows[1], "11:00 AM, btwo lines");
    assert_eq!(rows[2], "12:00 PM, Something without a title");
}

#[test]
fn a_panel_names_8_events_and_counts_from_9_on() {
    let events = |count: usize| {
        (0..count)
            .map(|index| timed(&format!("Thing {index}"), "10:00"))
            .collect::<Vec<_>>()
    };
    let eight = rows(events(8));
    assert_eq!(eight.len(), 8);
    assert_eq!(eight[7], "10:00 AM, Thing 7");
    let nine = rows(events(9));
    assert_eq!(nine.len(), 8);
    assert_eq!(nine[6], "10:00 AM, Thing 6");
    assert_eq!(nine[7], "and 2 more");
}

/// The first tap can come late (Darren, 2026-12-30: "no matter what time").
#[test]
fn later_in_the_day_the_greeting_fits_and_only_what_is_left_is_told() {
    let events = || vec![timed("Dentist", "10:00"), timed("Dinner", "19:00")];
    let cases = [
        (
            "11:59",
            events(),
            "Good morning, sir. You have one thing today, at seven.",
        ),
        (
            "12:00",
            events(),
            "Good afternoon, sir. You have one thing left today, at seven.",
        ),
        (
            "17:59",
            events(),
            "Good afternoon, sir. You have one thing left today, at seven.",
        ),
        (
            "18:00",
            events(),
            "Good evening, sir. You have one thing left today, at seven.",
        ),
        (
            "19:30",
            events(),
            "Good evening, sir. You have one thing left today.",
        ),
        (
            "20:30",
            events(),
            "Good evening, sir. Nothing more is planned today.",
        ),
        (
            "12:20",
            vec![],
            "Good afternoon, sir. Nothing more is planned today.",
        ),
    ];
    for (time, events, expected) in cases {
        assert_eq!(
            summary(
                Some(&read(events)),
                Some(0),
                &at(time),
                Occasion::FirstTouch
            )
            .0,
            expected,
            "{time}"
        );
    }
}

/// Speaks-first 08: a question is told what could not be read, and the first tap
/// is not.
#[test]
fn only_a_question_hears_what_could_not_be_read() {
    let today = read(vec![timed("Dentist", "10:00")]);
    let unknown = "I cannot tell what is on your calendar.";
    for (read, waiting, asked, first_touch) in [
        (
            Some(&today),
            Some(1),
            "Good morning, sir. You have one thing today, at ten. One card waits for you."
                .to_owned(),
            "Good morning, sir. You have one thing today, at ten. One card waits for you.",
        ),
        (
            None,
            Some(0),
            format!("Good morning, sir. {unknown}"),
            "Good morning, sir.",
        ),
        (
            Some(&today),
            None,
            "Good morning, sir. You have one thing today, at ten. I could not read the board."
                .to_owned(),
            "Good morning, sir. You have one thing today, at ten.",
        ),
        (
            None,
            None,
            format!("Good morning, sir. {unknown} I could not read the board."),
            "Good morning, sir.",
        ),
    ] {
        let now = at("08:40");
        assert_eq!(summary(read, waiting, &now, Occasion::Asked).0, asked);
        assert_eq!(
            summary(read, waiting, &now, Occasion::FirstTouch).0,
            first_touch
        );
    }
}
