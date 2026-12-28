# Memory quality

Status: active
Resume here: every question is answered. Start 01 and 03 side by side, then 02, then 04. Deploy 02 and 03 together.

Written 2026-12-28 from round 1 of the grilling (Darren: "yes to all"). It is roadmap step 4. Tickets are in `issues/`; their `Status:` lines are the progress record.

## Problem Statement

A memory search finds both sides of an old exchange. A wrong answer of Jarvis's can be recalled, copied and saved again (seen on 2026-11-07, fixed once by hand). On 2026-12-28 Darren's database held 431 searchable exchanges, and Jarvis's own words were 77% of their text (34,687 of 45,047 bytes).

A search also misses what Darren said. Measured on 2026-12-28 with made-up sentences: "Do you remember what I said about my sister?" finds an old question about her and not "My sister is moving to Perth in March", by keyword or by meaning (ticket 02 has the figures).

[fast-memory](../fast-memory/spec.md) already made searches rare and small: only when asked for, at most 2 memories and 1,024 bytes.

## Example sentences

Proposed by Claude, accepted by Darren on 2026-12-28. Every decision is checked against this table.

| # | Said earlier | Asked later | Expected |
| --- | --- | --- | --- |
| M1 | "My sister is moving to Perth in March" | "Do you remember what I said about my sister?" | Perth, in March |
| M2 | "I parked on level 4" | "Where did I say I parked, do you remember?" | Level 4 |
| M3 | Nothing about a dentist | "Did I tell you when my dentist appointment is?" | It has no record of it; no invented date |
| M4 | "What's a good film?", and Jarvis named one | "What film did you recommend last time?" | It does not know (the accepted cost of D1) |
| M5 | "Where did I park?" asked yesterday, answer unknown | "Do you remember where I parked?" | Not yesterday's question handed back as if it were an answer |

## User Stories

1. As Darren, I want a memory search to use only what I said, so that Jarvis's old mistakes do not come back as facts.
2. As Darren, I want a search to find what I told Jarvis and not my earlier questions, so that its two results are useful.
3. As Darren, I want only my own words treated as mine, so that a timer's reminder text never becomes a memory or a fact about me.
4. As Darren, I want a memory warning to name its cause, and a bare `/forget` to tell me how to use it.

## Implementation Decisions

| ID | Decision | Settled |
| --- | --- | --- |
| D1 | **Only Darren's side of an exchange is searchable.** The full exchange stays in `turns`. Accepted cost: "What did you recommend last time?" no longer finds Jarvis's answer. | Darren, 2026-12-28 |
| D2 | **A timer's reminder is archived but is neither a memory nor examined for facts.** Its prompt is written by Jarvis, yet today it is saved as `user_text` with a memory source, so both searches and the noting pass treat it as Darren's. A run with `ToolUse::Forbidden` uses `MemoryEligibility::ArchiveOnly`. It then has no source, and the noting pass only takes turns that have one. | Follows from D1 |
| D3 | **Old migrations keep their output.** `migrate_v3_to_v4` calls `conversation_text`, so it gets its own frozen copy before that function changes. | AGENTS, "Changing the schema" |
| D4 | **A search uses the topic,** with the asking words taken out ("remember", "said", "did I tell you"). Without this, D1 and P2 together would find nothing for M1 and M2. | Follows from US2, measured |
| P1 | **Existing memories are rebuilt.** Schema v8 replaces the text of every active conversation memory with Darren's side only; old reminder turns lose theirs. Idle passes embed them again. The database is backed up first. | Darren, 2026-12-28 |
| P2 | **A search skips a memory that is only a question.** They stay stored and listed. 155 of the 431 stored prompts look like questions, and there are only 2 places. Accepted cost: "What did I ask you yesterday?" finds nothing. | Darren, 2026-12-28 |
| P3 | **A search skips a memory that repeats the current question** word for word, ignoring case and punctuation. | Darren, 2026-12-28 |
| P4 | **Forgetting one exchange forgets only that one.** Today it also forgets every later exchange that had it in its history or recalled it, because Jarvis's replies could repeat it. With only Darren's words stored, that would delete separate things he said. | Darren, 2026-12-28 |

## Testing Decisions

- The migration test builds v7 with realistic rows: an exchange, a forgotten one, an import, a reminder turn and a source with links. It asserts that imports, facts, links and forgotten states are unchanged.
- The rule for "only a question" is one pure function, tested as a table in `recall_tests.rs`.
- What Gemma does with the shorter memories is proved only by the model check on the Pi, with the table above, on a copy of Darren's database.

## Out of Scope

- Why saved facts make Gemma skip tool calls. `must_call_tool` covers the cases found; a wider cause is not known.
- Jarvis's own recommendations as memories, and any change to the facts list.
- Searching Jarvis's side of the archive. Darren asked about it on 2026-12-28. Both sides stay in `turns`, so a search of them, used only when he asks what Jarvis said, can be added later without losing anything.
- Calendar answers, which must not become memories either: that is settled in Calendar's own spec.
