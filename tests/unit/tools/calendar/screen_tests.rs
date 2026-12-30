use orb_protocol::CalendarView;

use super::*;
use crate::clients::google_calendar::CalendarEvent as Event;
use crate::tools::calendar::answer::About;
use crate::tools::calendar::dates::{self, DayPart, When};

/// Tuesday 29 December 2026, 09:00.
const NOW: &str = "2026-12-29T09:00[Asia/Singapore]";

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

/// Sunday 3 January 2027, 09:00: the last day of its week and weekend.
const SUNDAY: &str = "2027-01-03T09:00[Asia/Singapore]";

/// What would be opened for a question asked at `now`.
fn screen_at(
    now: &str,
    when: When,
    part: Option<DayPart>,
    scope: Scope,
    about: Option<&str>,
    events: &[Event],
    has_more: bool,
) -> Option<Screen> {
    let now: Zoned = now.parse().expect("a time");
    let about = about.and_then(About::new);
    let found = Found {
        scope,
        about: about.as_ref(),
        events: events.iter().collect(),
        has_more,
    };
    let asked = dates::asked(when, part, None, &now).expect("a date");
    panel(&asked, &found, &now)
}

fn calendar_of(screen: Screen) -> CalendarPanel {
    match screen {
        Screen::Told(calendar) | Screen::Quiet(calendar) => calendar,
        Screen::Month(month) => panic!("expected the calendar, got {month:?}"),
    }
}

fn shown(
    when: When,
    part: Option<DayPart>,
    scope: Scope,
    about: Option<&str>,
    events: &[Event],
    has_more: bool,
) -> Option<CalendarPanel> {
    screen_at(NOW, when, part, scope, about, events, has_more).map(calendar_of)
}

fn range(when: When, events: &[Event]) -> CalendarPanel {
    shown(when, None, Scope::Range, None, events, false).expect("a calendar")
}

fn labels(calendar: &CalendarPanel) -> Vec<&str> {
    let days = calendar.days().iter();
    days.map(|day| day.label.as_str()).collect()
}

