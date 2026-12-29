# 03: The `calendar` tool

Status: done
Stories: US1, US2
Blocked by: 02; the last criterion also by 01
Assignee: Sonnet agent (2026-12-29)
Owns: `src/tools/calendar/` (new), `src/tools/mod.rs`, `src/clients/google_calendar.rs`, `src/features/control/{tool_request,mod}.rs`, `src/features/conversation/session.rs`, `src/interfaces/cli/repl/mod.rs`, `src/app.rs`, `src/config/mod.rs`, `.env.example`, and the tests that mirror them or call `tools::register`
Traces to: Q3, Q4, Q5, Q6, P1, P2, P4

**What to build:** one tool that answers C1 to C6. Gemma says what was asked for, and Rust works out the dates.

## The arguments (measured, see Comments)

| Argument | Values |
| --- | --- |
| `when` (required) | `today`, `tonight`, `tomorrow`, `monday` to `sunday`, `this_weekend`, `next_weekend`, `this_week`, `next_week`, `next_event` |
| `part` | `morning` (to 12:00), `afternoon` (12:00 to 18:00), `evening` (from 18:00) |
| `about` | the main word of one named event, at most 40 characters |

## What it does

1. **Dates,** in the Pi's time zone, by a pure function of the arguments and the time now. `today` without a part starts now. A weekday is the next one, today included. `this_week` runs from now to the end of Sunday, `next_week` from Monday to Sunday. `tonight` is today from 18:00, and `this_weekend` is Saturday and Sunday, or what is left of them. `next_event` looks 60 days ahead and gives the first timed event that has not started.
2. **`about`** keeps the events whose title holds every word of it, whatever the case, without "'s" and without general words ("my", "the", "meeting", "appointment", "event", "plans"); if none is left, `about` counts as not given. If the range asked about has none, it looks 60 days ahead, and the answer says the day. The search is done on the Pi (P2): it may read up to 100 events, and at most 8 matches leave the tool (P5).
3. **What Gemma reads** is short, because 58 tokens cost a second: what was asked in words ("Friday 2 January, afternoon"), at most 3 events as lines ("2:00 pm to 3:00 pm: Dentist", with the day when the range is longer than one), how many there are, and what to say. Whole-day events read "all day". An event without a title is "busy".
4. **The screen:** two events or more are also shown as a list Panel, up to 8, with the Catalog parts that `build_panel` uses. Gemma is told that the list is on the screen only if it is.
5. **The place** is given only with `about` (C6), and Gemma is told to say it only if asked where.
6. **Titles are untrusted (Q5):** one line each, control characters removed, and marked as data.
7. **Failures (Q6)** tell Gemma what to say: "I can't reach your calendar", or "Calendar needs signing in again". One call waits at most 12 seconds in all.
8. **Without a login file** the tool is not registered, so the request stays as it is today. With a file that cannot be used, Jarvis starts, prints a warning, and the tool answers that it needs signing in again.
9. **No memory (P4):** a turn whose run called `calendar` is archived as `ArchiveOnly`.
10. **Forced calls:** Gemma answers "I do not have access to your personal calendar" to questions about a named event. `must_call_tool` also covers calendar questions, only when the tool is registered, and never for a prompt that asks for a memory search (M3, "Did I tell you when my dentist appointment is?").

## Acceptance criteria
- [x] The dates: a table over every `when` and `part`, at midnight, on a Sunday, over a month's end and over a change of clock.
- [x] C1 to C6 through the tool with a fake Google server, plus no events, whole-day events, more than 8, and a title that reads like an order.
- [x] A table of the forced questions, with near misses that are not forced ("I have a meeting at three, wish me luck", "Set a timer for my meeting", M3).
- [x] An answer that used the tool is archived and makes no memory and no fact.
- [x] With no login file, the tools and the whole request are byte for byte what they are today.
- [x] `scripts/verify.sh` passes.
- [x] On the Pi, with a fake calendar: C1 to C6 with Darren's facts and with an empty database, and the full model check with the ninth tool.
- [x] Darren asks C1 to C6 about his real calendar.

## Comments

- 2026-12-29 (Claude), before any Rust: two shapes of the arguments, on Jarvis's real request with a ninth tool added, first model turn only, no forced calls (`notes/calendar_tool_probe_2026-12-29.py`).

  | `when` is | Darren's facts, 19 sentences | Empty database, C1 to C6 |
  | --- | --- | --- |
  | One of a fixed list, with `part` apart | 14 | 5 |
  | The user's own words | 8 | 4 |

  With the fixed list C1 to C5 are right on both databases. C6 gets no call. "Set a timer for 10 minutes" also got none here, but Jarvis forces that one.
