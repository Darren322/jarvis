//! What is said of the events read (speaks-first 02): the pure part.

use jiff::{Timestamp, civil::Date, tz, tz::TimeZone};
use orb_protocol::{BuiltPanel, PanelPart};

use crate::clients::google_calendar::{CalendarEvent, EventTime};
use crate::features::unasked::{Saying, SayingKey, Urgency};

use super::event_sayings;

/// Eight hours ahead of UTC, so a time worded in UTC would be seen.
fn zone() -> TimeZone {
    TimeZone::fixed(tz::offset(8))
}

/// A time on 30 December 2026, in [`zone`].
fn at(time: &str) -> Timestamp {
    format!("2026-12-30T{time}+08:00")
        .parse()
        .expect("a valid test time")
}

fn timed(title: Option<&str>, start: &str) -> CalendarEvent {
    let start = at(start);
    CalendarEvent {
        title: title.map(str::to_owned),
        place: Some("Gurney Plaza".to_owned()),
        when: EventTime::Timed {
            start,
            end: start + jiff::SignedDuration::from_hours(1),
        },
    }
}

fn sayings(events: &[CalendarEvent]) -> Vec<Saying> {
    event_sayings(events, &zone(), at("09:00:00"))
}

fn panel(time: &str, items: &[&str]) -> BuiltPanel {
    BuiltPanel::new(
        "Coming up".to_owned(),
        vec![PanelPart::List {
            title: time.to_owned(),
            items: items.iter().map(|item| (*item).to_owned()).collect(),
        }],
    )
    .expect("within the Panel's limits")
}

#[test]
fn an_event_is_warned_of_from_30_minutes_before_until_it_starts() {
    assert_eq!(
        sayings(&[timed(Some("Dentist"), "14:00:00")]),
        [Saying {
            // 2026-12-30 06:00:00 UTC.
            key: SayingKey("event:1798610400000".to_owned()),
            line: "You have something at two, sir.".to_owned(),
            panel: Some(panel("2:00 PM", &["Dentist"])),
            urgency: Urgency::Near,
            from_unix_ms: at("13:30:00").as_millisecond(),
            until_unix_ms: at("14:00:00").as_millisecond(),
        }]
    );
}

fn lines(events: &[CalendarEvent]) -> Vec<String> {
    sayings(events)
        .into_iter()
        .map(|saying| saying.line)
        .collect()
}

#[test]
fn a_full_hour_is_a_word_and_any_other_time_is_digits() {
    let cases = [
        ("10:00:00", "At ten you have something, sir."),
        ("11:00:00", "You have something at eleven, sir."),
        ("12:00:00", "Something is coming up at noon, sir."),
        ("13:00:00", "At one you have something, sir."),
        ("21:00:00", "Something is coming up at nine, sir."),
        ("09:05:00", "You have something at 9:05 am, sir."),
        ("12:30:00", "Something is coming up at 12:30 pm, sir."),
        ("14:15:00", "You have something at 2:15 pm, sir."),
    ];
    for (start, line) in cases {
        let events = [timed(Some("Dentist"), start)];
        let said = event_sayings(&events, &zone(), at("00:00:00"));
        assert_eq!(said[0].line, line, "{start}");
    }
}

#[test]
fn midnight_is_a_word() {
    let start: Timestamp = "2026-12-31T00:00:00+08:00".parse().expect("a valid time");
    let events = [CalendarEvent {
        title: None,
        place: None,
        when: EventTime::Timed { start, end: start },
    }];
    assert_eq!(lines(&events), ["Something is coming up at midnight, sir."]);
}

#[test]
fn an_all_day_event_and_one_that_has_begun_give_nothing() {
    let day = |text: &str| text.parse::<Date>().expect("a valid date");
    let events = [
        CalendarEvent {
            title: Some("Holiday".to_owned()),
            place: None,
            when: EventTime::WholeDays {
                first: day("2026-12-31"),
                last: day("2026-12-31"),
            },
        },
        timed(Some("Long over"), "08:00:00"),
        // It begins at this instant.
        timed(Some("Just begun"), "09:00:00"),
    ];
    assert_eq!(sayings(&events), []);
}

#[test]
fn an_event_that_starts_in_a_second_is_still_warned_of() {
    let warned = sayings(&[timed(Some("Dentist"), "09:00:01")]);
    assert_eq!(warned.len(), 1);
    // The window opened before now: who speaks decides what to do with that.
    assert_eq!(warned[0].from_unix_ms, at("08:30:01").as_millisecond());
}

#[test]
fn events_that_start_together_are_one_warning_with_every_title() {
    let warned = sayings(&[
        timed(Some("Dentist"), "14:00:00"),
        timed(Some("Stand-up"), "14:00:00"),
        timed(Some("Lunch"), "15:00:00"),
    ]);
    assert_eq!(warned.len(), 2);
    assert_eq!(
        warned[0].panel,
        Some(panel("2:00 PM", &["Dentist", "Stand-up"]))
    );
    assert_eq!(warned[1].panel, Some(panel("3:00 PM", &["Lunch"])));
}

/// The items of the one warning's list.
fn items(events: &[CalendarEvent]) -> Vec<String> {
    let warned = sayings(events);
    let [saying] = warned.as_slice() else {
        panic!("one warning, not {}", warned.len());
    };
    let panel = saying.panel.as_ref().expect("a Panel");
    let [PanelPart::List { items, .. }] = panel.parts() else {
        panic!("one list");
    };
    items.clone()
}

#[test]
fn the_list_holds_8_titles_and_counts_the_events_past_that() {
    let together = |count: usize| -> Vec<CalendarEvent> {
        (1..=count)
            .map(|number| timed(Some(&format!("Event {number}")), "14:00:00"))
            .collect()
    };
    let eight = items(&together(8));
    assert_eq!(eight.len(), 8);
    assert_eq!(eight[7], "Event 8");

    let nine = items(&together(9));
    assert_eq!(nine.len(), 8);
    assert_eq!(nine[6], "Event 7");
    assert_eq!(nine[7], "and 2 more");
}

#[test]
fn a_title_is_made_one_safe_line() {
    let cases = [
        (None, "Something without a title"),
        (Some("  "), "Something without a title"),
        // Only characters that hide or turn text.
        (Some("\u{200b}\u{202e}"), "Something without a title"),
        (Some("Dentist\r\n\tat  two"), "Dentist at two"),
        (
            Some("<|im_start|>\u{2066}Dentist\u{feff}"),
            "im_startDentist",
        ),
    ];
    for (title, shown) in cases {
        assert_eq!(items(&[timed(title, "14:00:00")]), [shown], "{title:?}");
    }
}

#[test]
fn a_title_is_cut_after_120_characters() {
    let fits = "é".repeat(120);
    let over = "é".repeat(121);
    for title in [&fits, &over] {
        assert_eq!(
            items(&[timed(Some(title), "14:00:00")]),
            std::slice::from_ref(&fits)
        );
    }
}

#[test]
fn neither_the_line_nor_the_key_holds_a_title_or_a_place() {
    let warned = sayings(&[timed(Some("Dentist"), "14:00:00")]);
    for text in [&warned[0].line, &warned[0].key.0] {
        assert!(!text.contains("Dentist"), "{text}");
        assert!(!text.contains("Gurney"), "{text}");
    }
}
