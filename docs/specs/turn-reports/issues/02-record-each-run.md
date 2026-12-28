# 02: Record each run

Status: done
Stories: US1
Blocked by: 01
Assignee: unassigned
Owns: `src/features/conversation/session.rs`, `src/interfaces/cli/repl/{mod,turn}.rs`, and the tests that mirror them
Traces to: D1 to D4, D6

**What to build:** `ConversationSession::respond_stream` maps the `RunReport` it already receives to storage's type and saves it with the turn. The turn's id then travels to where the speech settles (`settle_spoken`), which writes first audio. `ArchiveReceipt` has the id, but the session drops it today.

A report that cannot be saved must not cost Darren the answer or the turn; decide with 01 how that failure shows.

This crosses the streaming and speech code, so the coordinator implements it or gives it to an agent at high effort.

## Acceptance criteria
- [x] An answered prompt, a failed run, a timeout and a reminder each leave a report of the right kind.
- [x] First audio is saved after a spoken answer that finished, was stopped, or was interrupted by a line or a tap; it stays unobserved with speech off.
- [x] The first word and the first audio do not wait for a report to be written.
- [x] A saved row holds no tool arguments, tool result or reasoning.
- [x] `scripts/verify.sh` passes, with `--repeat` for each new test of an interruption.

## Comments

- 2026-12-28: built by a Sonnet agent, reviewed and integrated. Every step of `scripts/verify.sh` passed: 815 unit tests, 460 UI tests. The first-audio, dropped-answer and timeout tests passed 20 of 20 runs each.
  - First audio is written after the speech has settled, by one path for prompts and reminders. A failed write is a warning and changes nothing else.
  - The two times do not start together: first audio counts from the accepted prompt, the total from the start of the model run, after the memory search and the facts read. On a run that searches, first audio is usually the filler line.
  - llama.cpp's cached tokens are taken as given: usage that arrives without them is saved as 0.
