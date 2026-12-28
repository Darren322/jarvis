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
- [ ] Averages at midnight, with no reports, with reports that have no first audio, and with the archive closed.
- [ ] `/report` prints what it prints today.
- [ ] On the Pi: both questions call `system_status` and get the true figure, the other Pi questions stay as short as they are, and the full model check passes.
- [ ] `scripts/verify.sh` passes.
