# 04: A search skips questions

Status: ready-for-agent
Stories: US2
Blocked by: 02, 03
Assignee: unassigned
Owns: `src/features/memory/recall.rs`, `tests/unit/features/memory/{recall,memory}_tests.rs`
Traces to: P2, P3

**Answered by Darren on 2026-12-28:** yes to P2 and P3.

**What to build:** `select_context` passes over a memory of Darren's words that is only a question, and one whose words equal the current prompt's. Imported documents are never skipped. One pure function decides "only a question": every sentence ends in "?", or the text opens with a question word and has no other sentence (typed prompts often have no "?").

Each index returns at most `SEARCH_LIMIT` (20) candidates before this filter. If questions fill them, raise the limit or filter in SQL; measure first.

## Acceptance criteria
- [ ] A table covers: a plain question, a question typed without "?", a statement, a statement followed by a question (kept), and "Did you know my sister moved to Perth?" with its outcome written down.
- [ ] A skipped memory does not use up one of the 2 places or any of the 1,024 bytes.
- [ ] An imported document made of questions is still found.
- [ ] `scripts/verify.sh` passes.

## Comments
