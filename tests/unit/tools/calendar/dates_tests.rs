use jiff::{Timestamp, Zoned, tz::TimeZone};
use serde_json::json;

use super::*;

/// Tuesday 29 December 2026, 09:00.
const NOW: &str = "2026-12-29T09:00[Asia/Singapore]";

fn now(text: &str) -> Zoned {
    text.parse().expect("a zoned time")
}

fn civil(instant: Timestamp, zone: &TimeZone) -> String {
    instant
        .to_zoned(zone.clone())
        .strftime("%m-%d %H:%M %:z")
        .to_string()
}

/// `from..to`, each as `month-day hour:minute` in the zone of `now`.
fn range_text(now: &Zoned, range: Range) -> String {
    let short = |instant| civil(instant, now.time_zone())[..11].to_owned();
    format!("{}..{}", short(range.from), short(range.to))
}

fn check(now_text: &str, when: When, part: Option<DayPart>, range: &str, words: &str) {
    let now = now(now_text);
    let asked = asked(when, part, None, &now).expect("a date");
    assert_eq!(
        (range_text(&now, asked.range).as_str(), asked.words.as_str()),
        (range, words),
        "{when:?} {part:?} at {now_text}"
    );
}

#[test]
fn every_when_with_every_part_on_a_tuesday_morning() {
    use DayPart::{Afternoon, Evening, Morning};

    let parts = [None, Some(Morning), Some(Afternoon), Some(Evening)];
    // A day: without a part, then morning, afternoon and evening.
    let day = |date: &str, next: &str, from: &str| {
        [
            format!("{from}..{next} 00:00"),
            format!("{date} 00:00..{date} 12:00"),
            format!("{date} 12:00..{date} 18:00"),
            format!("{date} 18:00..{next} 00:00"),
        ]
    };
    let days = [
        (
            When::Today,
            "today, Tuesday 29 December",
            day("12-29", "12-30", "12-29 09:00"),
        ),
        (
            When::Tomorrow,
            "tomorrow, Wednesday 30 December",
            day("12-30", "12-31", "12-30 00:00"),
        ),
        (
            When::Tuesday,
            "Tuesday 29 December",
            day("12-29", "12-30", "12-29 09:00"),
        ),
        (
            When::Wednesday,
            "Wednesday 30 December",
            day("12-30", "12-31", "12-30 00:00"),
        ),
        (
            When::Thursday,
            "Thursday 31 December",
            day("12-31", "01-01", "12-31 00:00"),
        ),
        (
            When::Friday,
            "Friday 1 January",
            day("01-01", "01-02", "01-01 00:00"),
        ),
        (
            When::Saturday,
            "Saturday 2 January",
            day("01-02", "01-03", "01-02 00:00"),
        ),
        (
            When::Sunday,
            "Sunday 3 January",
            day("01-03", "01-04", "01-03 00:00"),
        ),
        (
            When::Monday,
            "Monday 4 January",
            day("01-04", "01-05", "01-04 00:00"),
        ),
    ];
    for (when, words, ranges) in &days {
        for (part, range) in parts.iter().zip(ranges) {
            let words = match part {
                None => (*words).to_owned(),
                Some(Morning) => format!("{words}, morning"),
                Some(Afternoon) => format!("{words}, afternoon"),
                Some(Evening) => format!("{words}, evening"),
            };
            check(NOW, *when, *part, range, &words);
        }
    }

    // These take no part: whatever is given is ignored.
    let whole = [
        (
            When::Tonight,
            "12-29 18:00..12-30 00:00",
            "tonight, Tuesday 29 December",
        ),
        (
            When::ThisWeekend,
            "01-02 00:00..01-04 00:00",
            "this weekend, Saturday 2 January to Sunday 3 January",
        ),
        (
            When::ThisWeek,
            "12-29 09:00..01-04 00:00",
            "this week, up to Sunday 3 January",
        ),
        (
            When::NextWeek,
            "01-04 00:00..01-11 00:00",
            "next week, Monday 4 January to Sunday 10 January",
        ),
        (
            When::NextEvent,
            "12-29 09:00..02-28 00:00",
            "the next event",
        ),
    ];
    for (when, range, words) in whole {
        for part in parts {
            check(NOW, when, part, range, words);
        }
    }
}

