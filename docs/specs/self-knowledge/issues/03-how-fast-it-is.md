# 03: "How fast are you today?"

Status: done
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
- [x] On the Pi: both questions call `system_status` and get the true figure, the other Pi questions stay as short as they are, and the full model check passes.
- [x] `scripts/verify.sh` passes.

## Comments
- 2026-12-29: built by a Sonnet agent, reviewed and moved to `dev` by Claude. Decisions the ticket did not cover:
  - Answers that searched the memory are left out, because their first sound is usually the filler line. So the figures can differ from `/report`.
  - The first sound is when Jarvis starts to speak, not how long the whole answer takes.
  - The four ways of asking force a call, as "How is the Pi doing?" does.
  - The tools are registered before the archive opens, so `tools::register` takes a cell that `App::run` fills. If the archive only opens later (`/reset`), the figure stays "unavailable" until a restart.
  - No test runs `App::run`, so the check on the Pi has to show a number.
- 2026-12-29, on the Pi, the second turn replayed with other tool results (`speed_probe.py`, `speed2.py`, `speed3.py`), with Darren's facts and without:

  | The figure is | Speed questions that got it |
  | --- | --- |
  | `{"average": 7.7, "last_timed": 5.2, ...}` (as built) | 2 of 6 |
  | `time_to_answer`, one sentence, last | 5 of 6 |
  | The same, first | 6 of 6 |
  | `how_fast_you_are`, one sentence, first (chosen) | 6 of 6, and "How is the Pi doing?" stays as it was |

  With nothing measured, "unavailable" got "about 1.5 seconds" and "so you do not know it" was read out. "Tell the user it is not measured yet" got a true answer 4 of 4 times.
- 2026-12-29, on the Pi at `b27cb5f`: the scored list (`scripts/model-check/`) got 92 of 92 right, 0 not run, in 6 min 23 s. In the list nothing is spoken, so no answer is timed there; the figure itself is from the table above.
