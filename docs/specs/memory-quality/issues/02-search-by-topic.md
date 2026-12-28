# 02: A search looks for the topic, not the asking words

Status: ready-for-agent
Stories: US2
Blocked by: 01
Assignee: unassigned
Owns: `src/features/memory/recall.rs`, `src/features/memory/mod.rs` (`recall` only), `tests/unit/features/memory/{recall,memory}_tests.rs`
Traces to: D4

**What to build:** "Do you remember what I said about my sister?" searches for "sister". Today both halves of the search miss the answer:

- **Keywords:** `keyword_query` requires every word that is not in `STOP_WORDS`, and "remember", "said", "say", "tell" and "told" are not. The query is "remember" and "said" and "sister", which "My sister is moving to Perth in March" cannot match.
- **Meaning:** measured on 2026-12-28 against the BGE server with made-up sentences and Jarvis's query prefix (the floor is `BGE_MIN_COSINE`, 0.68):

  | Search text | What Darren said | Best old question |
  | --- | --- | --- |
  | "Do you remember what I said about my sister?" | 0.525 | 0.838 |
  | "my sister" | 0.627 | 0.748 |
  | "Where did I say I parked, do you remember?" | 0.636 | 0.818 |
  | "where I parked" | 0.763 | 0.871 |

One pure function takes the asking words out: the `SEARCH_PHRASES` and the reporting verbs around them. Both the keyword query and the embedding use what is left. If nothing is left ("Do you remember?"), search with the prompt as it is. Do not lower the floor to make a sentence pass: a keyword match already bypasses it.

## Acceptance criteria
- [ ] A table gives the topic of M1, M2, M3 and M5, of `/recall my sister`, and of a prompt with nothing left.
- [ ] With only the statement stored, M1 and M2 find it by keyword alone (the embedder unavailable).
- [ ] "What did I tell you about the car?" searches for "car".
- [ ] `scripts/verify.sh` passes.

## Comments