#[test]
fn at_midnight_a_day_is_whole() {
    let midnight = "2026-12-29T00:00[Asia/Singapore]";
    for (when, part, range, words) in [
        (
            When::Today,
            None,
            "12-29 00:00..12-30 00:00",
            "today, Tuesday 29 December",
        ),
        (
            When::Today,
            Some(DayPart::Morning),
            "12-29 00:00..12-29 12:00",
            "today, Tuesday 29 December, morning",
        ),
        (
            When::Tonight,
            None,
            "12-29 18:00..12-30 00:00",
            "tonight, Tuesday 29 December",
        ),
    ] {
        check(midnight, when, part, range, words);
    }
}

/// A part that is over, and `tonight` late in the evening, are still the whole
/// part: only a day without a part starts now.
#[test]
fn a_part_starts_at_its_own_hour_even_when_that_has_passed() {
    let late = "2026-12-29T23:59[Asia/Singapore]";
    check(
        late,
        When::Today,
        None,
        "12-29 23:59..12-30 00:00",
        "today, Tuesday 29 December",
    );
    check(
        late,
        When::Today,
        Some(DayPart::Morning),
        "12-29 00:00..12-29 12:00",
        "today, Tuesday 29 December, morning",
    );
    check(
        late,
        When::Tonight,
        None,
        "12-29 18:00..12-30 00:00",
        "tonight, Tuesday 29 December",
    );
}

#[test]
fn on_a_sunday_the_week_and_the_weekend_end_tonight() {
    let sunday = "2027-01-03T10:00[Asia/Singapore]";
    for (when, range, words) in [
        (
            When::ThisWeek,
            "01-03 10:00..01-04 00:00",
            "this week, up to Sunday 3 January",
        ),
        (
            When::ThisWeekend,
            "01-03 10:00..01-04 00:00",
            "this weekend, Sunday 3 January",
        ),
        (
            When::NextWeek,
            "01-04 00:00..01-11 00:00",
            "next week, Monday 4 January to Sunday 10 January",
        ),
        (
            When::NextWeekend,
            "01-09 00:00..01-11 00:00",
            "next weekend, Saturday 9 January to Sunday 10 January",
        ),
        (When::Sunday, "01-03 10:00..01-04 00:00", "Sunday 3 January"),
        (When::Monday, "01-04 00:00..01-05 00:00", "Monday 4 January"),
        (
            When::Saturday,
            "01-09 00:00..01-10 00:00",
            "Saturday 9 January",
        ),
    ] {
        check(sunday, when, None, range, words);
    }
}

#[test]
fn next_weekend_is_not_the_coming_one() {
    for today in ["2026-12-29", "2027-01-01", "2027-01-02"] {
        check(
            &format!("{today}T10:00[Asia/Singapore]"),
            When::NextWeekend,
            None,
            "01-09 00:00..01-11 00:00",
            "next weekend, Saturday 9 January to Sunday 10 January",
        );
    }
}

#[test]
fn a_saturday_has_what_is_left_of_the_weekend_and_a_monday_a_whole_next_week() {
    check(
        "2027-01-02T10:00[Asia/Singapore]",
        When::ThisWeekend,
        None,
        "01-02 10:00..01-04 00:00",
        "this weekend, Saturday 2 January to Sunday 3 January",
    );
    check(
        "2027-01-04T10:00[Asia/Singapore]",
        When::NextWeek,
        None,
        "01-11 00:00..01-18 00:00",
        "next week, Monday 11 January to Sunday 17 January",
    );
}

#[test]
fn tomorrow_crosses_a_month_and_a_year() {
    check(
        "2027-02-28T09:00[Asia/Singapore]",
        When::Tomorrow,
        None,
        "03-01 00:00..03-02 00:00",
        "tomorrow, Monday 1 March",
    );
    check(
        "2026-12-31T23:00[Asia/Singapore]",
        When::Tomorrow,
        None,
        "01-01 00:00..01-02 00:00",
        "tomorrow, Friday 1 January",
    );
}

