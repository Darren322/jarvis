# 07: Remember more of a long conversation

Status: ready-for-agent
Stories: US2
Blocked by: 03 and 05 live
Traces to: C10

**Why:** Darren asked on 2026-12-31 whether a long conversation is compacted, and what more exchanges would do. Today it is not: past 12 exchanges or 6 KiB the history is cut to its newest 6 or fewer, at most 3 KiB, and he is not told.

**What to build, in this order, each measured before the next:**
1. More exchanges in the same 6 KiB (about 20 instead of 12). His exchanges are short (mean 171 bytes over his last 100 turns on 2026-11-15), so the count probably cuts first.
2. A summary of what a cut drops, written by Gemma while idle and kept in front of the newest exchanges.

## Rules
- The fixed start of a request was 2,792 tokens on 2026-12-31, of the 8,192 a slot has since that day (5,120 before). Work out the budget again (fast-memory 08) before any limit moves, with a web search and recalled memories in the same request.
- A run stops after 30 s (`RUN_DEADLINE`). A history that is not in Gemma's cache must be read within that, or he gets a time-out: at 36 to 58 tokens a second that is 1,100 to 1,700 tokens. So the wait, not the window, is now what limits it.
- The summary is model text: untrusted, never saved as a memory or a fact, and erased with its conversation. What he made Jarvis forget must not stay in it.
- It changes the start of the conversation, so it is written and warmed up only while he is quiet. A prompt drops the run.
- It is used when an old conversation is continued too.

## Acceptance criteria
- [ ] Limits tested at their boundaries, and the largest request still fits the slot.
- [ ] Made-up long conversations on the Pi: what was decided early is answered right, scored with and without the summary, and nothing is made up.
- [ ] The first word after a cut, after going back to a conversation of nearly 6 KiB, and in a normal turn.

## Comments
