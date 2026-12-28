# 03: "How fast are you today?"

Status: in-progress
Stories: US3
Blocked by: nothing (turn-reports 03 is done)
Assignee: Sonnet agent (2026-12-29)
Owns: `src/tools/system_status.rs`, `src/tools/system_status_tool.rs`, `src/tools/mod.rs` (its one line), `src/storage/turn_reports.rs`, `src/app.rs` (handing the reports over), and the tests that mirror them
Traces to: Q3

**What to build:** `system_status` also returns how fast Jarvis has been answering, from the saved turn reports: the average time to the first sound today, how many answers that covers, and the last one.

- No ninth or tenth tool, because more tools mean more wrong choices.
- "Today" is the day in the Pi's time zone. With no answers yet today it uses the last 50 and says so.
- A value that was not measured is "unavailable", never zero and never a guess.
- Few tokens: 58 of them cost a second. Seconds with one decimal.
- The description gains only what is needed for Gemma to choose this tool for "How fast are you today?" and "How long do you take to answer?".

## Acceptance criteria
- [x] Averages at midnight, with no reports, with reports that have no first audio, and with the archive closed.
- [x] `/report` prints what it prints today.
- [ ] On the Pi: both questions call `system_status` and get the true figure, the other Pi questions stay as short as they are, and the full model check passes.
- [x] `scripts/verify.sh` passes.

## Comments
- 2026-12-29: built by a Sonnet agent, reviewed and moved to `dev` by Claude. Decisions the ticket did not cover:
  - Answers that searched the memory are left out, because their first sound is usually the filler line. So the figures can differ from `/report`.
  - The first sound is when Jarvis starts to speak, not how long the whole answer takes.
  - The four ways of asking force a call, as "How is the Pi doing?" does.
  - The tools are registered before the archive opens, so `tools::register` takes a cell that `App::run` fills. If the archive only opens later (`/reset`), the figure stays "unavailable" until a restart.
  - No test runs `App::run`, so the check on the Pi has to show a number.
- 2026-12-29, on the Pi (`speed_probe.py`, the second turn, with Darren's facts and without):
  - Given `{"average": 7.7, "last_timed": 5.2, ...}`, two of the three questions got no figure ("a very respectable speed"). The figure is now one sentence, "7.7 seconds on average today (14 answers), 5.2 seconds the last time", and every answer names it.
  - Given "unavailable", Gemma made one up both times ("about 1.5 seconds"). It now reads "not measured yet, so you do not know it".
