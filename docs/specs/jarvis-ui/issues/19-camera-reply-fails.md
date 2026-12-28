# 19: Opening the camera must not end in "The streamed model response failed"

Status: needs-triage
Stories: US6
Blocked by: None
Assignee: unassigned
Owns: to be set once the cause is measured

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
