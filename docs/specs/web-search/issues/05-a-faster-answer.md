# 05: A faster answer from the web

Status: needs-triage
Blocked by: none
Traces to: W6

**Problem:** an answer from the web starts 6 to 7 s after the question, on the Pi, and about 3 s later in his ears (first sound after 10 s on 2026-12-30). The search takes 0.3 to 0.5 s. Reading some 240 new tokens takes most of the rest.

## Ideas, not measured
- He says one short line at once ("Let me look, sir"), as a memory search does.
- 3 results of 120 characters in place of 4 of 160.
- Where code already decided to search, search before the first model turn, and save that turn.

## Comments
