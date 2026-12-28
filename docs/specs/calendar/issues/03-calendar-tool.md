# 03: The `calendar` tool

Status: needs-triage
Stories: US1
Blocked by: 02; its Pi check also by 01
Assignee: unassigned
Owns: `src/tools/calendar.rs` (new), `src/tools/mod.rs`, `src/features/control/tool_request.rs`, `src/features/conversation/session.rs`, `src/app.rs`, and the tests that mirror them
Traces to: Q3, Q4, Q5, Q6, P1, P2, P4

**What to build:** one tool that answers C1 to C6. The model names what was asked (a day or range, a part of the day, or words from a title) and the tool works out the dates, because Gemma cannot be trusted with them.

The arguments are not settled. Measure two shapes on the Pi with the example sentences first, as timers 04 and jarvis-ui 18 did, on Jarvis's real request.

## Acceptance criteria
- [ ] C1 to C6 get the right events, with Darren's facts and with an empty database.
- [ ] The full model check passes: a ninth tool must not change which tool other sentences get.
- [ ] A place is given only when asked for. A title that reads like an order is only read out.
- [ ] An answer that used the tool is archived and makes no memory and no fact.
- [ ] With no login file the tool is not offered, and Jarvis says it cannot see a calendar.
- [ ] `scripts/verify.sh` passes.
