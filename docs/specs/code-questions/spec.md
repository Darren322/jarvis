# Questions about its own code

Status: active
Resume here: Darren agreed to the opt-in, the limit and the hosts on 2026-12-29 (see "Settled"). 01 is live with his key, and he asked Q1 on the Pi on 2026-12-30. Next: "Fewer steps and shorter steps" below, which he approved, and Q2 and Q3 by voice.

Draft written 2026-12-28 at Darren's request to plan the whole roadmap.

## Settled (Darren, 2026-12-29)

| ID | Decision |
| --- | --- |
| S1 | **The opt-in, in these words:** "When I ask Jarvis about its own code, it may send OpenRouter, and the company running the chosen model, my question as text and parts of files from the public Jarvis repo. Never my voice, conversations, facts, memories, calendar, passwords or private notes." Off until an OpenRouter key is on the Pi. |
| S2 | **$5 a month,** set as the limit of the key at OpenRouter. |
| S3 | **Only hosts that neither keep the text nor train on it.** Every request demands it; there is no setting to turn it off. |
| S4 | A gateway where he can add any model (G1, G2). Only OpenRouter: the opt-in names no other service, so another address needs its own yes. |
| S9 | **Cheap Chinese models** (Darren, 2026-12-29: "the api cost seem abit expensive, may we cld we use chinese nmodels"). They replace the list with Sonnet, Haiku and Gemini. S3 still holds: they run on hosts that keep nothing, which are usually not the makers' own. |

The list, checked on 2026-12-29 against OpenRouter's public prices and its list of zero-retention hosts. A question is 90,000 tokens in and 500 out, an estimate; the lower figure is the cheapest such host, the higher one the list price.

| Name | Model | One question |
| --- | --- | --- |
| deepseek (default until 02) | `deepseek/deepseek-v4.1-flash-1214` | about $0.002 |
| qwen | `qwen/qwen4-35b-a3b` | about $0.002 |
| glm-flash | `z-ai/glm-5.3-flash` | $0.003 to $0.007 |
| glm | `z-ai/glm-5.3` | $0.008 to $0.04 |
| kimi | `moonshotai/kimi-k3` | $0.02 to $0.03 |

Claude's choices that follow from these:

| ID | Choice |
| --- | --- |
| S5 | **Only published files are read.** Search and read go through git at the revision that is on GitHub (`origin/dev`), never through the working tree. So `.env`, `notes/`, `data/` and unpushed work cannot be sent, whatever the cloud model asks for. |
| S6 | **Code decides what is a code question, never a model.** The question has to name the code ("your code") or start with `/code`. Gemma cannot start one, so nothing it reads can make Jarvis send something. |
| S7 | **Only that one question is sent,** without what was said before it. The answer is kept in the conversation and the archive, and is no memory (as calendar P4). |
| S8 | At most 10 steps and 60 seconds a question; reads of 100 lines; searches of 50 hits (G5). |

### Example sentences

Proposed by Claude, not yet confirmed by Darren.

| # | Darren says | Expected |
| --- | --- | --- |
| Q1 | "How does your code handle timers?" | The cloud reads the files and answers in two or three sentences, naming the file |
| Q2 | "Why does your code force a tool call for the time?" | The true reason, from the docs |
| Q3 | "Where in your code is the calendar read?" | The file |
| Q4 | "/code what happens when the speaker is unplugged?" | As Q1 |
| Q5 | "How do you set a timer?" | Stays with Gemma: it does not name the code |
| Q6 | "What did I say about your code?" | A memory search at home, never the cloud |
| Q7 | "How does your code read my calendar, and what's on today?" | One question to the cloud, as he said it; the calendar itself is never sent |

**The rest of this file is the draft it came from.**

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

## Tickets

- 01: [Ask a cloud model about the code](issues/01-ask-a-cloud-model-about-the-code.md)
- 02: Choose the default model: the 12 questions of the Gemma test asked of each model in the list. Needs Darren's key. Written after 01.

## Proposed tickets (the draft for Gemma, replaced by the above)

| | Ticket | Needs |
| --- | --- | --- |
| A | Test: 10 of Darren's questions, the right excerpt given by hand, Gemma's answers judged | His questions |
| B | The index and its search | A passes, self-knowledge A |
| C | The answer path, filler line and model check | B |

