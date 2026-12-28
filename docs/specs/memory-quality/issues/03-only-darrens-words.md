# 03: Darren's words get their own memory, beside the whole exchange

Status: done
Stories: US1, US3
Blocked by: None (deploy it with 02: without 02 the shorter memories are harder to find)
Assignee: unassigned
Owns: `src/storage/{chunking,schema,archive}.rs`, `src/storage/memory_repository/{sources,memories}.rs`, `src/storage/migrations/**`, `src/features/conversation/session.rs`, `src/features/control/memory.rs` ("forget that" after a reminder only), and the tests that mirror them
Traces to: D1, D2, D3, D5, P1, P4

**Answered by Darren on 2026-12-28:** yes to P1 and P4, and to the example sentences. Then he asked that Jarvis also remember its own replies (D5), which changed this ticket from removing Jarvis's side to keeping it apart.

After integration the coordinator corrects the forgetting rule in `AGENTS.md` ("Storage and memory").

**What to build:**
1. A frozen copy of `conversation_text` for `migrate_v3_to_v4`, with its output unchanged.
2. Schema v8 gives `memories` a marker for conversation text: `user` (Darren's words) or `exchange` (both sides, today's text). Imports and old extracted facts have none.
3. A new exchange saves both, under one source, each split at `MAX_CHUNK_BYTES`.
4. `search_keyword` and `search_vector` keep their signatures and never return an `exchange` memory. Each must still return up to its limit of the others: the vector query takes its nearest `k` before any filter, so exchanges must not use up those places. Ticket 06 adds the search that reads them.
5. The commands that list and count memories show an exchange once. Forgetting either of its memories forgets both.
6. A `ToolUse::Forbidden` run is archived with `MemoryEligibility::ArchiveOnly`.
7. Forgetting (P4): the exchange itself is forgotten as now. Sources that depend on it stay active and lose only their `exchange` memories. Replacing an import follows the same rule.
8. The migration (P1), inside the initialization transaction: mark every active conversation memory `exchange`, keeping its text and vector, and insert Darren's side from `turns.user_text`. Old reminder turns lose their memories and get `facts_examined = 1`, or the noting pass would still read them. They are found by the exact fixed forms of `reminder_prompt`, not by a loose prefix that Darren's own sentence could match. There are two forms: before `aa2dba8` the prompt ended in "Remind me in a sentence or two." Storage cannot import from features, so the patterns are frozen in the migration.

This ticket is the only owner of `schema.rs`. turn-reports 01 takes v9 after it.

## Acceptance criteria
- [x] A v3 database still migrates to exactly the v4 text it does today, before v8 runs.
- [x] An ordinary search for a word that only Jarvis said finds nothing; for a word Darren said it returns text with none of the reply.
- [x] With more than 20 exchanges nearer to the query than Darren's sentence, both searches still find his sentence.
- [x] Forgetting an exchange leaves Darren's words in a later one that recalled it searchable, and removes that later one's `exchange` memory.
- [x] The memory list and the counts show each exchange once.
- [x] A reminder run leaves a turn, no source, no memory, and nothing for the noting pass.
- [x] "Forget that" right after a reminder says something true and forgets nothing else.
- [x] v7 to v8 keeps imports, facts, source links and forgotten sources as they were, keeps the vectors that exist, and leaves only the new rows waiting for one.
- [x] `scripts/verify.sh` passes.

## Comments

- 2026-12-28: built by a Sonnet agent, reviewed and integrated. `scripts/verify.sh` passed on top of 01 and 02 with a private target directory: 777 unit tests, 460 UI tests.
  - Schema v8: `memories.conversation_text` is `user`, `exchange` or NULL, and `memory_vectors` has an `is_exchange` column, so a vector search leaves exchanges out before it takes its nearest `k`.
  - An answer built on something forgotten while it ran keeps Darren's words and saves no exchange. It used to be forgotten whole.
  - The memory list shows a conversation once, as the whole exchange while it has one, so something only Jarvis said can still be found and forgotten.
  - A reminder has no source, so its place in the history carries the sources its answer was built on. Until it leaves the history, a search passes over those sources too.
  - The coordinator corrected the "not remembered" warning, a comment in `noting.rs` and the forgetting rule in `AGENTS.md`.
  - Known limits: `/memory rebuild` counts stored rows, two for each exchange; "forget the ..." can call two chunks of one long exchange ambiguous.
  - The migration on a copy of Darren's database is checked in 05.
