# 08: "Give me my summary" at any time

Status: in-review (live since 2026-12-30 20:15, uncommitted, schema 14; Darren tries it)
Stories: US2
Blocked by: None (03 is live)
Assignee: Claude
Owns: src/features/morning_summary/**, src/features/control/command.rs, src/interfaces/cli/repl/mod.rs, their tests
Traces to: S3, S5, S9, P9, P12

**What to build:** the summary of 03 also comes when Darren asks for it. Offered in the handoff of 2026-12-30, and he said yes the same day.

## Rules
- "Give me my summary", its fixed variants and `/summary` give the greeting, what is left today, the cards that wait, and the Panel, all as in 03. No model run and no request to Google.
- It can be asked for as often as he likes and at any hour, also before 4:00.
- Asking neither uses up the summary at the first tap or call of the day nor delays anything Jarvis says by himself.
- A question gets an honest answer: where the first tap leaves out what could not be read, here he says so.
- "Give me a summary" and "summarize that" are about something else, and go to the model.

## Acceptance criteria
- [x] Asked twice, it is said twice, and the next first tap still brings its own.
- [x] Asked at 1:00, it is given.
- [x] No calendar read today, and an unreadable board, are each said.
- [x] The variants are recognized, and requests for another summary go to the model.
- [x] No model request is made, and the Panel opens.

## Comments

- 2026-12-30 (Claude): built on the Mac, uncommitted, not on the Pi. `scripts/verify.sh` passed. The events are the last ones read by the event warnings, so they can be some minutes old. Not proven here: how speech-to-text writes the request, and the real voice.
