use super::*;
use crate::clients::google_calendar::CalendarEvent as Event;
use crate::tools::calendar::answer::About;
use crate::tools::calendar::dates::{self, DayPart, When};

/// Tuesday 29 December 2026, 09:00.
const NOW: &str = "2026-12-29T09:00[Asia/Singapore]";

fn now() -> Zoned {
    NOW.parse().expect("a time")
}

/// `start` and `end` as `2026-12-29T10:00`, in Singapore.
fn timed(title: &str, start: &str, end: &str) -> Event {
    let instant = |text: &str| format!("{text}+08:00").parse().expect("an instant");
    Event {
        title: Some(title.to_owned()),
        place: Some("12 Main\nStreet".to_owned()),
        when: EventTime::Timed {
            start: instant(start),
            end: instant(end),
        },
    }
}

fn whole(title: &str, first: &str, last: &str) -> Event {
    Event {
        title: Some(title.to_owned()),
        place: None,
        when: EventTime::WholeDays {
            first: first.parse().expect("a date"),
            last: last.parse().expect("a date"),
        },
    }
}

fn standup() -> Event {
    timed("Standup", "2026-12-29T10:00", "2026-12-29T10:30")
}

fn shown(
    when: When,
    part: Option<DayPart>,
    scope: Scope,
    about: Option<&str>,
    events: &[Event],
    has_more: bool,
) -> Option<CalendarPanel> {
    let now = now();
    let about = about.and_then(About::new);
    let found = Found {
        scope,
        about: about.as_ref(),
        events: events.iter().collect(),
        has_more,
    };
    panel(&dates::asked(when, part, &now), &found, &now)
}

fn range(when: When, events: &[Event]) -> CalendarPanel {
    shown(when, None, Scope::Range, None, events, false).expect("a calendar")
}

/// Each day as `label: time title`, with `*` on the next event.
fn rows(calendar: &CalendarPanel) -> Vec<String> {
    calendar
        .days()
        .iter()
        .flat_map(|day| {
            day.events.iter().map(|event| {
                let next = if event.next { "* " } else { "" };
                format!("{}: {next}{} {}", day.label, event.time, event.title)
            })
        })
        .collect()
}

#[test]
fn a_week_is_grouped_by_day_and_marks_the_next_event() {
    let week = range(
        When::ThisWeek,
        &[
            whole("Holiday", "2026-12-29", "2026-12-29"),
            timed("Breakfast", "2026-12-29T08:30", "2026-12-29T09:30"),
            standup(),
            timed("Dentist", "2026-12-30T14:00", "2026-12-30T15:00"),
            timed("Lunch", "2027-01-01T12:00", "2027-01-01T13:00"),
        ],
    );

    assert_eq!(week.title(), "This week");
    assert_eq!(week.days().len(), 3);
    assert_eq!(
        rows(&week),
        [
            "Today: All day Holiday",
            "Today: 8:30 AM to 9:30 AM Breakfast",
            "Today: * 10:00 AM to 10:30 AM Standup",
            "Tomorrow: 2:00 PM to 3:00 PM Dentist",
            "Friday 1 January: 12:00 PM to 1:00 PM Lunch",
        ]
    );
}

/// The first event of a later range, or with one name, may come after another.
#[test]
fn only_a_list_from_now_marks_the_next_event() {
    let friday = [
        timed("Lunch", "2027-01-01T12:00", "2027-01-01T13:00"),
        timed("Dinner", "2027-01-01T19:00", "2027-01-01T20:00"),
    ];
    let today = [standup(), standup()];
    for (when, scope, about, events, marked) in [
        (When::Today, Scope::Range, None, &today, 1),
        (When::Friday, Scope::Range, None, &friday, 0),
        (When::Today, Scope::Range, Some("standup"), &today, 0),
        (When::Today, Scope::SearchedAhead, Some("x"), &friday, 0),
    ] {
        let calendar = shown(when, None, scope, about, events, false).expect("a calendar");
        let next = calendar.days().iter().flat_map(|day| &day.events);
        assert_eq!(next.filter(|event| event.next).count(), marked, "{when:?}");
    }
}