/// London puts its clocks forward on 28 March 2027 and back on 25 October 2026,
/// so those days are 23 and 25 hours long.
#[test]
fn a_day_with_a_change_of_clock_runs_from_midnight_to_midnight() {
    for (now_text, from, to, hours) in [
        (
            "2027-03-27T12:00[Europe/London]",
            "03-28 00:00 +00:00",
            "03-29 00:00 +01:00",
            23,
        ),
        (
            "2026-10-24T12:00[Europe/London]",
            "10-25 00:00 +01:00",
            "10-26 00:00 +00:00",
            25,
        ),
    ] {
        let now = now(now_text);
        let range = asked(When::Tomorrow, None, None, &now)
            .expect("a date")
            .range;
        assert_eq!(
            (
                civil(range.from, now.time_zone()),
                civil(range.to, now.time_zone())
            ),
            (from.to_owned(), to.to_owned())
        );
        assert_eq!(
            (range.to.as_second() - range.from.as_second()) / 3600,
            hours
        );

        let afternoon = asked(When::Tomorrow, Some(DayPart::Afternoon), None, &now)
            .expect("a date")
            .range;
        assert_eq!(
            civil(afternoon.from, now.time_zone())[6..11],
            *"12:00",
            "{now_text}"
        );
    }
}

#[test]
fn only_a_range_within_one_day_covers_one_day() {
    let tuesday = now(NOW);
    let sunday = now("2027-01-03T10:00[Asia/Singapore]");
    for (now, when, expected) in [
        (&tuesday, When::Today, true),
        (&tuesday, When::Tonight, true),
        (&tuesday, When::ThisWeek, false),
        (&tuesday, When::ThisWeekend, false),
        (&tuesday, When::NextEvent, false),
        (&sunday, When::ThisWeek, true),
        (&sunday, When::ThisWeekend, true),
    ] {
        assert_eq!(
            asked(when, None, None, now)
                .expect("a date")
                .range
                .covers_one_day(now.time_zone()),
            expected,
            "{when:?}"
        );
    }
}

/// The schema's names, which Gemma writes.
#[test]
fn every_value_the_model_may_write_is_read() {
    for (written, when) in [
        ("today", When::Today),
        ("tonight", When::Tonight),
        ("tomorrow", When::Tomorrow),
        ("monday", When::Monday),
        ("sunday", When::Sunday),
        ("this_weekend", When::ThisWeekend),
        ("next_weekend", When::NextWeekend),
        ("this_week", When::ThisWeek),
        ("next_week", When::NextWeek),
        ("next_event", When::NextEvent),
        ("this_month", When::ThisMonth),
        ("next_month", When::NextMonth),
        ("january", When::January),
        ("may", When::May),
        ("december", When::December),
    ] {
        let read: When = serde_json::from_value(json!(written)).expect(written);
        assert_eq!(read, when);
    }
}

#[test]
fn what_was_asked_has_a_short_heading() {
    let now: Zoned = NOW.parse().expect("a time");
    for (when, part, title) in [
        (When::Today, None, "Today"),
        (When::Today, Some(DayPart::Afternoon), "Today, afternoon"),
        (When::Tonight, None, "Tonight"),
        (When::Tomorrow, Some(DayPart::Morning), "Tomorrow, morning"),
        (When::Friday, None, "Friday 1 January"),
        (When::ThisWeekend, None, "This weekend"),
        (When::NextWeekend, None, "Next weekend"),
        (When::ThisWeek, None, "This week"),
        (When::NextWeek, None, "Next week"),
        (When::NextEvent, None, "Next event"),
    ] {
        let asked = asked(when, part, None, &now).expect("a date");
        assert_eq!(asked.title, title);
    }
}

fn month(year: u16, number: u8) -> CalendarMonth {
    CalendarMonth::new(year, number).expect("a month")
}

