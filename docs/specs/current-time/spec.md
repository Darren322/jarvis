# Jarvis knows the time

Status: active
Resume here: 02 (clock and Pi status questions must call a tool) and 03 (tomorrow's date) are committed and on the Pi (`97a6afe`), waiting for Darren's voice check: the time, tomorrow's day, and "How is the Pi doing?" (speech-to-text may write "pie"). 01 is done.

Written 2026-11-21 from Darren's decisions. Tickets are in `issues/`; their `Status:` lines are the progress record.

## Problem Statement

Jarvis cannot tell the time. Nothing in the system prompt gives the date or time and no tool returns it, so "what time is it?" or "what day is it?" gets an invented answer.

## User Stories

1. As Darren, I want to ask Jarvis the time, the date or the day of the week and hear the Pi's real local time, so that I can trust the answer.

## Implementation Decisions

Settled with Darren on 2026-11-21 ("okay sure ig").

| # | Decision |
| --- | --- |
| D1 | **A tool, not a note in every request.** A `current_time` tool beside `system_status`. Only time questions pay for it (a second model turn); every other request is unchanged. Not a note in the system prompt: a preamble that changes every minute empties the server's prompt cache (fast-memory 10). |
| D2 | **`jiff` reads the clock and the time zone** (`jiff = "=0.2.37"`, default features, approved by Darren). On the Pi it reads the system zone from `/etc/localtime` and the zone data from `/usr/share/zoneinfo`; nothing is bundled. std cannot give local time. |
| D3 | **Output:** one small JSON object with the local time, the weekday, the date and the time zone, shaped like `system_status`'s output. The model turns it into speech. |
| D4 | **Clock and Pi status questions must call a tool** (Darren, 2026-12-28, "lets do both"). With any fact saved Gemma invented the time, and no wording or place tried for the facts fixed it (ticket 02). Forced for whole questions only (`control::must_call_tool`), not for every prompt with "time" in it. |
| D5 | **`part: "date"` returns today and tomorrow, each labelled** (2026-12-28, ticket 03). Given only today, Gemma called it tomorrow; a separate `part` for tomorrow was not picked reliably. |

## Testing Decisions

- The formatting is a pure function of a `jiff::Zoned`, tested with fixed instants and zones; no test reads the real clock.
- The tool's registration is covered by the existing `registered_tools_match_the_allowed_list`.
- Only the Pi can show that Gemma calls the tool for spoken time questions.

## Out of Scope

Timers, alarms, reminders, other cities' time, and the calendar (roadmap 8A).
