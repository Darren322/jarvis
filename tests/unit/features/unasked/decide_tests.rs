use jiff::{civil::date, tz::TimeZone};
use orb_protocol::{BuiltPanel, PanelPart};

use super::super::Topic;
use super::*;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;

/// Eight hours ahead of UTC, so a choice by UTC would be wrong.
fn zone() -> TimeZone {
    TimeZone::fixed(jiff::tz::offset(8))
}

/// A local time on one day, in unix milliseconds.
fn at(hour: i8, minute: i8) -> i64 {
    date(2027, 1, 4)
        .at(hour, minute, 0, 0)
        .to_zoned(zone())
        .expect("a real time")
        .timestamp()
        .as_millisecond()
}

fn panel() -> BuiltPanel {
    BuiltPanel::new(
        "Coming up".to_owned(),
        vec![PanelPart::List {
            title: "2:00 PM".to_owned(),
            items: vec!["Dentist".to_owned()],
        }],
    )
    .expect("within the limits")
}

fn saying(key: &str, urgency: Urgency, from: i64, until: i64) -> Saying {
    Saying {
        key: SayingKey(key.to_owned()),
        line: format!("Line of {key}."),
        panel: Some(panel()),
        urgency,
        from_unix_ms: from,
        until_unix_ms: until,
    }
}

fn published(sayings: Vec<Saying>) -> Sayings {
    Sayings::from([(Topic::Events, sayings)])
}

/// The key of what is told at `now`, and whether it is said aloud.
fn told_at(sayings: &Sayings, told: &Told, now: i64) -> Option<(String, bool)> {
    choose(sayings, told, now, &zone()).map(|telling| match telling {
        Telling::Say(saying) => (saying.key.0, true),
        Telling::Show { key, .. } => (key.0, false),
    })
}

fn said(key: &str) -> Option<(String, bool)> {
    Some((key.to_owned(), true))
}

fn shown(key: &str) -> Option<(String, bool)> {
    Some((key.to_owned(), false))
}

#[test]
fn from_midnight_to_eight_a_thing_is_only_shown() {
    let day = published(vec![saying("a", Urgency::Near, at(0, 0) - HOUR, at(23, 0))]);
    let cases = [
        (at(0, 0) - 1, said("a")),
        (at(0, 0), shown("a")),
        (at(8, 0) - 1, shown("a")),
        (at(8, 0), said("a")),
    ];
    for (now, expected) in cases {
        assert_eq!(told_at(&day, &Told::default(), now), expected, "{now}");
    }
}

#[test]
fn a_thing_matters_from_its_start_until_just_before_its_end() {
    let one = published(vec![saying("a", Urgency::Near, at(13, 30), at(14, 0))]);
    let cases = [
        (at(13, 30) - 1, None),
        (at(13, 30), said("a")),
        (at(14, 0) - 1, said("a")),
        (at(14, 0), None),
    ];
    for (now, expected) in cases {
        assert_eq!(told_at(&one, &Told::default(), now), expected, "{now}");
    }
}

#[test]
fn ten_minutes_lie_between_two_sentences_unless_one_is_near() {
    let mut told = Told::default();
    told.add(SayingKey("before".to_owned()), ToldHow::Said, at(12, 0));
    let wait = published(vec![saying("a", Urgency::CanWait, at(9, 0), at(20, 0))]);
    let near = published(vec![saying("a", Urgency::Near, at(9, 0), at(20, 0))]);

    assert_eq!(told_at(&wait, &told, at(12, 10) - 1), None);
    assert_eq!(told_at(&wait, &told, at(12, 10)), said("a"));
    assert_eq!(told_at(&near, &told, at(12, 0)), said("a"));
    // The clock was set back: the sentence of "later" does not silence him.
    assert_eq!(told_at(&wait, &told, at(12, 0) - 1), said("a"));
}

#[test]
fn a_thing_only_shown_is_said_later_and_a_said_one_is_neither() {
    let day = published(vec![saying("a", Urgency::Near, at(7, 45), at(8, 15))]);
    let mut told = Told::default();
    told.add(SayingKey("a".to_owned()), ToldHow::Shown, at(7, 45));
    assert_eq!(told_at(&day, &told, at(7, 50)), None);
    assert_eq!(told_at(&day, &told, at(8, 0)), said("a"));

    told.add(SayingKey("a".to_owned()), ToldHow::Said, at(8, 0));
    assert_eq!(told_at(&day, &told, at(7, 50)), None);
    assert_eq!(told_at(&day, &told, at(8, 1)), None);
}

#[test]
fn a_near_thing_goes_first_and_then_the_one_that_ends_first() {
    let all = vec![
        saying("late", Urgency::CanWait, at(9, 0), at(20, 0)),
        saying("early", Urgency::CanWait, at(9, 0), at(12, 0)),
        saying("near", Urgency::Near, at(9, 0), at(21, 0)),
    ];
    let mut told = Told::default();
    assert_eq!(
        told_at(&published(all.clone()), &told, at(10, 0)),
        said("near")
    );
    told.add(SayingKey("near".to_owned()), ToldHow::Said, at(9, 0));
    assert_eq!(told_at(&published(all), &told, at(10, 0)), said("early"));
}

#[test]
fn at_night_the_panel_stays_until_the_thing_is_over_and_nothing_shows_without_one() {
    let mut without = saying("a", Urgency::Near, at(7, 0), at(7, 30));
    without.panel = None;
    let with = saying("b", Urgency::Near, at(7, 0), at(7, 30));
    let night = published(vec![without, with]);
    assert_eq!(
        choose(&night, &Told::default(), at(7, 10), &zone()),
        Some(Telling::Show {
            key: SayingKey("b".to_owned()),
            line: "Line of b.".to_owned(),
            panel: panel(),
            stays: Duration::from_secs(20 * 60),
        })
    );
}

#[test]
fn a_panel_of_the_night_stays_30_minutes_at_most() {
    let cases = [
        (30 * MINUTE, 30 * 60),
        (30 * MINUTE + 1, 30 * 60),
        (i64::MAX, 30 * 60),
    ];
    for (left_ms, stays_secs) in cases {
        let now = at(1, 0);
        let lasting = saying("a", Urgency::CanWait, now, now.saturating_add(left_ms));
        let telling = choose(&published(vec![lasting]), &Told::default(), now, &zone());
        let Some(Telling::Show { stays, .. }) = telling else {
            panic!("shown: {telling:?}");
        };
        assert_eq!(stays, Duration::from_secs(stays_secs), "{left_ms}");
    }
}
