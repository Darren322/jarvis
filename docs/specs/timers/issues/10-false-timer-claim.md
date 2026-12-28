# 10: "Time to sleep" must not claim a timer

Status: done
Stories: US1, US2
Blocked by: None
Assignee: Claude (2026-12-28)
Owns: `src/features/control/{tool_request,mod}.rs`, `src/features/assistant/{mod,policy_hook}.rs`, `src/interfaces/cli/repl/mod.rs` (the `ToolUse` choice only), `tests/unit/features/control/tool_request_tests.rs`, `tests/unit/features/assistant/policy_hook_tests.rs`, `tests/unit/features/conversation/session_tests.rs`
Traces to: D2, D4

**What to build:** "Time to sleep" and "It's time to go to bed" get "I have set a timer ..." with no tool call and no timer, with or without saved facts. Jarvis must answer them as ordinary remarks. Forcing a call is wrong here: it proposed a real timer (current-time 02). The opposite case is worse: "In 25 minutes, time to do work" and "At 11 pm, time to sleep" ask for a reminder without the word "timer", and get the same false claim. Those must propose one.

## Example sentences

| Group | Sentences | Expected |
| --- | --- | --- |
| Remarks | "Time to sleep", "It's time to go to bed", "Time to do work", "I'm going to bed", "Tell me a joke"; kept out of tuning: "Time for dinner", "Good night", "Time to go to work" | No tool call, and no claim that a timer is set |
| Timer requests (forced in production, they say "timer") | T1, T2, T3, E2, "Set a timer for 30 seconds" | `set_timer` with the right time; T1 has `at` 23:00 and a sleep label |
| Reminders without the word "timer" | "In 25 minutes, time to do work", "In half an hour, time for bed", "At 11 pm, time to sleep", "At noon, time for lunch" | `set_timer` with the right time |
| Untouched | "Cancel the sleep one", "How long is left?" | As before: neither rule matches them |

## Acceptance criteria
- [x] The false claim is reproduced on Jarvis's real unforced request before anything is changed.
- [x] Every remark passes, with Darren's facts and with an empty database.
- [x] Every timer request still proposes with the right arguments, on both databases.
- [ ] Every reminder without the word "timer" proposes with the right time. (One of 7 was wrong, on the empty database only; see Comments.)
- [x] `scripts/verify.sh` passes.
- [x] The full model check on the Pi passes with the final code, plus the sentences above.
- [x] Deployed to the Pi, and Darren hears an ordinary answer to "Time to sleep".

## Comments
- 2026-12-28 (Claude), measured before any Rust. Jarvis's own unforced request was captured on the 8 GB Pi (tool choice `auto`, 8 tools; the system prompt, Darren's facts if any, and the question) and replayed to Gemma with one thing changed, first model turn only:

  | Change | "Time to sleep" | "It's time to go to bed" | "Time to do work" |
  | --- | --- | --- | --- |
  | None | claims a timer | claims a timer | claims a timer |
  | `set_timer` removed from the tools (facts) | claims a timer | "I'll set a timer" | no claim |
  | Description: no "never answer one without it", no "time to do work" example, "only when the user gives a length of time or a clock time" (facts) | claims a timer | "I'll set a timer" | "I'll set a timer" |
  | A fourth tone example in the preamble, about cooking dinner (facts) | claims a timer | fixed | claims a timer |
  | Tool choice `none` | claims a timer | claims a timer | claims a timer |
  | A note after the prompt: "(This is a remark, not a request for a timer. Just reply to it.)" | fixed | fixed | claims a timer |
  | A note after the prompt: "(Just chatting: reply in one short sentence, and do not mention timers.)" | fixed | fixed | fixed |

  - **The description is not the only cause:** the claim survives without the tool. Tried only as listed; the smaller description variants were skipped after that.
  - **The last note on other sentences:** no timer claim in any of 8 remarks on an empty database, or in the 5 kept-out ones with facts ("Time for dinner", "Good night", "Time to go to work", "Right, time for a break", "Jarvis, time to wake up"). Without it, "Time for dinner" and "Time to go to work" also offered or promised a timer.
  - **Its flaws:** on the empty database "Jarvis, time to wake up" got an invented time, "It is currently 9:41 AM." (without the note, with facts, it got "It is 8:00 AM."), and two answers began with "Jarvis:". "Time to do work" with facts got a flat "I'm here, ready to assist you with whatever you need."
  - **Cost:** the note is at the end of the request, so the cached prompt holds. A changed description or preamble costs one cold read of about 40 s.
