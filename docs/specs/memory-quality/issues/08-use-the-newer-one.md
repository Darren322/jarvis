# 08: When two memories disagree, say the newer one

Status: in-progress (Darren, 2026-12-29: "yes to all qns")
Stories: US2
Blocked by: 07
Assignee: unassigned
Owns: to be set when it starts
Traces to: D6

**The problem:** 07 finds the newer statement, but Gemma still says both ("level 2 and level 4"). It also denies some of what a search found: "I have not saved that information" with the wifi password in front of it.

**Measured on 2026-12-29** on the 8 GB Pi, with Jarvis's real recall request and 8 made-up questions, one run each (`notes/newer_label_probe_2026-12-29.py`):

| Change | Right |
| --- | --- |
| Today | 3 of 8 |
| A readable date, or a note on the older one | 3 |
| Newest first, or a note on the newer one, or on both | 4 |
| A short note after the question, three wordings | 6 each |

**Proposed:** a short note after the question whenever a search found something, as `REMARK_NOTE` does for remarks. It keeps the cached prompt. It is not a full fix: with every wording, "Where did I say I parked?" got the older place.

## Acceptance criteria
- [ ] At least 6 of the 8 questions are right in Jarvis itself, and M1 to M5 still pass.
- [ ] The full model check passes, since this changes what the model sees.
- [ ] `scripts/verify.sh` passes.
