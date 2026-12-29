# 07: The calendar always opens, and a week is a ring of days

Status: done, but for one measurement: CPU while the ring turns (Darren, 2026-12-29: "the ui works well")
Stories: US2
Blocked by: 04
Assignee: Claude (Rust: Sonnet agent, screen: Opus agent)
Owns: Rust: `crates/orb-protocol/`, `src/tools/calendar/screen.rs`, `src/tools/calendar/mod.rs`, `src/features/panel/`, `src/interfaces/orb/` and the tests that mirror them. Screen: `ui/`
Traces to: Q3, Q5, C1, C2, C4, C5, jarvis-ui D2, D8, D11

Darren, 2026-12-29: "it doesnt open any calendar on screen?" (the week was empty), then "i think ur fix w the calendar sounds good", then "integrate the new UI with the calendar". The new UI is the ring of days in `notes/orb-face-prototype/` on the Mac.

**What to build:** a question about a day, a part of one, a week or a weekend always opens the calendar. Several days are a ring that turns under a finger. One day, the next event and a search by name stay the list of 04.

## The message

`{"type":"show_calendar","view":"ring","title":"This week","days":[{"label":"Today","events":[...]},{"label":"Tomorrow","events":[]}],"has_more":false}`

| Field | Change from 04 |
| --- | --- |
| `view` | New and required: `"list"` or `"ring"`. Rust decides, the UI never guesses |
| `days[].events` | May be empty: nothing is planned that day |
| `days` | Still 1 to 8 |
| Events in all | A list has at most 8, as before. A ring has at most 16, because an event over several days is on each of them |

The screen says `{"type":"panel_touched"}` when a Panel is touched or used by key. Jarvis then starts the 30 seconds again.

## Decisions
- **What opens:** every range without a name, also with one event or none. The next event and a search by name keep 04's rule (2 events or more).
- **Ring or list:** a range without a name that covers more than one day is a ring. Everything else is a list.
- **A ring has every day of the range,** in order. A day without events says "Nothing planned". An event over several days is on each day it covers, with that day's part of the time.
- **Never "Nothing planned" about a day that was not read.** The tool reads the first 8 events. When there are more, the ring ends at the day of the last event read, and `has_more` is set. With no event read and more to come, nothing opens. The same holds when 16 rows are reached.
- **What Gemma reads about the calendar does not change.** "The list is on the screen." is still added only when 2 events or more are shown. The next question does change: after an empty or one-event answer a Panel is now open, so the prompt says so. That needs the model check on the Pi.
- "Next" is marked once, on the day the event starts.

## Acceptance criteria
- [x] The rules above are tested at their limits in Rust, and the UI refuses a message over them.
- [x] The Rust and the UI fixtures of the message agree.
- [x] The texts the model reads in `calendar_tests.rs` are the same as before.
- [x] A touch starts the 30 seconds again; the camera still has no time limit.
- [x] The ring turns by finger, by its two buttons, by a tap on a day beside the front one and by the arrow keys. It stops on a day. Reduced motion turns it without the swing.
- [x] Readable at 800 x 480, with and without timers: a week with events, an empty week, a weekend, 8 events on one day, the longest texts (screenshots).
- [x] The Orb looks at the finger while it turns the ring, and a hard spin makes it dizzy.
- [x] `scripts/verify.sh` passes.
- [x] The model check on the Pi loses no question. (98 of 98 on 2026-12-29)
- [ ] On the Pi: CPU while the ring turns, against D11.
- [x] Darren has seen it on the real screen.

## Comments
- 2026-12-29: both halves are joined to `dev`, uncommitted. In the main checkout every step of `scripts/verify.sh` passes (1049 Rust unit tests, 647 UI tests), run in two halves at the same time. The screen and the Rust half have not yet talked to each other in a running program: that and the last three criteria are for the Pi. `sources.test.ts` now lets `ring/stage.ts` ask for display frames; another test checks that none is pending once the ring stands (D11). Scrolling a full day is our own code, because a finger on the Pi arrives as a mouse press.