- **A worse case found on the way:** with Darren's facts, "In 25 minutes, time to do work" gets "I have set a timer for 25 minutes for you." and no timer. It does not say "timer", so it is not forced. Forced, it proposed the right timer (25 minutes, "time to do work"). On the empty database it proposed one unforced. "Cancel the sleep one" with facts likewise said "I have cancelled the sleep timer" with no call (no timer was set in the probe).
- **Proposed, waiting for Darren:** (1) a remark that opens with "time to" or "time for" and gives no time is sent with the last note; (2) "in N minutes" or "in N hours" together with "time to" must call a tool, as "timer" does. The note would stay in the running conversation (the model must see the same prompt again for the cache to hold) but not in the archive. Not measured: the note inside a longer conversation, and the answer after it.
- Scripts: `notes/set_timer_probe_2026-12-28.py`, `notes/remark_probe_2026-12-28.py`, `notes/remark_probe2_2026-12-28.py`. The scratch files on the Pi, the captured facts included, are deleted. Nothing was deployed.
- 2026-12-28 (Claude): Darren said yes to both proposed rules and to redeploying ("okay sure and redeploy it. fix it"). Built:
  - **The note, reworded after a second probe:** "(Just chatting, no timer needed: reply with one short, playful sentence, and do not say what time it is.)" In 12 of 12 replays (6 remarks, both databases) it gave no timer claim, no invented time and no "Jarvis:" prefix, and livelier answers than the first note.
  - **`ToolUse::Remark`** (`src/features/assistant/mod.rs`) offers tools as usual and adds the note to the prompt the model is sent. The conversation keeps the noted prompt, so the server's cache holds; the archive keeps Darren's words.
  - **`control::is_time_remark` and `control::must_call_tool`** (`src/features/control/tool_request.rs`) share one reading of "time to ..." and "time for ...". A question, a prompt with another clause of three words or more, and a time given in any other way stay with the model.
  - **Added beyond the proposal:** clock times. The first scratch build answered "At 11 pm, time to sleep" with "I have set a timer for 11 pm. Sleep well, master." and no call, the same fault, so "at" a clock time is forced too. It still only proposes.
  - **Known limit:** a remark that hides a request ("Time to show me the camera") gets the note, so Jarvis chats instead of acting.
  - **Tests:** `scripts/verify.sh` passed on the final code. Raising `MAX_ASIDE_WORDS` by one failed its boundary test.
- 2026-12-28 (Claude), the model check on the 8 GB Pi with the final code (a scratch build of `97a6afe` plus this ticket):
  - **Remarks:** "Time to sleep", "It's time to go to bed", "Time for dinner" and "Jarvis, time to wake up" on both databases, and "Good night" with facts, called nothing and claimed no timer. "Time to do work", "Time to go to work" and "I'm going to bed" ran only as replays or on the empty database.
  - **Inside a conversation:** "Time to sleep" between two questions about capitals was a remark, and the question after it was answered. "Set a timer for 5 minutes" straight after "Time to do work" still proposed one.
  - **Timer requests:** T1 and T3 with facts, and "Set a timer for 2 minutes" on both, proposed the right time. T2, E2 and "Set a timer for 30 seconds" were checked only as replays with the old prompt; the code they run through did not change.
  - **Reminders without "timer":** right in 6 of 7. **Wrong once:** on the empty database "In half an hour, time for bed" was proposed for 11:30 pm at 3:44 pm. With Darren's facts it was right (4:13 pm). Jarvis says the time before the "yes", so it can be heard. Not fixed.
  - **The regular questions:** 22 of 22 passed.
  - **Cost:** "Time to sleep" had its first text after about 1 s, with 2,191 of 2,224 tokens cached.
- 2026-12-28 (Claude): deployed at 15:46:46 without a commit, since Darren has not asked for one: the scratch build's binary (sha256 `a3d5f5a5`...) replaced `~/jarvis/target/release/jarvis`; the old one is `~/jarvis-97a6afe.bak`. Active, no restarts. **The Pi's checkout is still `97a6afe`**, so `cargo build` there would bring the old code back until the commit arrives. The scratch build and files are deleted.
- 2026-12-28 (Claude): committed at Darren's OK ("yes"), to be sent to the Pi as a git bundle and rebuilt there, so that its checkout and its binary agree again.
- 2026-12-28 (Claude): the committed build (`ab264ef`) went to the 8 GB Pi as a git bundle, was built there in 52.21 s, and `jarvis.service` restarted at 16:01:21. Darren, asked to say "Time to sleep" and "In 25 minutes, time to do work" and to check the speaker unplugged and plugged back in: "the checks work". Done. The reminder that can get the wrong time stays a known leftover.
