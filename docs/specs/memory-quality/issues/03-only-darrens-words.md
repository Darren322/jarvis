# 03: Only Darren's words become memories

Status: ready-for-agent
Stories: US1, US3
Blocked by: None (deploy it with 02: without 02 the shorter memories are harder to find)
Assignee: unassigned
Owns: `src/storage/{chunking,schema,archive}.rs`, `src/storage/memory_repository/sources.rs`, `src/storage/migrations/**`, `src/features/conversation/session.rs`, `src/features/control/memory.rs` ("forget that" after a reminder only), and the tests that mirror them
Traces to: D1, D2, D3, P1, P4

**Answered by Darren on 2026-12-28:** yes to P1 and P4, and to the example sentences.

**What to build:**
1. A frozen copy of `conversation_text` for `migrate_v3_to_v4`, with its output unchanged.
2. New conversation memories hold Darren's side only, still split at `MAX_CHUNK_BYTES`.
3. A `ToolUse::Forbidden` run is archived with `MemoryEligibility::ArchiveOnly`.
4. Schema v8 (P1): inside the initialization transaction, delete the memories of every active conversation source and insert Darren's side from `turns.user_text`. The text is immutable, so this is delete and insert, and the triggers keep both indexes in step. Old reminder turns lose their memories and get `facts_examined = 1`, or the noting pass would still read them. They are found by the exact fixed forms of `reminder_prompt`, not by a loose prefix that Darren's own sentence could match. There are two forms: before `aa2dba8` the prompt ended in "Remind me in a sentence or two." Storage cannot import from features, so the patterns are frozen in the migration.

This ticket is the only owner of `schema.rs`. turn-reports 01 takes v9 after it.

## Acceptance criteria
- [ ] A v3 database still migrates to exactly the v4 text it does today, before v8 runs.
- [ ] A new exchange's memory holds none of Jarvis's reply; `turns` holds both sides.
- [ ] A reminder run leaves a turn, no source, no memory, and nothing for the noting pass.
- [ ] "Forget that" right after a reminder says something true and forgets nothing else.
- [ ] v7 to v8 keeps imports, facts, source links and forgotten sources as they were, and every rebuilt row waits for its vector.
- [ ] `scripts/verify.sh` passes.

## Comments
