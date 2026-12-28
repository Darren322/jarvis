# 02: A clock or Pi status question must call a tool

Status: done
Stories: US1
Blocked by: 01
Assignee: Claude (2026-12-28)
Owns: `src/features/control/tool_request.rs` (new), `src/features/control/{mod,timer,fact_match}.rs`, `src/interfaces/cli/repl/mod.rs` (the `ToolUse` choice only), `src/features/assistant/mod.rs` (the `ToolUse::Required` doc comment only), `tests/unit/features/control/{tool_request,timer}_tests.rs`
Traces to: D1, D4

**What to build:** with any fact saved, Gemma answers "What time is it?" with an invented time and never calls `current_time`. Run clear questions about the Pi's clock, and general questions about how the Pi is doing, with `ToolUse::Required`, as prompts about timers already are.

## Acceptance criteria
- [x] One predicate, `control::must_call_tool`, covers timers, the clock and the Pi's status; the REPL asks only it.
- [x] Prompts that only mention time stay unforced: "It's time to go to bed", "What time is it in Tokyo?", "What time does the sun set?", "Tell me a joke".
- [x] `scripts/verify.sh` passes.
- [x] The model check on the Pi passes with Darren's facts and with an empty database.
- [x] Deployed to the Pi, and Darren hears the right time.

## Comments
- 2026-12-28 (Claude), measured before choosing. Jarvis's own request (captured on the Pi from a copy of Darren's database) was replayed to Gemma with one thing changed, looking at the first model turn only:

  | Variant | "What time is it?" | "What day is it today?" | "What's the date?" | "How is the Pi doing?" |
  | --- | --- | --- | --- | --- |
  | As it was | invented | invented | `current_time` | no call |
  | No facts | `current_time` | `current_time` | no call | `system_status` |
  | A shorter facts header | invented | invented | invented | no call |
  | An assistant reply after the facts | invented | no call | no call | no call |
  | The facts inside the system prompt | no call | invented | invented | `system_status` |
  | Tool choice `required` | `current_time` | `current_time` | `current_time` | `system_status` |

  With `required`, `part` was right each time. It also made "It's time to go to bed" propose a timer and "Tell me a joke" open a panel, so the rule matches whole questions at the end of a sentence, never the word "time".
- 2026-12-28 (Claude): Darren chose forcing for both clock and Pi status questions ("lets do both"). Questions about disk space, RAM and uptime called `system_status` unforced, so they are not in the rule.
- 2026-12-28 (Claude), the model check on the 8 GB Pi (a scratch build, one sentence per conversation):
  - **With Darren's facts:** "What time is it?" (2:51 PM, right), "What day is it today?" and "What's the date?" called `current_time`; "How is the Pi doing?" and "How much disk space is left?" called `system_status`; "Set a timer for 2 minutes" called `set_timer`; "What timers do I have?" called `list_timers`. "Tell me a joke" called nothing, as it should.
  - **Empty database:** the time, the day, the Pi's status and the 2-minute timer each called the right tool.
  - **Changed after it:** "What day is it tomorrow?" called `current_time` but answered "Monday", today's weekday. "Tomorrow" was taken out of the rule, so that question is left to the model as before. The final code was not run on the Pi again; the only difference is that word.
  - **Not fixed:** "What day is it tomorrow?" has no reliable answer (the tool returns only today). "It's time to go to bed" still says "I have set a timer" with no call, as "Time to sleep" already did, facts or not. "What's the CPU temperature?" opens the stats panel instead of saying the figure, forced or not.
  - **To check at deploy:** "What's the date and time?" (forced, never run on the Pi), and "How is the Pi doing?" by voice, since speech-to-text may write "pie".
  - `scripts/verify.sh` passed. Not deployed; waiting for Darren.
- 2026-12-28 (Claude): committed as `0a1270d` and deployed to the 8 GB Pi at Darren's OK ("yes commit and redeploy"): `97a6afe` sent as a git bundle, release build 53.2 s, `jarvis.service` restarted at 15:14:37, active with no restarts. The full check on the deployed binary passed: 22 of 22, with "What's the date and time?" now covered. Waiting for Darren's voice check.
- 2026-12-28 (Claude): Darren, asked to check it by voice on the Pi: "ok it works". Done.
