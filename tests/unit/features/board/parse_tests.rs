use orb_protocol::BoardCheck;

use super::*;

fn check(text: &str, met: bool) -> BoardCheck {
    BoardCheck {
        text: text.to_owned(),
        met,
    }
}

const A_TICKET: &str = "\
# 04: The `Calendar` Panel

Status: ready-for-human (Darren sees it on the real screen, after the deploy)
Stories: US2

**What to build:** a Panel made for **events**, in place of the list.
At a glance: which day.

A second paragraph.

## Acceptance criteria
- [x] Every limit is tested.
- [ ] Darren has seen it on
  the real screen.
- [X] It opens over the camera.

## Comments
- [ ] a box in a comment is no criterion
";

#[test]
fn a_ticket_gives_its_status_note_title_goal_and_checks() {
    assert_eq!(
        ticket(A_TICKET).expect("a readable ticket"),
        Ticket {
            status: TicketStatus::ReadyForHuman,
            note: Some("Darren sees it on the real screen, after the deploy".to_owned()),
            title: Some("The Calendar Panel".to_owned()),
            goal: Some(
                "a Panel made for events, in place of the list. At a glance: which day.".to_owned()
            ),
            checks: vec![
                check("Every limit is tested.", true),
                check("Darren has seen it on the real screen.", false),
                check("It opens over the camera.", true),
            ],
        }
    );
}

fn with_status(line: &str) -> Result<Ticket, TicketError> {
    ticket(&format!("# 01: T\n\n{line}\nStories: US1\n"))
}

#[test]
fn every_status_is_read_with_the_note_in_brackets_after_it() {
    use TicketStatus as S;
    let cases = [
        ("Status: needs-triage", S::NeedsTriage, None),
        ("Status: needs-info", S::NeedsInfo, None),
        ("Status: ready-for-agent", S::ReadyForAgent, None),
        ("Status: ready-for-human", S::ReadyForHuman, None),
        ("Status: in-progress", S::InProgress, None),
        ("Status: claimed", S::InProgress, None),
        ("Status: resolved", S::Done, None),
        ("Status: in-review", S::InReview, None),
        ("Status: done", S::Done, None),
        ("Status: wontfix", S::Wontfix, None),
        ("Status:   done  ", S::Done, None),
        ("Status: done (with 08)", S::Done, Some("with 08")),
        ("Status: done(with 08)", S::Done, Some("with 08")),
        (
            "Status: ready-for-human (Darren asks C1 (and C2), then C3)",
            S::ReadyForHuman,
            Some("Darren asks C1 (and C2), then C3"),
        ),
        (
            "Status: needs-info (not closed",
            S::NeedsInfo,
            Some("not closed"),
        ),
        ("Status: done, deployed on Friday", S::Done, None),
        ("Status: done; see the comments (08)", S::Done, None),
        ("Status: done ()", S::Done, None),
    ];
    for (line, status, note) in cases {
        let ticket = with_status(line).expect(line);
        assert_eq!(ticket.status, status, "{line}");
        assert_eq!(ticket.note.as_deref(), note, "{line}");
    }
}

#[test]
fn a_ticket_without_a_known_status_is_refused() {
    let cases = [
        ("", TicketError::NoStatus),
        ("status: done", TicketError::NoStatus),
        ("Status:", TicketError::UnknownStatus(String::new())),
        (
            "Status: parked",
            TicketError::UnknownStatus("parked".to_owned()),
        ),
        (
            "Status: Done",
            TicketError::UnknownStatus("Done".to_owned()),
        ),
        (
            "Status: done-ish",
            TicketError::UnknownStatus("done-ish".to_owned()),
        ),
    ];
    for (line, error) in cases {
        assert_eq!(with_status(line), Err(error), "{line:?}");
    }
    // Only the lines above the first section are the header.
    assert_eq!(
        ticket("# 01: T\n\n## Comments\nStatus: done\n"),
        Err(TicketError::NoStatus)
    );
}

#[test]
fn a_ticket_with_nothing_but_a_status_has_no_title_goal_or_checks() {
    assert_eq!(
        ticket("Status: done\n"),
        Ok(Ticket {
            status: TicketStatus::Done,
            note: None,
            title: None,
            goal: None,
            checks: vec![],
        })
    );
}

#[test]
fn the_goal_is_the_first_paragraph_of_what_to_build() {
    let cases = [
        ("**What to build:** one\ntwo\n\nthree", Some("one two")),
        ("**What to build:**\n\none\ntwo\n\nthree", Some("one two")),
        // A list instead of a paragraph gives its first item.
        ("**What to build:**\n- one\n  more\n- two", Some("one more")),
        ("**What to build:**\n1. one\n2. two", Some("one")),
        ("**What to build:** one:\n- two", Some("one:")),
        ("**What to build:** one\n## The message\ntwo", Some("one")),
        ("**What to build:** one\n```\ncode\n```", Some("one")),
        ("**What to build:**\n\n## The message\ntwo", None),
        ("**What to do:** something else", None),
        ("", None),
    ];
    for (body, goal) in cases {
        let ticket = ticket(&format!("# 01: T\n\nStatus: done\n\n{body}\n")).expect(body);
        assert_eq!(ticket.goal.as_deref(), goal, "{body:?}");
    }
}

#[test]
fn checks_are_read_from_their_own_section_with_the_lines_that_belong_to_them() {
    let body = "\
- [ ] not a criterion: no section yet

## Acceptance criteria

Some words about them.
- [ ] one
continued without an indent
  - a point under it

  not part of it
- [x] two
  - [ ] a box under it counts too

- a plain point is none
### On the Pi
- [ ] three

## Comments
- [x] not a criterion
";
    let ticket = ticket(&format!("Status: done\n\n{body}")).expect("readable");
    assert_eq!(
        ticket.checks,
        [
            check("one continued without an indent a point under it", false),
            check("two", true),
            check("a box under it counts too", false),
            check("three", false),
        ]
    );
}

#[test]
fn a_spec_gives_its_title_whether_it_is_parked_and_its_problem() {
    let text = "\
# Touching the Panels

Status: parked
Resume here: later.

## Problem Statement

Roadmap step 10. \"Able to **interact**\".
Today a tap only wakes it.

A second paragraph.
";
    assert_eq!(
        spec(text),
        Spec {
            title: Some("Touching the Panels".to_owned()),
            is_parked: true,
            problem: Some(
                "Roadmap step 10. \"Able to interact\". Today a tap only wakes it.".to_owned()
            ),
        }
    );
    let cases = [
        ("Status: active", false),
        ("Status: closed", false),
        ("Status: done", false),
        ("Status: parked (until May)", true),
        ("no status at all", false),
    ];
    for (line, is_parked) in cases {
        let spec = spec(&format!("{line}\n"));
        assert_eq!(spec.is_parked, is_parked, "{line}");
        assert_eq!((spec.title, spec.problem), (None, None), "{line}");
    }
}