- 2026-12-29 (Claude), the same with the call forced (`tool_choice: required`), 13 calendar sentences on Darren's facts and C1 to C6 on an empty database. A forced call is not held to the schema: for "Anything on tonight?" and "What's on this weekend?" Gemma wrote `tonight` and `this_weekend`, which were not on the list, so both are values now.

  | Description | Darren's facts | Empty database |
  | --- | --- | --- |
  | The first one (used) | 10 of 13 | 6 of 6 |
  | With more said about `next_event` and "tonight" | 9 of 13 | 6 of 6 |

  C1 to C6 are right on both. C6 comes as `about: "dentist", when: "today"`, so the 60-day look ahead in point 2 is what answers it. Still wrong: "What time is my flight?", "Do I have a haircut this week?" and "When do I see the doctor?" leave out `about`, so Jarvis answers with the day or the next event in place of the one asked for.
- 2026-12-29: built by a Sonnet agent, reviewed and moved to `dev` by Claude. All checks pass on the combined code. Known gaps:
  - Gemma is told that the list is on the screen when the panel service takes it, also with no screen attached. `build_panel` does the same.
  - A `when` that is not on the list, such as `yesterday`, fails the run. Forced questions about the past, a month or a year are left out for that reason.
  - "Where is my next meeting?" gets no place, because it names no event.
  - "When do I see the doctor?" and "When is the dentist?" are not forced.
  - A follow-up that Gemma answers from the conversation, without the tool, is saved like any other turn (P4 covers only turns that used the tool).
- 2026-12-29: checked on the Pi with a fake calendar and made-up events (C1 to C10 with Darren's facts, C1 to C7 without). The right call every time, no memory saved, an order hidden in a title was ignored, and "I have a meeting at three, wish me luck" called nothing. "Where is my dentist appointment?" left out the place; of five wordings, "If the user asks where, answer with the place." was right in 5 of 5. The full model check with nine tools: 22 of 22 called the right tool.
- 2026-12-29: **review before going live (Opus): NO GO.** What goes to Google and where the login can end up are fine: only the login, `primary` and two times are sent, `about` never leaves the Pi, and nothing prints a secret. To fix first:
  1. "Found none" although the event is there: "flights" did not find "Flight to KL", and "free for lunch on Friday" did not mention the meeting at noon.
  2. With four events or more, Gemma read only three and could not know about the fourth.
  3. Questions about January, a date or next weekend were forced, though the tool cannot read them.
  4. No reason was printed when Google refused.
  5. Chat markers and direction characters in titles were kept.
  6. Events that Darren declined counted as real. Darren agreed to leave them out (P6).
- 2026-12-29: the six points are fixed (Sonnet agent, reviewed and moved to `dev` by Claude; point 6 by Claude). Not yet measured on the Pi.
  - Titles match in the singular and the plural. A name that is not found comes with what the range does hold ("The user is not free during these").
  - The first three events are still the only ones with a title. The times of up to five more follow as "Also busy: ...".
  - A `when` outside the list, such as `last_week`, is answered with "I can only look at today, the coming days, this week and next week." and no longer fails the run. Dates, months by name and last week are not forced: Gemma could pick a listed day and speak about the wrong one.
  - A failed read prints its reason, never a token, an address or an event.
  - Newly forced: "Am I free?", "What have I got on?", and "When is the dentist?" with its like.
  - "Where is my next meeting?" now gets the place, when there is one. This is wider than the first text of Q3, which named only an event asked for by name.
- 2026-12-29: on the Pi, "What's on next weekend?" was answered with the coming weekend, because `when` had no value for it. Added `next_weekend`: the weekend after the coming one, and the answer names its dates.
- Left for later, from the same review:
  - Events marked "free" in Google Calendar count as busy.
  - All-day events could show on the wrong day if the Google calendar's time zone is not the Pi's.
- 2026-12-29, on the Pi at `b27cb5f`: the scored list (`scripts/model-check/`) got 92 of 92 right, 0 not run, in 6 min 23 s. Its calendar questions ran on an empty database. With Darren's facts, 16 of 16 were right (C1 to C6, next weekend, flights, lunch on Friday, a refused date, the next meeting's place), on `caaea1d`.

- 2026-12-29: Darren asked Jarvis about his real calendar: "ok calendar and cc work".
