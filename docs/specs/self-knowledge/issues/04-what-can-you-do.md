# 04: "What can you do?"

Status: in-progress
Stories: US1
Blocked by: nothing
Assignee: Sonnet agent (2026-12-29)
Owns: `src/features/control/` (a new command and its answer), the command's arm in `src/interfaces/cli/repl/mod.rs`, and the tests that mirror them. Not `tool_request.rs`
Traces to: Q4

**What to build:** "What can you do?" is answered at once and without the model, as "show me the stats" is (jarvis-ui 15): two spoken sentences, and the full list on the screen.

- The phrases are recognised strictly: the whole sentence must match ("what can you do", "what can you help me with", "what are you able to do", with "Jarvis", "hey", "please" and the like around it). "What can you do about the noise?" goes to the model.
- The list holds only what is switched on: the calendar and push-to-talk only when they are configured.
- At most 8 lines, in the words of someone who has never seen the code, each with an example to say.
- The text is in one table, so a new ability is one row.

## Acceptance criteria
- [x] Every phrase, and near misses that go to the model.
- [x] The list with and without the calendar, within the Panel's limits.
- [x] It is spoken when speech is on, printed always, and works without a screen.
- [x] `scripts/verify.sh` passes.

## Comments
- 2026-12-29: built by a Sonnet agent, reviewed and moved to `dev` by Claude. Not yet tried by voice.
  - The example for forgetting names its fact ("forget jazz"). A guest who reads out "forget that" would delete whatever the last answer was about.
  - The camera and the Pi's health share a row, because a Panel's list has at most 8.
  - "The full list is on the screen" is also said when no screen is attached, as with every Panel. 02 fixes that for all of them.
