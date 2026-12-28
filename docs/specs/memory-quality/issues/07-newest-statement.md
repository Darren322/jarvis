# 07: A search keeps a place for the newest statement

Status: done (deployed together with 08)
Stories: US2
Blocked by: 04, 06
Assignee: Sonnet agent, reviewed by Claude (2026-12-29)
Owns: `src/features/memory/{recall,mod}.rs`, `tests/unit/features/memory/{recall,memory}_tests.rs`
Traces to: D6

**What to build:** the best match keeps the first of the two places, as today. The second goes to the newest of the other memories that match every keyword of the topic. When there is none, it goes to the next best match, as today.

1. `select_context` is told which candidates the keyword search found. Once the first document is accepted, the waiting candidates are ordered: keyword matches first, newest `source_created_at_unix_ms` first, then the rest in fused order. Equal times keep the fused order.
2. "The first document" is the first one accepted. A question, a repeat, an excluded source or a text that is too long does not count.
3. The rule is the same for a search of Jarvis's replies.
4. `SEARCH_LIMIT` goes from 20 to 50, the most the storage layer allows. The newest statement may rank low: 13 of the 16 memories that hold "sister" are questions, which are dropped only after the search.

No new threshold, type or SQL.

## Acceptance criteria
- [x] M1 passes on a copy of Darren's data: the Perth statement is recalled and said.
- [x] M2 to M5 still pass there.
- [x] An older best match is still recalled when two newer keyword matches exist.
- [x] A newer match by meaning alone does not take the place of a keyword match.
- [ ] When two statements contradict each other ("I parked on level 2", then "level 4"), the answer uses the newer one. **Not met; moved to 08.** Both are found, but Gemma names both.
- [x] `scripts/verify.sh` passes.

## Comments

- 2026-12-29 (Claude), before any Rust: 21 made-up topics with 3 to 6 statements each, scored by the real embedding server, counting how often the wanted statement is among the two recalled. Script: `notes/newest_probe_2026-12-29.py`.

  | Rule | Right |
  | --- | --- |
  | Today | 17 of 21 |
  | Newest first | 14 |
  | Newest keyword match first | 18 |
  | Newest among those within a similarity margin (0.02 to 0.15) | 16 to 19 |
  | Best match, then the newest within a margin (0.04 to 0.2) | 18 to 20 |
  | Best match, then the newest keyword match | 21 |

  The rule was chosen after seeing 14 of the 21. The other 7 were written before their results were known, and it got all 7. The sentences are Claude's, so this shows which rule to build and not how often it is right in use.
- 2026-12-29 (Claude): built by a Sonnet agent and reviewed. Every step of `scripts/verify.sh` passed as parallel lanes: 845 unit and 460 UI tests with this ticket, 873 with calendar 02 on top. Without the sort, both new tests fail.
- 2026-12-29 (Claude), a scratch build on the 8 GB Pi with an indexed copy of Darren's database, one run a sentence (`notes/newest_check_2026-12-29.py`):
  - **M1** recalled an older statement of her name and "My sister is moving to Perth in March", and said both.
  - **M2, M3, M4** pass as before. **M5** recalled nothing, as it should.
  - **"What car do I have?"** with an older exact answer and two newer remarks: right once the sentences were indexed. Asked straight away, with keywords alone, it missed the car.
  - **"I parked on level 2", then "level 4":** both recalled, and the answer was "level 2 and level 4". See 08.
- A search also reads imported files, whose time is when they were imported, so a new import could take the second place. Darren has none.
- The scratch build and the copies are deleted from the Pi.