#[test]
fn a_month_runs_from_its_first_midnight_to_the_next_months_in_its_own_zone() {
    for (zone, year, number, from, to) in [
        (
            "Asia/Singapore",
            2026,
            12,
            "2026-11-30T16:00:00Z",
            "2026-12-31T16:00:00Z",
        ),
        // A leap February.
        (
            "Asia/Singapore",
            2028,
            2,
            "2028-01-31T16:00:00Z",
            "2028-02-29T16:00:00Z",
        ),
        // The clocks go forward in this one, so it is an hour short of 31 days.
        (
            "Europe/London",
            2027,
            3,
            "2027-03-01T00:00:00Z",
            "2027-03-31T23:00:00Z",
        ),
    ] {
        let zone = TimeZone::get(zone).expect("a zone");
        let range = month_range(month(year, number), &zone);
        assert_eq!(
            (range.from.to_string(), range.to.to_string()),
            (from.to_owned(), to.to_owned()),
            "{year}-{number}"
        );
    }
}

#[test]
fn the_months_12_back_to_24_ahead_of_todays_can_be_opened() {
    let today = now(NOW).date();
    for (year, number, can) in [
        (2025, 11, false),
        (2025, 12, true),
        (2026, 12, true),
        (2028, 12, true),
        (2029, 1, false),
        (1970, 1, false),
        (9999, 12, false),
    ] {
        assert_eq!(
            is_openable(month(year, number), today),
            can,
            "{year}-{number}"
        );
    }
}

#[test]
fn the_month_beside_one_is_left_out_at_the_end_of_what_can_be_opened() {
    let today = now(NOW).date();
    let beside = |year, number| {
        let month = month(year, number);
        (neighbour(month, -1, today), neighbour(month, 1, today))
    };
    assert_eq!(
        beside(2026, 12),
        (Some(month(2026, 11)), Some(month(2027, 1)))
    );
    assert_eq!(beside(2025, 12), (None, Some(month(2026, 1))));
    assert_eq!(beside(2028, 12), (Some(month(2028, 11)), None));
}

/// `from..to` with the year, then the heading, the words and the whole month.
fn check_dated(
    now_text: &str,
    when: When,
    day: Option<i8>,
    range: &str,
    words: &str,
    whole: Option<(u16, u8)>,
) {
    let now = now(now_text);
    let asked = asked(when, None, day, &now).expect("a date");
    let short = |instant: Timestamp| {
        instant
            .to_zoned(now.time_zone().clone())
            .strftime("%Y-%m-%d %H:%M")
            .to_string()
    };
    assert_eq!(
        (
            format!("{}..{}", short(asked.range.from), short(asked.range.to)),
            asked.words.as_str(),
            asked.month,
        ),
        (
            range.to_owned(),
            words,
            whole.map(|(year, number)| month(year, number)),
        ),
        "{when:?} {day:?} at {now_text}"
    );
}

#[test]
fn a_month_is_whole_except_the_one_that_is_on_which_starts_now() {
    for (when, range, words, whole) in [
        (
            When::ThisMonth,
            "2026-12-29 09:00..2027-01-01 00:00",
            "the rest of December",
            (2026, 12),
        ),
        // A month by its name is this month when it is on now.
        (
            When::December,
            "2026-12-29 09:00..2027-01-01 00:00",
            "the rest of December",
            (2026, 12),
        ),
        (
            When::NextMonth,
            "2027-01-01 00:00..2027-02-01 00:00",
            "next month, January 2027",
            (2027, 1),
        ),
        (
            When::January,
            "2027-01-01 00:00..2027-02-01 00:00",
            "January 2027",
            (2027, 1),
        ),
        (
            When::March,
            "2027-03-01 00:00..2027-04-01 00:00",
            "March 2027",
            (2027, 3),
        ),
        (
            When::November,
            "2027-11-01 00:00..2027-12-01 00:00",
            "November 2027",
            (2027, 11),
        ),
    ] {
        check_dated(NOW, when, None, range, words, Some(whole));
    }
}

#[test]
fn a_month_of_this_year_is_named_without_the_year() {
    let january = "2027-01-15T09:00[Asia/Singapore]";
    check_dated(
        january,
        When::March,
        None,
        "2027-03-01 00:00..2027-04-01 00:00",
        "March",
        Some((2027, 3)),
    );
    check_dated(
        january,
        When::NextMonth,
        None,
        "2027-02-01 00:00..2027-03-01 00:00",
        "next month, February",
        Some((2027, 2)),
    );
}

