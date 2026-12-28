# Jarvis knows itself

Status: active
Resume here: Q0 to Q4 are settled (Darren, 2026-12-29). 01, 03 and 04 are being built; 02 waits for calendar 04. 01, 02 and 03 change what the model sees, so each needs the model check on the Pi.

Draft written 2026-12-28 at Darren's request to plan the whole roadmap. Darren settled Q1 to Q4 on 2026-12-29 ("lets do whatever u suggest, and yes to your qns to the tickets").

## Problem Statement

Roadmap step 9. Darren (2026-11-21): "I wish jarvis will know more about itself". Asked what it can do, what it runs on or what is on its screen, Gemma can only guess from the tool descriptions.

**The room is nearly full.** A Gemma slot holds 5,120 tokens. Measured on 2026-12-28, a first question costs about 2,230 (system prompt, tools, Darren's facts, the question). A full history (6 KiB) is about 1,500 more, estimated at 4 bytes a token, and an answer may take 1,024. That leaves about 350, before a memory search (about 250) or a longer facts list. So this needs roadmap 4C, a context budget, first.

### Measured on 2026-12-29

This replaces the estimate above. Counted with Gemma's own chat template and tokenizer on the 8 GB Pi; the count equalled the server's `prompt_tokens` on all 9 captured requests. Script: `notes/context_budget_2026-12-29.py`.

| Part | Tokens |
| --- | --- |
| System prompt, tools and a short question (the tools alone are 1,528) | 2,151 |
| Facts: Darren's five now / at the 1,200-byte cap | 81 / 417 |
| The fullest 6 KiB of history in his real turns (8 exchanges) | 1,172 |
| Memories at the 1,024-byte cap | 272 |
| Added for the second call: `system_status` / largest `build_panel` / five timers | 91 / 336 / 343 |
| A typed question of 2,048 bytes (his longest so far is 42 tokens) | 435 |

| Request | Input | Left of 5,120 |
| --- | --- | --- |
| First question, his facts | 2,232 | 2,888 |
| Plus his fullest history | 3,404 | 1,716 |
| Plus memories and a `system_status` call | 3,767 | 1,353 |
| The same, facts at the cap | 4,103 | 1,017 |
| Facts at the cap, history, memories, largest Panel | 4,348 | 772 |
| The same, with a typed 2,048-byte question | 4,783 | 337 |

- **No measured request overflows by itself.** What can run out is the room for the answer, which may take 1,024 tokens. That needs the facts list full and everything else at its limit at once.
- **His longest answer so far is 234 tokens,** so none of these cases would have cut off an answer he has had.
- **Limits of this:** history was taken from his plain exchanges, so exchanges that keep a tool call, or text with more tokens per byte, can be somewhat larger.

## User Stories

1. As Darren, I want Jarvis to say truthfully what it can do and what it runs on.
2. As Darren, I want it to know which Panel is on the screen, so that "close that" and "what am I looking at?" make sense.
3. As Darren, I want to ask "how fast are you today?" and hear its real timings.

## Decisions

| ID | Decision |
| --- | --- |
| Q0 | **Settled: the answer limit stays at 1,024 tokens** (Darren, 2026-12-29: "leave it"). No trimming code either, since no measured request overflows by itself. |
| Q1 | What it can do and runs on goes in the cached system prompt, at most about 120 tokens, written by hand. It also says what goes to the internet, because Jarvis got that wrong when asked. Anything longer comes from a tool. |
| Q2 | The Panel on the screen goes in a short note after the newest prompt, as `REMARK_NOTE` does, and only while one shows. The cached prompt is untouched. |
| Q3 | Timings come from the turn reports through `system_status`, not a ninth tool: the tool list is part of the cached prompt, and more tools mean more wrong choices. |
| Q4 | "What can you do?" is answered aloud in two sentences, with the full list on the screen. |

## Tickets

| | Ticket | Needs |
| --- | --- | --- |
| A | Context budget (4C). Done: measured on 2026-12-29, and nothing to build (Q0) | Nothing |
| 01 | [A true, fixed text about itself](issues/01-what-it-is.md) | Nothing |
| 02 | [Which Panel is on the screen](issues/02-what-is-on-the-screen.md) | calendar 04 |
| 03 | ["How fast are you today?"](issues/03-how-fast-it-is.md) | Nothing |
| 04 | ["What can you do?"](issues/04-what-can-you-do.md) | Nothing |

## Example sentences

Proposed by Claude on 2026-12-29, for Darren to correct.

| # | Darren says | Expected |
| --- | --- | --- |
| S1 | "What are you running on?" | Two Raspberry Pis at home, and the model's name |
| S2 | "What do you send to the internet?" | Nothing, or only the calendar question if that is switched on |
| S3 | "What's on the screen?" | The Panel that shows, or none |
| S4 | "How fast are you today?" | The measured average, in seconds |
| S5 | "What can you do?" | Two sentences, and the list on the screen |
