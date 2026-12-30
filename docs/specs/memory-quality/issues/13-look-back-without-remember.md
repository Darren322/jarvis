# 13: Look back without the word "remember"

Status: needs-triage
Blocked by: a short grilling with Darren
Traces to: D20; R5

**Problem:** `RecallMode::for_prompt` searches old conversations only for certain words. "Which ramen place was it?" searches nothing.

## What is known
- Searching for every prompt is what fast-memory took out: weak matches made answers worse, and changed text early in the request costs seconds of reading (about 58 tokens a second).
- The search itself is quick next to that. So: search always, and use what it finds only when the match is strong.
- W4 of web-search: a run that searches memory never searches the web. That has to be decided per match, not per prompt.

## To settle with him
- What is worse: a missed memory, or a wrong one brought up?
- Does he say that he looked back ("You told me on Monday ...")?

## Comments
