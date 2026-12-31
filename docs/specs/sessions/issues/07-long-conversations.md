# 07: Remember more of a long conversation

Status: in-progress (1 is live since 2026-12-31 20:26, `a61ccc2`; 2 is not started)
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

2026-12-31 (Claude), part 1:
- **Built.** 20 exchanges instead of 12, cut back to 10 instead of 6, in the same 6 KiB. A turn may rest on 40 sources instead of 32, so `MAX_SOURCES_TO_LOOK_BACK` stays 18. The largest request does not grow: the byte limits are as they were.
- **Pi, real Gemma, one made-up conversation of 24 messages, 6 s apart.** Asked twice each for a name given at the start and a budget: with 12 the name was lost both times and the budget came from a look back; with 20 all four were right. First words together 56 s with 12, 53 s with 20.
- **The slow answers in it** (7 to 11 s, both versions) came after a noted fact: fast-memory 11, now built.
- **Going back to a conversation of nearly 6 KiB** (`64eaed3`): a question right after "continue" is answered after 24 s, 5 s later after 20 s. No time-out.
- **Not measured:** anything by voice.
