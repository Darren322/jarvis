# Questions about its own code

Status: parked
Resume here: do ticket A, a test of whether Gemma can answer these at all, before grilling the rest.

Draft written 2026-12-28 at Darren's request to plan the whole roadmap. **Nothing below is settled:** every row is a recommendation for the grilling. Ticket files are written after it, so the ticket table is only a proposed split.

## Problem Statement

Roadmap step 11, chosen by Darren on 2026-11-21: Jarvis answers questions about its own code and docs by searching the repo. There are about 719 KB of Rust and 534 KB of docs, and room for a few hundred tokens of them in a request (see self-knowledge). At 58 tokens a second, 600 tokens of excerpts are about 10 s of silence.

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