#[test]
fn every_month_name_is_its_own_month() {
    let months = [
        When::January,
        When::February,
        When::March,
        When::April,
        When::May,
        When::June,
        When::July,
        When::August,
        When::September,
        When::October,
        When::November,
        When::December,
    ];
    let now = now("2027-01-15T09:00[Asia/Singapore]");
    for (number, when) in (1..).zip(months) {
        let asked = asked(when, None, None, &now).expect("a month");
        assert_eq!(asked.month, Some(month(2027, number)), "{when:?}");
    }
}

/// On the last day of a month its rest is that day, and it is still a month.
#[test]
fn the_months_turn_over_at_their_ends() {
    let last = "2026-12-31T23:59[Asia/Singapore]";
    check_dated(
        last,
        When::ThisMonth,
        None,
        "2026-12-31 23:59..2027-01-01 00:00",
        "the rest of December",
        Some((2026, 12)),
    );
    check_dated(
        last,
        When::NextMonth,
        None,
        "2027-01-01 00:00..2027-02-01 00:00",
        "next month, January 2027",
        Some((2027, 1)),
    );
    check_dated(
        "2027-01-31T10:00[Asia/Singapore]",
        When::NextMonth,
        None,
        "2027-02-01 00:00..2027-03-01 00:00",
        "next month, February",
        Some((2027, 2)),
    );
}

#[test]
fn a_date_is_the_next_one_with_that_day_and_month() {
    for (when, day, range, words) in [
        // M3.
        (
            When::January,
            5,
            "2027-01-05 00:00..2027-01-06 00:00",
            "Tuesday 5 January 2027",
        ),
        // Today is included, from now; yesterday's date is a year away.
        (
            When::December,
            29,
            "2026-12-29 09:00..2026-12-30 00:00",
            "Tuesday 29 December",
        ),
        (
            When::December,
            28,
            "2027-12-28 00:00..2027-12-29 00:00",
            "Tuesday 28 December 2027",
        ),
        (
            When::December,
            31,
            "2026-12-31 00:00..2027-01-01 00:00",
            "Thursday 31 December",
        ),
        (
            When::January,
            1,
            "2027-01-01 00:00..2027-01-02 00:00",
            "Friday 1 January 2027",
        ),
        // M4.
        (
            When::ThisMonth,
            29,
            "2026-12-29 09:00..2026-12-30 00:00",
            "Tuesday 29 December",
        ),
        (
            When::ThisMonth,
            31,
            "2026-12-31 00:00..2027-01-01 00:00",
            "Thursday 31 December",
        ),
        // Over this month, so next month's.
        (
            When::ThisMonth,
            20,
            "2027-01-20 00:00..2027-01-21 00:00",
            "Wednesday 20 January 2027",
        ),
        (
            When::NextMonth,
            5,
            "2027-01-05 00:00..2027-01-06 00:00",
            "Tuesday 5 January 2027",
        ),
    ] {
        check_dated(NOW, when, Some(day), range, words, None);
    }
}

#[test]
fn a_day_without_a_month_skips_the_months_that_lack_it() {
    // Day 30 on 31 January: February has none.
    check_dated(
        "2027-01-31T09:00[Asia/Singapore]",
        When::ThisMonth,
        Some(30),
        "2027-03-30 00:00..2027-03-31 00:00",
        "Tuesday 30 March",
        None,
    );
    check_dated(
        "2027-02-10T09:00[Asia/Singapore]",
        When::ThisMonth,
        Some(31),
        "2027-03-31 00:00..2027-04-01 00:00",
        "Wednesday 31 March",
        None,
    );
}

