# 08: A month on the screen

Status: ready-for-human (live on the 8 GB Pi since 2026-12-29 19:49, `63d415e`; Darren sees it on the real screen)
Stories: US2
Blocked by: work-board 03 (both change the protocol, the panel loop and the menu's queue)
Assignee: unassigned
Owns: Rust: `crates/orb-protocol/`, `src/tools/calendar/`, `src/clients/google_calendar.rs`, `src/features/panel/`, `src/features/control/`, `src/interfaces/orb/` and the tests that mirror them. Screen: `ui/` except `ui/src/orb/` and `ui/tests/orb/`
Traces to: "A month on the screen", Q2, Q3, Q4, Q5, Q6, P5, jarvis-ui D11

Darren, 2026-12-29: "why is the calendar only showing the next 7 days, cant i see whole month then see next month etc like normal calendar?"

**What to build:** the Calendar button opens the whole month as a grid. A swipe or an arrow goes to another month, a tap on a day lists its events, and the ring of the coming week is one tap away.

## The messages

```text
{"type":"show_month","month":"2026-12","title":"December 2026","previous":"2026-11","next":"2027-01","blanks":1,"known_days":31,"days":[{"label":"Tuesday 1 December","today":false,"total":0,"events":[]},{"label":"Wednesday 2 December","today":false,"total":1,"events":[{"time":"2:00 PM to 3:00 PM","title":"Dentist","next":false}]}, ... ]}
{"type":"month_refused","month":"2027-01","reason":"I can't reach your calendar."}
{"type":"open_month","month":"2027-01"}
{"type":"open_panel","panel":"calendar"}
{"type":"open_panel","panel":"calendar_week"}
```

- `month`, `previous`, `next`: `YYYY-MM`. `previous` or `next` is left out at the end of what can be opened, and its arrow is then off. The UI does no date arithmetic: it sends back the text it was given.
- `blanks`: the empty places before the 1st, 0 to 6. A week begins on Monday, as "this week" does.
- `days`: every day of the month, 28 to 31. `total` counts the events on that day, `events` holds at most 8 of them. An event over several days is on each of them.
- `known_days`: how many days, from the 1st, were read in full. A later day is shown as not read, never as free.
- `open_panel` with `calendar` now opens this month, and `calendar_week` opens the ring of 07.

## Rules

- A month is read when it is opened, with one request that names only its first and last moment (Q2). Nothing is kept on the Pi, and the UI forgets a month when it leaves it (Q4).
- At most 100 events are read, as P5 does for a search. When there are more, `known_days` ends at the day before the last event read.
- No places and no guests: titles and times only (Q3, P3). Titles are untrusted text (Q5).
- The months that can be opened: 12 back and 24 ahead of today's. A request for another one is ignored.
- Months use the menu's queue: a later tap drops the month that is still being read, so two quick swipes end on the last one.
- A month that comes after the calendar was closed, or after another Panel took its place, opens nothing. The first one, from the menu, opens the Panel as today.
- When reading fails, the month on the screen stays and the reason is shown for some seconds. When the first one fails, Jarvis says why, as today.
- By voice nothing changes: months stay out of the tool, and what Gemma reads stays the same.

## On the screen

- 7 columns and up to 6 rows at 800 x 480, also with timers beside it. Each day is a target of at least 44 px where the room allows it; the row of the arrows is not smaller.
- Today is marked by more than colour. A day with events has dots, at most 3.
- A swipe sideways follows the finger and turns the page; one that is too short springs back. While the next month is being read, its name shows at once with an empty grid, so a tap never seems lost.
- A tap on a day opens its list over the grid, with a way back. More than 8 events: say how many are not shown.
- One button leads to the week's ring, and the ring gets one back to the month.
- Keys: arrows move over the days, Enter opens one, Page Up and Page Down change the month, Escape goes back.
- Reduced motion turns the page without the slide.

## Acceptance criteria
- [x] The messages decode and encode exactly on both sides, and every limit is tested at its edge.
- [x] February in a leap year, a month that begins on a Monday and one that begins on a Sunday, 100 and 101 events, an event over the turn of the month, and one that ends at midnight are each tested.
- [x] One request per opened month, with only that month's dates in it.
- [x] Two quick swipes, closing while a month is read, no internet, and a request out of range each end as the rules say.
- [x] The texts the model reads in `calendar_tests.rs` are the same as before.
- [x] Drag, tap and swipe are told apart by tests that use mouse events as the Pi sends them.
- [x] Screenshots at 800 x 480, with and without timers: a full month, 6 rows, an empty month, a day's list, a refusal, the way to the ring and back.
- [x] `scripts/verify.sh` passes.
- [ ] Darren has seen it on the real screen.

## Comments
- 2026-12-29: written while work-board 03 and 04 are built. Claude's own choices, easy to change: a week begins on Monday, 12 months back and 24 ahead, and up to 100 events read per month. The last one is wider than Q3's 8 events, because a whole month cannot be shown with 8.
- 2026-12-29, built by a Sonnet agent (Jarvis) and an Opus agent (screen), reviewed and joined by the coordinator. The coordinator ran the real program with the built screen against a pretend Google: this month, the next, more than 100 events, two quick turns, a swipe, no internet, closed while reading, the week and back, a day. Live since that evening: this month opens on the real screen with the real calendar; other months are not tried there.
- Two quick turns the same way also read the month between them, because only Jarvis can name the one after. A turn waits 13 s; after that the old month is back.
- The swipe works on the grid only. The reason of a refusal covers the lowest rows for 6 s.
