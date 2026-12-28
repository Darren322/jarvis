# 02: Record each run

Status: ready-for-agent
Stories: US1
Blocked by: 01
Assignee: unassigned
Owns: `src/features/conversation/session.rs`, `src/interfaces/cli/repl/{mod,turn}.rs`, and the tests that mirror them
Traces to: D1 to D4, D6

**What to build:** `ConversationSession::respond_stream` maps the `RunReport` it already receives to storage's type and saves it with the turn. The turn's id then travels to where the speech settles (`settle_spoken`), which writes first audio. `ArchiveReceipt` has the id, but the session drops it today.

A report that cannot be saved must not cost Darren the answer or the turn; decide with 01 how that failure shows.

This crosses the streaming and speech code, so the coordinator implements it or gives it to an agent at high effort.

## Acceptance criteria
- [ ] An answered prompt, a failed run, a timeout and a reminder each leave a report of the right kind.
- [ ] First audio is saved after a spoken answer that finished, was stopped, or was interrupted by a line or a tap; it stays unobserved with speech off.
- [ ] The first word and the first audio do not wait for a report to be written.
- [ ] A saved row holds no tool arguments, tool result or reasoning.
- [ ] `scripts/verify.sh` passes, with `--repeat` for each new test of an interruption.

## Comments
