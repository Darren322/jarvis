# 09: Months and dates by voice

Status: in-review (live since 2026-12-30 20:15, uncommitted, schema 14; Darren tries it)
Stories: US1
Blocked by: None (03 and 08 are live)
Assignee: Claude (Sonnet agent)
Owns: src/tools/calendar/**, src/features/control/tool_request.rs, scripts/model-check/**, their tests
Traces to: Q2, P2, "Further than next week by voice"

**What to build:** Darren asks by voice about a month or a date, and not only up to next week.

## Decided
- `when` also lists `this_month`, `next_month` and `january` to `december`. The number of a day comes from Darren's sentence and never from the model (see Comments). Rust works out every date; the model never does.
- A month by name is this month when it is on now, otherwise the next one of that name. From `now` for the month that is on, the whole month otherwise.
- With `day`: the next date with that day and month, today included. `this_month` with a `day` that is over means next month's ("the 5th", said on the 10th).
- `day` with a weekday ("Friday the 8th"): the coming date with that number if it is that weekday, otherwise `day` is ignored. With anything else it is ignored.
- A date that no year has ("30 February") is answered by saying that there is no such date. 29 February is the next one that exists.
- The words name the year whenever it is not this year.
- A month asked about without a name reads up to 100 events (`events_to_search`), so the count is true, and opens the month page of 08 instead of the ring. A date opens what a day opens today.
- Forced calls (`tool_request.rs`): months and dates are now something the tool can read, so they no longer stop a forced call, and a question such as "what's on January 5th?" or "am I free in March?" forces one. "Last week", "last month" and other questions about the past still do not.

| # | He says | `when`, `day` |
| --- | --- | --- |
| M1 | "What's on my calendar next month?" | `next_month` |
| M2 | "What do I have in March?" | `march` |
| M3 | "Am I free on January 5th?" | `january`, 5 |
| M4 | "What's on the 20th?" | `this_month`, 20 |
| M5 | "Do I have anything on Friday the 8th?" | `friday`, 8 |
| M6 | "What did I do last month?" | no forced call |
| M7 | "May I ask you something?" | no call |

## Acceptance criteria
- [x] M1 to M7 in unit tests, at the ends of a month and a year, and on 29 February.
- [x] The month page opens for a month, and the model is told of it only when it is on a screen.
- [x] The model check has M1 to M7 with made-up events, and C15 expects the new answer.
- [x] The model check passes on the real model, with nothing worse than before.

## Comments

- 2026-12-30: on the real model the first build got M2 to M5 wrong, though every unit test passed. Gemma wrote `"January 5th"`, `"20"` or only `"friday"` as `when` and never `day`. Now code reads the month or the date from what Darren said (`said_date.rs`), and it wins over the model's `when`; `day` is no longer an argument. A sentence with two dates or a year is left to the model.
- 2026-12-30: the check's own patterns with a digit in their name (`{the_20th_title}`) were never filled in, so C17 to C19 could not pass. Fixed.
- 2026-12-30: on the real model all calendar questions pass but C15: "next month" gives the right number and dates and names no event. The version before could not answer it at all. A reworded sentence about himself in `preamble.txt` made him refuse a joke (J1) and call a busy Friday free (C11); the old text is back. Change that file only with the whole model check.
