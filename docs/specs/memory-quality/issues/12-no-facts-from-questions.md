# 12: No facts from questions

Status: ready-for-agent
Blocked by: none
Traces to: D20; R1 to R3

**What to build:** what Darren asks is never noted as a fact, also when speech-to-text wrote no "?".

## Facts
- "anything I can do in Korea" was noted as "The user can do anything in Korea." on 2026-12-30. `note_facts.txt` already says not to note questions.
- `is_only_question` in `src/features/memory/recall.rs` finds questions without a "?". It does not know openers such as "anything", "tell me", "show me". `asks_what_is_there` in `src/features/control/search_request.rs` knows some of them.
- `FactNoter::extract_next_turn` in `src/features/memory/noting.rs` sends the whole of what he said.

## Rules
- Code takes the sentences that ask, and those that command, out before the model reads the rest. With nothing left there is no model run, and the turn counts as examined.
- One place decides what a question is; recall and noting both use it. Recall's results may not change without a test that shows why.
- `note_facts.txt` stays as it is.

## Acceptance criteria
- [ ] R1 to R3, and a table of his real ways of asking (web-search 01 and 03 list several), with no model run for the pure questions.
- [ ] Statements stay whole: "When I was ten I lived in Penang", "What great news, I got the job".
- [ ] Tried on the Pi (`docs/agents/pi.md`) before it is installed.

## Comments
