# 19: Opening the camera must not end in "The streamed model response failed"

Status: done
Stories: US6
Blocked by: None
Assignee: unassigned
Owns: `src/tools/show_panel.rs` (the camera's tool result), `tests/unit/tools/show_panel_tests.rs`

**Seen on 2026-12-28** on the deployed build (`ab264ef`), in the model check on the 8 GB Pi. `show_panel` succeeds and the camera opens, then the second model turn returns no text and Jarvis reports a failed run.

| Sentence | Darren's facts | Empty database |
| --- | --- | --- |
| "Let me see the camera" | answered | failed |
| "Show me what the camera sees" | failed | failed |
| "Can I see the camera?" | answered | failed |

"Show the camera", "bring up the camera" and "show me the camera" never reach the model, so they are not affected.

**Known:** the second turn was seen with one output token and no first text ("Let me see the camera", empty database). `validate_content` in `src/features/assistant/policy.rs` refuses a turn with no text. The stats Panel's reply did not fail in the same check.

**Not known:** why Gemma says nothing. Lead to measure first: the camera's tool result ends in "You cannot see its picture."

## Comments

- 2026-12-28: **cause measured and fixed.** After the camera's tool result Gemma's first token was the end of its turn (one completion token, finish `stop`), so there was no text and `validate_content` refused the run. The tool result now ends "Tell the user it is open."
  - Replaying the second turn on the Pi with only that sentence changed: the old text gave no reply in 8 of 22 requests, the new one in 0 of 22 (11 sentences, each with Darren's facts and with an empty database, once each at temperature 0).
  - Dropping "You cannot see its picture." or moving it to the front was not enough: 2 and 3 of 6 replies were still empty.
  - End to end with a scratch build on the 8 GB Pi: 5 sentences on both databases, all answered. `scripts/verify.sh` passed.
  - Not fixed here: with Darren's facts "Open the camera please" got "I can certainly open the camera for you" and no tool call. That is the skipped-call problem in AGENTS "Current work", in the first turn, which this change does not touch.
  - Scripts: `notes/camera_probe_2026-12-28.py`, `notes/camera_replay2_2026-12-28.py`, `notes/camera_check_2026-12-28.sh`.
