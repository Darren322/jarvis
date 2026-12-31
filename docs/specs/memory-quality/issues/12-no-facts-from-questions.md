# 12: No facts from questions

Status: done (live since 2026-12-31, `8a33302`; going back: `~/jarvis-a1cc55a.bak`)
Assignee: Claude (coordinator)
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
- [x] R1 to R3, and a table of his real ways of asking (web-search 01 and 03 list several), with no model run for the pure questions.
- [x] Statements stay whole: "When I was ten I lived in Penang", "What great news, I got the job".
- [x] Tried on the Pi (`docs/agents/pi.md`) before it is installed.

## Comments

- 2026-12-31: `src/features/memory/question.rs` holds what a question is. A search keeps its rule (`is_only_question`, its table of cases unchanged); noting uses the wider `stated`. On the Pi the live program still noted "The user can do anything in Korea."; this one does not, and lost no fact (the score is in 14).
- A sentence stays, for the model to judge, whenever it could state something, as a dropped one is lost for good: "I can't eat nuts, what can I order in Korea?", "Can you remember that I'm allergic to nuts?", "did my sister call".
- A question stays when the statement after it points back: "Do you know Mia? She's my sister."
- A bare "Hi Jarvis" costs no model run any more.
- The wrong fact about Korea that was noted on 2026-12-30 is not removed from his database by this.