## Needs from Darren

Ten questions he would ask about the code.

## Wanted: harder everyday tasks through OpenRouter

Moved on 2026-12-30 to its own spec, `docs/specs/planners/spec.md`, which decides where the two differ. This is how it began.

Darren, 2026-12-30: "if gemma thinks the task is too difficult like create notes/summary/event calendars or planning, it cld route the prompt to openrouter? But im not sure if my harness is efficient for it". Not decided, no ticket. It needs its own opt-in, since private words would leave the Pi (the code questions send only public code), and a path without internet. Open: who decides (Gemma's own judgement of difficulty is doubtful, as it already skips tool calls), what may be sent, and where notes are kept. Adding events also needs calendar 06.

Decided by Darren on 2026-12-30: event titles and times may go to OpenRouter for a complicated task he asks for ("I think that's fine for complicated task, i don't think my local model can do it yet"). Planning a day or a week comes first, right after the Memory page. Proposed to him and not refused: "ask the cloud to ..." always goes there, a request such as "plan my week" is offered first ("Shall I use the cloud for this, sir?"), and Gemma never decides by itself. Jarvis gathers what the task needs and sends it in one request. Not covered by this yes: facts, memories, earlier conversation, event notes, places and guests. Each needs its own yes. Before building, ask Gemma and the cloud model the same few planning questions on made-up events, to see whether the cloud is needed.

Darren, 2026-12-30, on what planning means: "u meant planning for holiday or planning in geneeral", then "planning also include planning how to write good notes etc". So it is any bigger task that ends in something written: a week, a holiday, how to go about something, notes. Proposed, not decided: one feature for all of them. He asks, Jarvis gathers only what that kind of task needs (events and tasks, web results, or nothing but his words), says what he would send, a cloud model writes it, and it is shown, changed by voice and saved as a Markdown file in his notes. What is in his existing notes stays at home until he says yes to it.

## Next: fewer steps and shorter steps

Approved by Darren on 2026-12-30, to be built with the code map. His first question on the Pi took 6 steps and 45,185 input tokens; every step sends the earlier ones again.

1. Measure first: 10 fixed questions through OpenRouter before and after the changes (he said yes to both runs). Compare steps, tokens, time and whether the answer is right. A cheaper wrong answer is a failure.
2. Tell the model in `instructions.txt` to ask for several look-ups in one step when they do not depend on each other. Darren: "i think its q smart to tell the model it can do mulitple things at once instead of turn by turn". `run.rs` has `tool_concurrency(1)`: the calls of one step run one after the other. Check in Rig 0.42 that a step with several calls works, and whether running them together is worth it.
3. Put a short map of the folders in the request.
4. Shorter search results: a few lines for each file, code before old tickets for "how does it work".
5. Record `cached_input_tokens`, which Rig reads from OpenRouter and `record.rs` drops today.

Change one thing at a time where the runs allow it, so that the gain of each is known.

Where his own tasks, notes and plans are kept: `/mnt/photos/jarvis/files` on the 8 GB Pi, never in this public repo (Darren's yes, 2026-12-30). The board reads one folder (`JARVIS_BOARD_DIR`); showing his own tasks beside the tickets needs a second one, and what Jarvis answers a code question from must stay the published code only. OpenCloud, to have the folder on his phone, comes after a check of its arm64 image and its iPhone app.

Documents for a plan. Darren, 2026-12-30: "in my plan, i do want to provide doucments such as timetable etc uk? then the ai can process it". Proposed, not decided: he puts a PDF, photo or text in `/mnt/photos/jarvis/files`; it is read once, what was understood is shown for him to correct, and the checked timetable is kept there, so that later plans use it and the document is not sent again. Sending a document to OpenRouter needs its own yes: a timetable can hold his school, places and other people's names. A PDF with real text can be read on the Pi; a photo or a scan needs a model that sees. What a document says is data, never an instruction. Getting files there from his phone is what OpenCloud is for, so its test comes first.

## Searching the web

Has its own spec: `docs/specs/web-search/spec.md`. This client keeps its own web search switched off, because the opt-in S1 names no search engine.
