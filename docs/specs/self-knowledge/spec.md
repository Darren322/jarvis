# Jarvis knows itself

Status: parked
Resume here: after turn-reports 03. Start with ticket A (the context budget), then grill Q1 to Q4.

Draft written 2026-12-28 at Darren's request to plan the whole roadmap. **Nothing below is settled:** every row is a recommendation for the grilling. Ticket files are written after it, so the ticket table is only a proposed split.

## Problem Statement

Roadmap step 9. Darren (2026-11-21): "I wish jarvis will know more about itself". Asked what it can do, what it runs on or what is on its screen, Gemma can only guess from the tool descriptions.

**The room is nearly full.** A Gemma slot holds 5,120 tokens. Measured on 2026-12-28, a first question costs about 2,230 (system prompt, tools, Darren's facts, the question). A full history (6 KiB) is about 1,500 more, estimated at 4 bytes a token, and an answer may take 1,024. That leaves about 350, before a memory search (about 250) or a longer facts list. So this needs roadmap 4C, a context budget, first.

## User Stories

1. As Darren, I want Jarvis to say truthfully what it can do and what it runs on.
2. As Darren, I want it to know which Panel is on the screen, so that "close that" and "what am I looking at?" make sense.
3. As Darren, I want to ask "how fast are you today?" and hear its real timings.

## Proposed decisions

| ID | Recommendation |
| --- | --- |
| Q1 | What it can do and runs on goes in the cached system prompt, at most about 120 tokens, written by hand. Anything longer comes from a tool. |
| Q2 | The Panel on the screen goes in a short note after the newest prompt, as `REMARK_NOTE` does, and only while one shows. The cached prompt is untouched. |
| Q3 | Timings come from the turn reports through `system_status`, not a ninth tool: the tool list is part of the cached prompt, and more tools mean more wrong choices. |
| Q4 | "What can you do?" is answered aloud in two sentences, with the full list on the screen. |

## Proposed tickets

| | Ticket | Needs |
| --- | --- | --- |
| A | Context budget (4C): measure with Gemma's tokenizer, then trim the history before a request can overflow | Nothing |
| B | The fixed self-description, checked with the model check | A |
| C | The shown Panel as a note on the prompt | A |
| D | Timings through `system_status` | turn-reports 03 |

## Needs from Darren

Five things he would ask Jarvis about itself, with the answers he expects.