/// This week as it is from `NOW`, Tuesday to Sunday.
const THIS_WEEK: [&str; 6] = [
    "Today",
    "Tomorrow",
    "Thursday 31 December",
    "Friday 1 January",
    "Saturday 2 January",
    "Sunday 3 January",
];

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
    assert_eq!(week.view(), CalendarView::Ring);
    assert_eq!(labels(&week), THIS_WEEK);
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
fn a_list_of_a_day_opens_with_none_to_eight_events() {
    let events: Vec<Event> = (0..9).map(|_| standup()).collect();
    for (count, unread, expected) in [
        (0, false, Some((0, false))),
        // Nothing was read and there is more: "Nothing planned" could be false.
        (0, true, None),
        (1, false, Some((1, false))),
        (1, true, Some((1, true))),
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

#[test]
fn a_free_day_is_a_list_with_its_label_and_no_events() {
    for (when, part, title, label) in [
        (When::Today, None, "Today", "Today"),
        (When::Tonight, None, "Tonight", "Today"),
        (
            When::Tomorrow,
            Some(DayPart::Morning),
            "Tomorrow, morning",
            "Tomorrow",
        ),
        (When::Friday, None, "Friday 1 January", "Friday 1 January"),
    ] {
        let calendar = shown(when, part, Scope::Range, None, &[], false).expect("a calendar");
        assert_eq!(calendar.view(), CalendarView::List, "{title}");
        assert_eq!(calendar.title(), title);
        assert_eq!(labels(&calendar), [label]);
        assert_eq!(rows(&calendar), [""; 0]);
        assert!(!calendar.has_more());
    }
}

#[test]
fn a_range_of_more_than_one_day_is_a_ring() {
    use CalendarView::{List, Ring};
    for (now, when, view) in [
        (NOW, When::Today, List),
        (NOW, When::Tonight, List),
        (NOW, When::Tomorrow, List),
        (NOW, When::Friday, List),
        (NOW, When::ThisWeekend, Ring),
        (NOW, When::NextWeekend, Ring),
        (NOW, When::ThisWeek, Ring),
        (NOW, When::NextWeek, Ring),
        // What is left of them is one day.
        (SUNDAY, When::ThisWeek, List),
        (SUNDAY, When::ThisWeekend, List),
    ] {
        let screen = screen_at(now, when, None, Scope::Range, None, &[], false);
        let calendar = calendar_of(screen.expect("a calendar"));
        assert_eq!(calendar.view(), view, "{when:?} at {now}");
    }
}

#[test]
fn a_ring_has_every_day_of_the_range_in_order() {
    let week = range(When::ThisWeek, &[]);
    assert_eq!(labels(&week), THIS_WEEK);
    assert!(week.days().iter().all(|day| day.events.is_empty()));
    assert!(!week.has_more());

    assert_eq!(
        labels(&range(When::NextWeekend, &[])),
        ["Saturday 9 January", "Sunday 10 January"]
    );
    let next = range(When::NextWeek, &[]);
    assert_eq!(next.days().len(), 7);
    assert_eq!(next.days()[0].label, "Monday 4 January");
    assert_eq!(next.days()[6].label, "Sunday 10 January");
}

/// One event, or the next one, is said and not shown (calendar 04).
#[test]
fn a_question_about_an_event_needs_two_to_open_and_is_a_list() {
    let events = [standup(), whole("Standup day", "2026-12-30", "2026-12-30")];
    for (when, scope, about) in [
        (When::NextEvent, Scope::NextEvent, None),
        (When::NextEvent, Scope::NextEvent, Some("standup")),
        (When::ThisWeek, Scope::Range, Some("standup")),
        (When::ThisWeek, Scope::SearchedAhead, Some("standup")),
    ] {
        for count in [0, 1] {
            let calendar = shown(when, None, scope, about, &events[..count], false);
            assert_eq!(calendar, None, "{scope:?} {count}");
        }
        let calendar = shown(when, None, scope, about, &events, false).expect("a calendar");
        assert_eq!(calendar.view(), CalendarView::List, "{scope:?}");
        assert_eq!(rows(&calendar).len(), 2, "{scope:?}");
    }
}

/// The model is told of the Panel only as often as it was before.
#[test]
fn the_model_is_told_of_two_events_or_more() {
    let camp = whole("Camp", "2026-12-30", "2027-01-01");
    for (events, told) in [
        (vec![], false),
        (vec![standup()], false),
        // Three rows of the ring, and still one event.
        (vec![camp], false),
        (vec![standup(), standup()], true),
    ] {
        let screen = screen_at(
            NOW,
            When::ThisWeek,
            None,
            Scope::Range,
            None,
            &events,
            false,
        )
        .expect("a calendar");
        assert_eq!(matches!(screen, Screen::Told(_)), told, "{events:?}");
    }
}

#[test]
fn an_event_over_several_days_is_on_each_day_of_the_ring_that_it_covers() {
    let week = range(
        When::ThisWeek,
        &[
            whole("Camp", "2026-12-28", "2026-12-31"),
            timed("Shift", "2026-12-29T22:00", "2026-12-30T10:00"),
            timed("Party", "2026-12-30T21:00", "2026-12-31T00:00"),
            timed("Pill", "2026-12-31T00:00", "2026-12-31T00:00"),
            timed("Cruise", "2026-12-31T22:00", "2027-01-02T06:00"),
            whole("Trip", "2027-01-02", "2027-01-06"),
        ],
    );

    assert_eq!(
        rows(&week),
        [
            "Today: Until 31 December Camp",
            // The next event, marked once: on the day it starts.
            "Today: * From 10:00 PM Shift",
            "Tomorrow: Until 31 December Camp",
            "Tomorrow: Until 10:00 AM Shift",
            "Tomorrow: 9:00 PM to 12:00 AM Party",
            "Thursday 31 December: All day Camp",
            "Thursday 31 December: 12:00 AM Pill",
            "Thursday 31 December: From 10:00 PM Cruise",
            "Friday 1 January: All day Cruise",
            "Saturday 2 January: Until 6:00 AM Cruise",
            "Saturday 2 January: Until 6 January Trip",
            "Sunday 3 January: Until 6 January Trip",
        ]
    );
    assert_eq!(labels(&week), THIS_WEEK);
}

/// A day without events reads as free, so one that was not read is left out.
#[test]
fn a_ring_with_more_to_read_ends_at_the_day_of_the_last_event_read() {
    let camp = || whole("Camp", "2026-12-28", "2027-01-02");
    let dentist = timed("Dentist", "2026-12-31T14:00", "2026-12-31T15:00");

    let cut = shown(
        When::ThisWeek,
        None,
        Scope::Range,
        None,
        &[camp(), standup(), dentist],
        true,
    )
    .expect("a calendar");
    assert_eq!(labels(&cut), &THIS_WEEK[..3]);
    assert_eq!(cut.days()[2].events.len(), 2);
    assert!(cut.has_more());

    // Every event read began before the range: only its first day is known.
    let early = shown(When::NextWeekend, None, Scope::Range, None, &[camp()], true);
    let early = early.expect("a calendar");
    assert_eq!(early.view(), CalendarView::Ring);
    assert_eq!(labels(&early), ["Saturday 9 January"]);
    assert!(early.has_more());

    let none = shown(When::ThisWeek, None, Scope::Range, None, &[], true);
    assert_eq!(none, None);
}

/// Ring rows as `(days sent, events on each, has_more)`.
fn ring_of(events: &[Event]) -> (usize, Vec<usize>, bool) {
    let week = range(When::ThisWeek, events);
    let mut counts: Vec<usize> = week.days().iter().map(|day| day.events.len()).collect();
    let days = counts.len();
    while counts.last() == Some(&0) {
        counts.pop();
    }
    (days, counts, week.has_more())
}

/// Literal limits, so that a changed `MAX_RING_EVENTS` fails.
#[test]
fn a_ring_holds_sixteen_rows_and_ends_at_the_day_that_does_not_fit() {
    let dates = ["2026-12-29", "2026-12-30", "2026-12-31", "2027-01-01"];
    let on = |counts: &[usize]| -> Vec<Event> {
        let days = dates.iter().zip(counts);
        days.flat_map(|(date, &count)| (0..count).map(|_| whole("x", date, date)))
            .collect()
    };
    for (counts, expected) in [
        (vec![16], (6, vec![16], false)),
        (vec![17], (1, vec![16], true)),
        (vec![10, 6], (6, vec![10, 6], false)),
        // Part of the second day fits.
        (vec![10, 7], (2, vec![10, 6], true)),
        // None of the third does, so it is not sent as free.
        (vec![10, 6, 1], (2, vec![10, 6], true)),
        // The third is free and was read; the fourth does not fit.
        (vec![10, 6, 0, 1], (3, vec![10, 6], true)),
    ] {
        assert_eq!(ring_of(&on(&counts)), expected, "{counts:?}");
    }

    // Three events over the whole week are 18 rows.
    let week = || whole("x", "2026-12-29", "2027-01-03");
    let three = [week(), week(), week()];
    assert_eq!(ring_of(&three), (6, vec![3, 3, 3, 3, 3, 1], true));
}

fn month(year: u16, number: u8) -> CalendarMonth {
    CalendarMonth::new(year, number).expect("a month")
}

/// What `opened` would show at `NOW`.
fn month_of(opened: CalendarMonth, events: &[Event], has_more: bool) -> MonthPanel {
    let now: Zoned = NOW.parse().expect("a time");
    month_panel(opened, events, has_more, &now).expect("within the limits")
}

fn december(events: &[Event], has_more: bool) -> MonthPanel {
    month_of(month(2026, 12), events, has_more)
}

/// The events of each day that has any, as `day: time title`, with `*` on the
/// next one.
fn month_rows(shown: &MonthPanel) -> Vec<String> {
    (1..)
        .zip(shown.days())
        .flat_map(|(number, day)| {
            day.events.iter().map(move |event| {
                let next = if event.next { "* " } else { "" };
                format!("{number}: {next}{} {}", event.time, event.title)
            })
        })
        .collect()
}

#[test]
fn a_month_has_each_of_its_days_named_in_full_and_today_marked() {
    let shown = december(&[], false);

    assert_eq!(shown.month(), month(2026, 12));
    assert_eq!(shown.title(), "December 2026");
    assert_eq!(shown.previous(), Some(month(2026, 11)));
    assert_eq!(shown.next(), Some(month(2027, 1)));
    assert_eq!((shown.blanks(), shown.known_days()), (1, 31));
    assert_eq!(shown.days().len(), 31);
    assert_eq!(shown.days()[0].label, "Tuesday 1 December");
    // Today and tomorrow are named in full too.
    assert_eq!(shown.days()[28].label, "Tuesday 29 December");
    assert_eq!(shown.days()[29].label, "Wednesday 30 December");
    let marked: Vec<usize> = (1..)
        .zip(shown.days())
        .filter(|(_, day)| day.today)
        .map(|(number, _)| number)
        .collect();
    assert_eq!(marked, [29]);
}

#[test]
fn the_blanks_before_the_first_count_from_monday() {
    for (year, number, blanks, days, title) in [
        // Begins on a Monday, on a Sunday, and is a leap February.
        (2027, 2, 0, 28, "February 2027"),
        (2026, 11, 6, 30, "November 2026"),
        (2028, 2, 1, 29, "February 2028"),
    ] {
        let shown = month_of(month(year, number), &[], false);

        assert_eq!(
            (shown.blanks(), shown.days().len(), shown.known_days()),
            (blanks, days, u8::try_from(days).expect("a month's days")),
            "{title}"
        );
        assert_eq!(shown.title(), title);
        assert!(shown.days().iter().all(|day| !day.today), "{title}");
    }
    assert_eq!(
        month_of(month(2028, 2), &[], false).days()[28].label,
        "Tuesday 29 February"
    );
}

#[test]
fn an_event_over_the_turn_of_a_month_is_on_the_days_of_this_one() {
    let shown = december(
        &[
            whole("Camp", "2026-11-29", "2026-12-02"),
            timed("Flight", "2026-11-30T22:00", "2026-12-01T02:00"),
            timed("Count down", "2026-12-31T23:00", "2027-01-01T01:00"),
        ],
        false,
    );

    assert_eq!(
        month_rows(&shown),
        [
            "1: Until 2 December Camp",
            "1: Until 2:00 AM Flight",
            "2: All day Camp",
            // The only timed one that has not started.
            "31: * From 11:00 PM Count down",
        ]
    );
}

#[test]
fn an_event_that_ends_at_midnight_is_not_on_the_day_after() {
    let shown = december(
        &[timed("Film", "2026-12-04T22:00", "2026-12-05T00:00")],
        false,
    );

    assert_eq!(month_rows(&shown), ["4: 10:00 PM to 12:00 AM Film"]);
    assert_eq!(shown.days()[4].total, 0);
}

#[test]
fn a_day_counts_all_its_events_and_holds_the_first_8() {
    let many: Vec<Event> = (10..20)
        .map(|hour| {
            let at = format!("2026-12-02T{hour}:00");
            timed(&format!("Call {hour}"), &at, &at)
        })
        .collect();

    let shown = december(&many, false);
    let day = &shown.days()[1];

    assert_eq!(day.total, 10);
    let titles: Vec<&str> = day
        .events
        .iter()
        .map(|event| event.title.as_str())
        .collect();
    assert_eq!(
        titles,
        [
            "Call 10", "Call 11", "Call 12", "Call 13", "Call 14", "Call 15", "Call 16", "Call 17"
        ]
    );
}

#[test]
fn only_the_month_that_holds_now_marks_the_event_that_comes_next() {
    let events = [
        timed("Breakfast", "2026-12-29T08:00", "2026-12-29T08:30"),
        whole("Holiday", "2026-12-29", "2026-12-29"),
        timed("Trip", "2026-12-30T09:00", "2026-12-31T09:00"),
        timed("Lunch", "2026-12-31T12:00", "2026-12-31T13:00"),
    ];

    assert_eq!(
        month_rows(&december(&events, false)),
        [
            "29: 8:00 AM to 8:30 AM Breakfast",
            "29: All day Holiday",
            "30: * From 9:00 AM Trip",
            "31: Until 9:00 AM Trip",
            "31: 12:00 PM to 1:00 PM Lunch",
        ]
    );
    // The first event of a later month may not be the next one.
    let later = [timed("Dentist", "2027-01-05T10:00", "2027-01-05T11:00")];
    assert_eq!(
        month_rows(&month_of(month(2027, 1), &later, false)),
        ["5: 10:00 AM to 11:00 AM Dentist"]
    );
}

#[test]
fn a_month_shows_no_place_and_an_event_without_a_title_reads_busy() {
    let mut untitled = standup();
    untitled.title = None;

    let shown = december(&[untitled], false);

    assert_eq!(shown.days()[28].events[0].title, "Busy");
    assert_eq!(shown.days()[28].events[0].place, None);
}

#[test]
fn the_day_of_the_last_event_read_and_every_later_one_are_not_read() {
    let events = [
        timed("Dentist", "2026-12-02T10:00", "2026-12-02T11:00"),
        whole("Camp", "2026-12-09", "2026-12-12"),
        timed("Lunch", "2026-12-10T12:00", "2026-12-10T13:00"),
        timed("Dinner", "2026-12-10T19:00", "2026-12-10T20:00"),
    ];

    let shown = december(&events, true);

    assert_eq!(shown.known_days(), 9);
    assert_eq!(
        month_rows(&shown),
        [
            "2: 10:00 AM to 11:00 AM Dentist",
            "9: Until 12 December Camp"
        ]
    );
    assert!(
        shown.days()[9..]
            .iter()
            .all(|day| day.total == 0 && day.events.is_empty())
    );
    assert_eq!(december(&events, false).known_days(), 31);
}

#[test]
fn no_day_is_read_when_the_events_left_unread_may_be_on_the_first() {
    let from_last_month = [whole("Camp", "2026-11-29", "2026-12-03")];
    let on_the_first = [timed("Run", "2026-12-01T07:00", "2026-12-01T08:00")];
    for events in [&from_last_month[..], &on_the_first[..], &[]] {
        let shown = december(events, true);

        assert_eq!(shown.known_days(), 0);
        assert_eq!(month_rows(&shown), [""; 0]);
    }
}
