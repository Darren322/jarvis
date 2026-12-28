# 03: `/report`

Status: ready-for-agent
Stories: US2
Blocked by: 02
Assignee: unassigned
Owns: `src/features/control/{command,mod}.rs`, `src/features/control/report.rs` (new), `src/interfaces/cli/repl/mod.rs` (the one new match arm), and the tests that mirror them
Traces to: D3, D7, P2

**Answered by Darren on 2026-12-28:** yes to P2.

**What to build:** a `Command::Report`, its `parse` arm and `COMMANDS` row, and a handler that returns `Notice`s: the last answer's times and tokens, then the averages of the last 50 answered prompts with the number counted.

## Acceptance criteria
- [ ] With no reports yet it says so.
- [ ] An unobserved value is shown as "unknown", never 0.
- [ ] `/report` never reaches the model and is listed by `/help`.
- [ ] On the Pi, its figures match the journal's `Run diagnostics` and `time_to_first_audio` lines for the same answer.
- [ ] `scripts/verify.sh` passes.

## Comments
