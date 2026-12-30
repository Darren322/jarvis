# 03: The morning summary

Status: ready-for-human (live since 2026-12-30 01:06, `fbb818f`, at any hour since `2179945`; Darren hears the summary)
Stories: US2
Blocked by: None (01 and 02 are joined in the working tree)
Assignee: Claude (Sonnet agent)
Owns: src/features/morning_summary/**, src/features/event_warnings/**, src/features/unasked/**, src/features/mod.rs, src/interfaces/cli/repl/mod.rs, src/app.rs, their tests
Traces to: S3, S5, S9, P4, P9

**What to build:** at the first tap or call of the day Jarvis says a summary of the day, and then listens as the tap asked.

## Rules
- Once a day, also after a restart: it is recorded as said, with the key `summary:<date>`, before it is spoken. A day is a local day.
- Two sentences at most. First how many events are left today and when the first is: "Good morning, sir. You have two things today, the first at ten." Then what waits for him on the board: "Three cards wait for you." With neither: "Good morning, sir. Nothing is planned today."
- No title aloud (S3). An all-day event is counted and has no time. The Panel lists the day's events with their times, as far as the Panel's limits go.
- The events are the last list that 02 read; the summary makes no request of its own. If no read has worked today, it says nothing of events and does not claim that the day is free (P9).
- It counts as an unasked sentence for the ten minutes of 01, but does not wait for them itself.
- The listening that follows starts after the sentence has ended. Input typed meanwhile is not lost. A tap at any other time works as today.
- Fixed wording from code, no model run (S5).

## Acceptance criteria
- [x] P4: at 8:40 with two events, the summary, and then listening.
- [x] 3:59 gives none; 4:00, 12:20 and 23:59 do (until 2026-12-30: 8:00 to noon).
- [x] A second tap the same day, and one after a restart, give none; the next day does.
- [x] No events, one event, only all-day events, events already over, and no read today each give the right words.
- [x] With speech off it is only shown, and the tap still listens.

## Comments

- 2026-12-30 (coordinator): an agent built it; reviewed and joined, uncommitted. The tests ran 20 times, and 15 rules broken one at a time were each caught. Choices to hear and judge:
  - The Panel lists what is left of today, so it matches the count; none when nothing is left.
  - "Nothing is planned today" is also said when the day's events are over.
  - A tap that interrupts an answer counts as the first tap; a tap during the summary is dropped; a tap before the first calendar read uses up the day's summary without events.
  - The board gets 500 ms. If it takes longer, that day's cards are left out with a warning.
  - Not proven here: the wiring with a real Google read, the 500 ms on the Pi, and that the voice has ended before the microphone opens.
- 2026-12-30: Darren's first tap came at 12:20 and brought no summary, as built. He then chose "first tap/first speak no matter what time". From noon on the greeting is "Good afternoon" or, from 18:00, "Good evening", and it tells what is left. Before 4:00 there is none (Claude's choice).