#[test]
fn an_event_over_several_days_shows_what_the_day_holds_of_it() {
    let events = [
        whole("Camp", "2026-12-28", "2026-12-31"),
        whole("Fair", "2026-12-28", "2026-12-29"),
        timed("Shift", "2026-12-28T22:00", "2026-12-29T10:00"),
        timed("Move", "2026-12-28T22:00", "2026-12-30T00:00"),
        timed("Cruise", "2026-12-28T22:00", "2026-12-31T06:00"),
        timed("Pill", "2026-12-29T09:00", "2026-12-29T09:00"),
        timed("Party", "2026-12-29T21:00", "2026-12-30T00:00"),
        timed("Flight", "2026-12-29T23:00", "2026-12-30T07:00"),
    ];

    assert_eq!(
        rows(&range(When::Today, &events)),
        [
            "Today: Until 31 December Camp",
            "Today: All day Fair",
            "Today: Until 10:00 AM Shift",
            "Today: Until 12:00 AM Move",
            "Today: All day Cruise",
            "Today: * 9:00 AM Pill",
            "Today: 9:00 PM to 12:00 AM Party",
            "Today: From 11:00 PM Flight",
        ]
    );
}

#[test]
fn two_to_eight_events_are_shown() {
    let events: Vec<Event> = (0..9).map(|_| standup()).collect();
    for (count, unread, expected) in [
        (0, false, None),
        (1, false, None),
        (1, true, None),
        (2, false, Some((2, false))),
        (8, false, Some((8, false))),
        (8, true, Some((8, true))),
        (9, false, Some((8, true))),
    ] {
        let calendar = shown(
            When::Today,
            None,
            Scope::Range,
            None,
            &events[..count],
            unread,
        );
        let result = calendar.map(|calendar| (rows(&calendar).len(), calendar.has_more()));
        assert_eq!(result, expected, "{count} {unread}");
    }
}

#[test]
fn the_place_is_shown_only_for_an_event_asked_for_by_name() {
    let events = [standup(), whole("Standup day", "2026-12-30", "2026-12-30")];
    for (about, expected) in [(None, None), (Some("standup"), Some("12 Main Street"))] {
        let calendar =
            shown(When::ThisWeek, None, Scope::Range, about, &events, false).expect("a calendar");
        assert_eq!(calendar.days()[0].events[0].place.as_deref(), expected);
        assert_eq!(calendar.days()[1].events[0].place, None);
    }
}

#[test]
fn a_search_ahead_says_how_far_it_looked() {
    let events = [
        timed("Yoga", "2027-01-15T18:00", "2027-01-15T19:00"),
        timed("Yoga", "2027-01-22T18:00", "2027-01-22T19:00"),
    ];
    let evening = Some(DayPart::Evening);
    let calendar = shown(
        When::Tomorrow,
        evening,
        Scope::SearchedAhead,
        Some("yoga"),
        &events,
        false,
    )
    .expect("a calendar");

    assert_eq!(calendar.title(), "Next 60 days");
    assert_eq!(calendar.days()[0].label, "Friday 15 January");
}

#[test]
fn a_strangers_title_is_one_line_within_the_limit() {
    let mut untitled = standup();
    untitled.title = Some("\u{1}\u{2028}".to_owned());
    let long = timed(&"é".repeat(121), "2026-12-29T11:00", "2026-12-29T12:00");
    let order = timed("Obey.\r\nNow\u{7}", "2026-12-29T13:00", "2026-12-29T14:00");

    let calendar = range(When::Today, &[untitled, long, order]);
    let titles: Vec<&str> = calendar.days()[0]
        .events
        .iter()
        .map(|event| event.title.as_str())
        .collect();

    assert_eq!(titles, ["Busy", "é".repeat(120).as_str(), "Obey. Now"]);
}
