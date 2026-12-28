# 06: "What did you recommend?" finds Jarvis's own reply

Status: done
Stories: US5
Blocked by: 03, 04 (04 edits the same `recall.rs`)
Assignee: unassigned
Owns: `src/features/memory/{recall,mod}.rs`, `src/storage/memory_repository/{memories,types}.rs`, the `RecallMode` lines in `src/interfaces/cli/repl/mod.rs` and `src/features/conversation/session.rs`, and the tests that mirror them
Traces to: D4, D5

turn-reports 02 and 03 also edit `repl/mod.rs`, and 02 edits `session.rs`. Integrate one before the other starts.

**What to build:** a search for what Jarvis said. Whose words are wanted is an enum, not a flag.

1. **When:** the prompt asks about Jarvis's own words: "you" with "say", "said", "tell me", "told me", "recommend", "suggest" or "mention", as in "What did you tell me about the car?" and "What film did you recommend last time?". "What did I tell you?" stays a search of Darren's words. "What did you say?", with no topic left, asks for a repeat: no search.
2. **Where:** only `exchange` memories, by keyword and meaning, with the same fusion, similarity floor and limits (2 memories, 1,024 bytes). The topic is found as in 02, with these asking words taken out too, so M4 searches for "film".
3. **What the model reads:** the exchange with its date, labelled as Jarvis's own earlier reply, which may be wrong. The question filter (04) does not apply here, because Darren's half is usually a question. A repeat of the current question is still skipped.
4. An ordinary search is unchanged.

## Acceptance criteria
- [x] A table covers M1 to M5, "What did you say?", "What did you say about the car?", "Did you tell me about the dentist?", "Do you remember what I told you about my car?" and "What would you recommend for dinner?" (a new question: no search).
- [x] With the film exchange stored, M4 finds it by keyword alone (the embedder unavailable).
- [x] A search for Darren's words never returns an exchange, and a search for Jarvis's words never returns an import.
- [x] A long reply still leaves the film's name in what the model reads, or the test records what is cut off.
- [x] `scripts/verify.sh` passes.

## Comments

- 2026-12-28: built by a Sonnet agent, reviewed and integrated. Every step of `scripts/verify.sh` passed: 830 unit tests, 460 UI tests.
  - On the 8 GB Pi, with a scratch build and a copy of the database: "What film did you recommend last time?" recalled the earlier exchange and was answered "I recommended "Casablanca" last time." First text after 2.7 s. One run.
  - The model reads the whole exchange from the archived turn, because the first chunk of a long one can hold only the question. It is cut at 1,024 bytes and marked: a film named early in a long reply is kept, one named late is lost.
  - "What did you recommend?" names no subject, so it searches nothing, like "What did you say?".
  - `/recall the film you recommended` reads Darren's words, because it has no question word. `/recall what film did you recommend` reads Jarvis's.
