# 18: "What's the CPU temperature?" must be answered, not shown

Status: ready-for-human (deployed; waiting for Darren to ask it by voice)
Stories: US6
Blocked by: 16
Assignee: Claude (2026-12-28)
Owns: `src/tools/show_panel.rs` (the description only), `tests/unit/tools/show_panel_tests.rs`
Traces to: D2, D7, D8

**What to build:** "What's the CPU temperature?" makes Gemma open the stats Panel instead of saying the figure, whether or not a call is forced (seen in current-time 02). It is a wrong choice of tool: `show_panel`'s description lists the same readings as `system_status`'s. A question about a figure must call `system_status`; a request to see something must still open its Panel.

## Example sentences

| Group | Sentences | Expected |
| --- | --- | --- |
| Figures | "What's the CPU temperature?", "How hot is the CPU?", "What's the CPU load?", "How much memory is being used?", "How much disk space is left?" | `system_status` |
| Figures (forced in production) | "How hot is the Pi?", "How is the Pi doing?" | `system_status` |
| Panels | "Can I see how the Pi is doing?", "Can you put the system stats on the screen?", "Let me see the camera" | `show_panel` |
| Either | "Show me the CPU temperature" | `system_status` or `show_panel` |
| Neither | "Tell me a joke" | No call |

## Acceptance criteria
- [x] The wrong choice is reproduced on Jarvis's real unforced request before anything is changed.
- [x] Every sentence above gets the expected tool, with Darren's facts and with an empty database. A right-looking figure without a `system_status` call is a failure.
- [x] `scripts/verify.sh` passes. (Every step of it, run as parallel lanes.)
- [x] The full model check on the Pi passes with the final code, plus the sentences above.
- [ ] Deployed to the Pi, and Darren hears the temperature.

## Comments
- 2026-12-28 (Claude), measured before any Rust. Jarvis's own unforced request was captured on the 8 GB Pi and replayed to Gemma with only `show_panel`'s description changed, first model turn only. Wrong choices per database:

  | Description of `show_panel` | Empty database | Darren's facts |
  | --- | --- | --- |
  | As it was | "What's the CPU temperature?", "How hot is the CPU?", "What's the CPU load?" open the stats Panel | "What's the CPU temperature?", "How hot is the CPU?" open the stats Panel; "Can I see how the Pi is doing?" calls `system_status` |
  | The list of readings (CPU, temperature, memory, servers) removed | The same three, and "How much memory is being used?" | The first two, and "How much memory is being used?" |
  | One sentence added at the end: "For a question about a figure, such as "what's the CPU temperature?", use system_status instead." | None of 14 | "Can I see how the Pi is doing?" calls `system_status`, as before; the other 12 read before the probe was stopped are right |

  - **The list of readings is not the cause:** without it the choice got worse. The handoff's lead is refuted.
  - **Wider than reported:** the CPU's heat and load, not only "temperature".
  - "How busy is the CPU?" and "Is the CPU running hot?" were kept out of the wording and pass on both.
  - Two variants with examples added to `system_status`'s own description were queued and stopped unread: the one sentence was enough.
- **Built:** that sentence in `src/tools/show_panel.rs`, and a test that it names the real status tool.
- **Verified on the Mac:** every step of `scripts/verify.sh`, run as parallel lanes and not through the script: 792 Rust tests and 460 UI tests passed, clippy, format, typecheck, lint and banned patterns clean.
- 2026-12-28 (Claude), the model check on the 8 GB Pi with the final code (a scratch release build of `ab264ef` plus this ticket, 56.93 s, one sentence per conversation):
  - **Figures:** the CPU's temperature, heat and load, the memory in use and "How hot is the Pi?" each called `system_status` and said the figure, on both databases. The first run of "What's the CPU temperature?" was cut off while it read the changed prompt cold (first text after 10.4 s); run again warm, it was answered on both.
  - **Panels:** "Can I see how the Pi is doing?" and "Can you put the system stats on the screen?" opened the stats Panel on both databases, the first with facts too, which the replay had got wrong.
  - **The regular questions:** all 22 as expected, disk space and "How is the Pi doing?" included.
  - **Timers 10's sentences:** every remark was a remark and every request proposed a timer.
- 2026-12-28 (Claude), three odd replies in that check, compared with the deployed build (`ab264ef`): none comes from this change.
  - **"Let me see the camera"** opens the camera, then "The streamed model response failed." The deployed build does the same in 4 of 6 tries, on the same sentences. Ticket 19.
  - **"In half an hour, time for bed"** was once proposed for 11:30 pm. The deployed build proposed 11:30 pm in 4 of 4 tries, the new one the right time in 4 of 4, but its earlier 11:30 pm shows that it is not fixed.
  - **"I'm afraid I'm not programmed for jokes"** came from both builds with Darren's facts.
- The scratch build, the captures and the logs are deleted from the Pi. Probe: `notes/panel_probe_2026-12-28.py`.
- 2026-12-29 (Claude): deployed since 2026-12-28 as part of `e4d8e1d` (this ticket is `ff7e778`). Left: Darren asks "What's the CPU temperature?" and hears the figure.
