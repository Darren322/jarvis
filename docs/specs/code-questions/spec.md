# Questions about its own code

Status: parked
Resume here: ticket A is done (see "Measured on 2026-12-29"): Gemma gets facts right but invents reasons. Darren, 2026-12-29: use a cloud model, through "a gateway where i can freely add any llms". Next: settle G1 to G5 with him.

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

### The gateway (Darren, 2026-12-29; G1 to G5 are proposals, not settled)

It replaces Q2, Q3 and Q5: a strong model can search the files itself, so no index is needed.

| ID | Recommendation |
| --- | --- |
| G1 | **OpenRouter first:** one account and one key for many models. Rig 0.42.0 already has a client for it, so no new crate. The same list also takes any other server that speaks the OpenAI format, such as a gateway of Darren's own. |
| G2 | **A list of models in one settings file:** a name, the address, the model and the name of its key. Adding a model is adding an entry. Keys stay in `.env`. One is the default, and he can switch by command. |
| G3 | **Used only for questions about the code.** Everything else stays with Gemma at home. |
| G4 | **What is sent:** the question, and files of the public repo that the model asks for through two read-only tools (search, read). Never conversations, facts, memories, the calendar, `.env` or `notes/`. The opt-in needs Darren's yes in exact words. |
| G5 | **Limits:** a spending limit on the key, a cap on steps and time per question, and a spoken line when the cloud cannot be reached. |

**What was checked (Claude, 2026-12-29, public pages and Rig's locked source; no account was made):**

- Rig's `openrouter` client does streaming, tools, tool choice and token counts, and needs no new crate. It sends no app name or site unless told to. A second, plain OpenAI-format server uses the client that `src/clients/local_llm.rs` already uses.
- `local_endpoint.rs` refuses cloud addresses on purpose. The cloud gets its own client, and that guard stays as it is. The assistant's limits (two turns, one tool call) stay too: a code question is its own kind of run.
- OpenRouter is prepaid, with a 5.5% fee on a card (at least $0.80), and each key can have its own daily, weekly or monthly limit. It keeps token counts and times, not the text, unless that is switched on.
- Every request can carry `"provider": {"data_collection": "deny", "zdr": true, "require_parameters": true}`: only hosts that neither keep the text nor train on it.
- [SWE-agent](https://arxiv.org/html/2405.15793v3) found that 100 lines per read beat 30 lines and whole files, and that a search should stop at 50 hits. Runs that worked took about 12 steps.

What one question would cost, reading in five steps with everything read so far sent again each time (90,000 tokens in, 500 out; estimates from the price list, before any caching):

| Model | Per million in / out | One question |
| --- | --- | --- |
| claude-sonnet-5.6 | $2 / $10 | about $0.19 |
| gemini-3.8-flash | $0.75 / $3.75 | about $0.07 |
| glm-5.3 | $0.45 / $2.00 | about $0.04 |
| claude-haiku-5.5 | $0.10 / $0.50 | about $0.01 |
| deepseek-v4.1-flash | $0.05 / $0.24 | about $0.005 |

Alternatives looked at: LiteLLM at home (needs a Postgres database for its keys, and its Python package was tampered with in March 2026), a key from each provider (no fee, but one account and one bill each), and Cloudflare AI Gateway (keeps prompts and replies unless that is switched off).

Suggested: 10 steps and 60 seconds at most per question; reads of 100 lines; searches of 50 hits; only files that git tracks. The default model is chosen by asking several the 12 questions that Gemma was asked.

**Only Darren can decide:** the exact words of the opt-in, the monthly limit, and whether hosts that keep the text are ever allowed.

## Proposed tickets

| | Ticket | Needs |
| --- | --- | --- |
| A | Test: 10 of Darren's questions, the right excerpt given by hand, Gemma's answers judged | His questions |
| B | The index and its search | A passes, self-knowledge A |
| C | The answer path, filler line and model check | B |

## Needs from Darren

Ten questions he would ask about the code.
