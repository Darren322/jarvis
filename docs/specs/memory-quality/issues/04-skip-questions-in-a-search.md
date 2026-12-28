# 04: A search skips questions

Status: done
Stories: US2
Blocked by: 02, 03
Assignee: unassigned
Owns: `src/features/memory/recall.rs`, `tests/unit/features/memory/{recall,memory}_tests.rs`
Traces to: P2, P3

**Answered by Darren on 2026-12-28:** yes to P2 and P3.

**What to build:** `select_context` passes over a memory of Darren's words that is only a question, and one whose words equal the current prompt's. Imported documents are never skipped. One pure function decides "only a question": every sentence ends in "?", or the text opens with a question word and has no other sentence (typed prompts often have no "?").

Each index returns at most `SEARCH_LIMIT` (20) candidates before this filter. If questions fill them, raise the limit or filter in SQL; measure first.

## Acceptance criteria
- [x] A table covers: a plain question, a question typed without "?", a statement, a statement followed by a question (kept), and "Did you know my sister moved to Perth?" with its outcome written down.
- [x] A skipped memory does not use up one of the 2 places or any of the 1,024 bytes.
- [x] An imported document made of questions is still found.
- [x] `scripts/verify.sh` passes.

## Comments

- 2026-12-28: built by a Sonnet agent, reviewed and integrated. Every step of `scripts/verify.sh` passed on top of turn-reports 01.
  - `is_only_question` and `has_same_words` apply to Darren's words only. Where an opening could be a question or a statement ("When I was in Tokyo I lost my wallet"), it is kept.
  - "Did you know my sister moved to Perth?" is skipped: one sentence that ends in "?". Accepted loss, as is "My sister moved to Perth, right?".
  - Still wrongly skipped: "What's annoying is my bike got stolen", "Had I known ...", and a run-on with no punctuation that opens with a question.
  - `SEARCH_LIMIT` stays 20. Measured on a copy of Darren's database (429 conversations, 155 of them questions) with 15 topics: the first statement was never lower than 10th in either index (`notes/migration_check_2026-12-28.py`).
