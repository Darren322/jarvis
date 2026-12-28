# 03: `/report`

Status: done
Stories: US2
Blocked by: 02
Assignee: unassigned
Owns: `src/features/control/{command,mod}.rs`, `src/features/control/report.rs` (new), `src/interfaces/cli/repl/mod.rs` (the one new match arm), and the tests that mirror them
Traces to: D3, D7, P2

**Answered by Darren on 2026-12-28:** yes to P2.

**What to build:** a `Command::Report`, its `parse` arm and `COMMANDS` row, and a handler that returns `Notice`s: the last answer's times and tokens, then the averages of the last 50 answered prompts with the number counted.

## Acceptance criteria
- [x] With no reports yet it says so.
- [x] An unobserved value is shown as "unknown", never 0.
- [x] `/report` never reaches the model and is listed by `/help`.
- [x] On the Pi, its figures match the journal's `Run diagnostics` and `time_to_first_audio` lines for the same answer.
- [x] `scripts/verify.sh` passes.

## Comments

- 2026-12-28: built by a Sonnet agent, reviewed and integrated. Every step of `scripts/verify.sh` passed: 843 unit tests, 460 UI tests. The Pi criterion is checked with memory-quality 05.
  - The three times start at different moments, and the output says so: first audio from the prompt, total from the model run (after the memory search), first text from the model call that wrote the answer. The ticket's first brief had first text wrong; the stored data was kept as it is.
  - A tool that takes 1 ms reads "under 0.1 s", since "0.0 s" looks like nothing was measured.
- 2026-12-29 (Claude), first audio on the 8 GB Pi: the deployed program (`e4d8e1d`) on a copy of the database, with speech going to ALSA's null device, so nothing was heard. `/report` against the printed line of the same answer: 4.0 s and 4.04 s, 2.7 s and 2.67 s, 7.3 s and 7.34 s. Total, first text and tool matched too. It was not run on the live service, whose journal has no answer since the deploy. Script: `notes/first_audio_check_2026-12-29.py`.
