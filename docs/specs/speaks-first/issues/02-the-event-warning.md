# 02: Read the calendar by itself, and warn of an event

Status: ready-for-human (live since 2026-12-30 01:06, `fbb818f`; Darren hears a warning)
Stories: US1
Blocked by: 01 (only for the wiring)
Assignee: Claude (Sonnet agent)
Owns: src/features/event_warnings/**, tests/unit/features/event_warnings/**
Traces to: S2, S3, S5, S8, P1, P2, P5, P9

**What to build:** a producer for `Topic::Events`. Every 10 minutes it reads today's and tomorrow's events and publishes one `Saying` for each start time.

## Rules
- `from` is 30 minutes before the start, `until` is the start, the urgency is `Near`. Events already begun and all-day events give nothing.
- The key is `event:<start in unix ms>`: events that start together are one warning, and a moved event is told again at its new time. No title, place or id is in the key.
- The line has only the time: "You have something at two, sir." On the full hour the hour is a word (12:00 is "noon", 0:00 is "midnight"); otherwise it is digits: "You have something at 2:15 pm, sir." A few fixed variants, picked by the start time, so that the same event always gives the same line.
- The Panel holds each event of that start: the title and "2:00 PM". Titles are untrusted and cut to the Panel's limits; no title is "Something without a title". It never fails for a title it cannot show.
- A read that fails keeps the last list and says nothing aloud (P9). One warning is printed when reading starts to fail, not one per try.
- Nothing is stored. A dropped read has no effect.

## Acceptance criteria
- [x] P1 gives the line, the Panel, and `from` at 13:30.
- [x] An event moved from 14:00 to 15:00 replaces its warning (P2).
- [x] Two events at 14:00 give one warning with both titles on the Panel.
- [x] An all-day event and one that has begun give nothing.
- [x] A failed read keeps the last list, and prints one warning until a read works again.
- [x] The next read comes 10 minutes after the last ended.

## Comments

- 2026-12-29 (coordinator): an agent built it; reviewed, wired in `src/app.rs` and joined to 01, uncommitted. Its copy of the calendar's `one_line` was replaced by the original. Three wordings: "You have something at two, sir.", "At one you have something, sir.", "Something is coming up at three, sir.".
  - An event added less than 10 minutes before its start may begin before the next read sees it.
  - Not proven here: a real read from Google, and the Pi's time zone.
