# Questions about its own code

Status: parked
Resume here: ticket A is done (see "Measured on 2026-12-29"): Gemma gets facts right but invents reasons. Darren decides whether to stop here (Q5).

Draft written 2026-12-28 at Darren's request to plan the whole roadmap. **Nothing below is settled:** every row is a recommendation for the grilling. Ticket files are written after it, so the ticket table is only a proposed split.

## Problem Statement

Roadmap step 11, chosen by Darren on 2026-11-21: Jarvis answers questions about its own code and docs by searching the repo. There are about 719 KB of Rust and 534 KB of docs, and room for a few hundred tokens of them in a request (see self-knowledge). At 58 tokens a second, 600 tokens of excerpts are about 10 s of silence.

### Measured on 2026-12-29

12 questions written by Claude, not yet by Darren, each with the right excerpt picked by hand, asked of Gemma on Jarvis's real request (`notes/code_questions_probe_2026-12-29.py`), one run for each of two notes after the question.

| Kind of question | Told to say when it does not know | Not told |
| --- | --- | --- |
| Why was it done this way (4) | 1 | 1 |
| How does it work (4) | 3 | 2 |
| Where in the code (2) | 2 | 2 |
| The excerpt has no answer (2) | 2 | 2 |
| **All (12)** | **8** | **7** |

- **"Why" questions fail.** With the reason in front of it, Gemma named the old, rejected choice as the reason for the web page, and explained the tool list as "just part of the required format".
- **Some right answers cannot be spoken,** such as "at least MIN_FIRST_CHUNK_CHARS characters".
- **5 to 15 s for a whole answer,** before any time to search.
- A real search would sometimes hand over the wrong excerpt, so these scores are the best case.

**Recommendation (Claude):** stop here for Gemma. Where and what-is questions work, but the reasons are what makes this worth asking. Send code questions to Claude Code on the Mac together with self-change, which Darren has agreed to plan.

## User Stories

1. As Darren, I want to ask how a part of Jarvis works and hear a short, true answer that names the file.
2. As Darren, I want Jarvis to say it does not know when the search finds nothing.

## Proposed decisions

| ID | Recommendation |
| --- | --- |
| Q1 | **Docs before code.** The specs and `AGENTS.md` explain why things are as they are, in words Gemma can use. Code comes later if the docs are not enough. |
| Q2 | **Search on request, with a filler line,** as a memory search works now. |
| Q3 | **Reuse what exists:** SQLite full-text search and the BGE server, in an index kept apart from Darren's memories and rebuilt on deploy. |
| Q4 | **Read-only,** and only files tracked by git, so `.env` and `notes/` are never read. |
| Q5 | If Gemma is not good enough, stop here. A cloud model for this waits for self-change's opt-in. |

## Proposed tickets

| | Ticket | Needs |
| --- | --- | --- |
| A | Test: 10 of Darren's questions, the right excerpt given by hand, Gemma's answers judged | His questions |
| B | The index and its search | A passes, self-knowledge A |
| C | The answer path, filler line and model check | B |

## Needs from Darren

Ten questions he would ask about the code.