#[test]
fn a_29_february_is_the_next_one_there_is() {
    for (now_text, range, words) in [
        (
            NOW,
            "2028-02-29 00:00..2028-03-01 00:00",
            "Tuesday 29 February 2028",
        ),
        (
            "2028-02-29T09:00[Asia/Singapore]",
            "2028-02-29 09:00..2028-03-01 00:00",
            "Tuesday 29 February",
        ),
        (
            "2028-03-01T09:00[Asia/Singapore]",
            "2032-02-29 00:00..2032-03-01 00:00",
            "Sunday 29 February 2032",
        ),
        // 2100 is no leap year, so here they are furthest apart.
        (
            "2096-03-01T09:00[Asia/Singapore]",
            "2104-02-29 00:00..2104-03-01 00:00",
            "Friday 29 February 2104",
        ),
    ] {
        check_dated(now_text, When::February, Some(29), range, words, None);
    }
}

#[test]
fn a_date_that_is_not_there_is_no_date() {
    let now = now(NOW);
    for (when, day) in [
        (When::February, 30),
        (When::February, 31),
        (When::April, 31),
        (When::June, 31),
        (When::September, 31),
        (When::November, 31),
        // Next month is January here; see below for the short one.
    ] {
        assert_eq!(
            asked(when, None, Some(day), &now),
            Err(NoSuchDate),
            "{when:?} {day}"
        );
    }
    let january = "2027-01-15T09:00[Asia/Singapore]".parse().expect("a time");
    for day in [29, 30, 31] {
        assert_eq!(
            asked(When::NextMonth, None, Some(day), &january),
            Err(NoSuchDate),
            "next month {day}"
        );
    }
    assert!(asked(When::NextMonth, None, Some(28), &january).is_ok());
}

#[test]
fn a_day_with_a_weekday_counts_only_when_the_two_agree() {
    // M5: the coming 8th is a Friday.
    check_dated(
        NOW,
        When::Friday,
        Some(8),
        "2027-01-08 00:00..2027-01-09 00:00",
        "Friday 8 January 2027",
        None,
    );
    // It is not a Monday, so the day is ignored.
    check_dated(
        NOW,
        When::Monday,
        Some(8),
        "2027-01-04 00:00..2027-01-05 00:00",
        "Monday 4 January",
        None,
    );
    // Today's own number.
    check_dated(
        NOW,
        When::Tuesday,
        Some(29),
        "2026-12-29 09:00..2026-12-30 00:00",
        "Tuesday 29 December",
        None,
    );
}

#[test]
fn a_day_with_any_other_time_is_ignored() {
    let now = now(NOW);
    for when in [
        When::Today,
        When::Tonight,
        When::Tomorrow,
        When::ThisWeek,
        When::NextWeek,
        When::ThisWeekend,
        When::NextWeekend,
        When::NextEvent,
    ] {
        assert_eq!(
            asked(when, None, Some(20), &now),
            asked(when, None, None, &now),
            "{when:?}"
        );
    }
}

#[test]
fn a_part_goes_with_a_date_and_not_with_a_month() {
    let now = now(NOW);
    let date = asked(When::January, Some(DayPart::Afternoon), Some(5), &now).expect("a date");
    assert_eq!(date.words, "Tuesday 5 January 2027, afternoon");
    assert_eq!(date.title, "Tuesday 5 January 2027, afternoon");
    assert_eq!(range_text(&now, date.range), "01-05 12:00..01-05 18:00");
    assert_eq!(
        asked(When::January, Some(DayPart::Afternoon), None, &now),
        asked(When::January, None, None, &now)
    );
}

#[test]
fn a_month_is_headed_by_its_name() {
    let now = now(NOW);
    for (when, title) in [
        (When::ThisMonth, "December"),
        (When::NextMonth, "January 2027"),
        (When::March, "March 2027"),
    ] {
        let asked = asked(when, None, None, &now).expect("a month");
        assert_eq!(asked.title, title);
    }
}

/// The longest heading a date can have still fits a Panel.
#[test]
fn the_longest_heading_of_a_date_fits_a_panel() {
    let asked = asked(
        When::September,
        Some(DayPart::Afternoon),
        Some(22),
        &now("2026-10-01T09:00[Asia/Singapore]"),
    )
    .expect("a date");

    assert_eq!(asked.title, "Wednesday 22 September 2027, afternoon");
    assert!(asked.title.chars().count() <= orb_protocol::MAX_CALENDAR_TITLE_CHARS);
}
