# 17: No facts from requests

Status: in-progress
Stories: US as 12
Blocked by: 12, 14
Traces to: D20, D23

**Why:** on 2026-12-31, on the Pi with a made-up conversation, "Name a simple dessert" was noted as "The user wants to name a simple dessert." Such a fact takes a place in the list, and each new fact makes the next answer slow (fast-memory 11). The list of request words of 12 does not hold every verb.

## Rules
- When nothing in Darren's words is of himself (no "I", "me", "my", "we", "us", "our" and the like), the model is not asked and nothing is noted. What it costs: "Allergic to nuts", said without the "I", is not noted by itself. "Remember that ..." is not touched.
- A fact that only says what the user wants, asks for or needs is kept only with "I" or "we" in his words, or a sentence that opens with "my" or "our": not from "Name a gift for my mum".
- Every other fact is as before.

## Acceptance criteria
- [x] A table of requests and wishes through the production noting.
- [ ] The score of 14 with twelve more sentences, before and after, on the real Gemma.

## Comments
