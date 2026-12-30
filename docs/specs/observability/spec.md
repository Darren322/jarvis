# Seeing what Jarvis does

Status: active
Resume here: 01 (the exporter) is live and off. 02 (the Activity page, `aa8cd8a`) and 03 (the backup on the Stats page, `2a809de`) are live since 2026-12-30. Next: the span for each turn (its notes are in the Comments of 01). Jaeger on the Pi (O2) is approved and not installed. O9 to O11 come after. G is ticket 06 of speaks-first.

## Problem Statement

Darren, 2026-12-29: "There has to be traceability and observality in my jarvis too, try to utizie existing framework/library/etc."

Today a turn's timings are in SQLite (`/report`), and warnings and timing lines are printed. Nothing ties them together: for one slow or wrong answer, nobody can see the whole path from the microphone to the first sound, what each step took, and which warning belongs to it. Calendar requests, memory searches, speech and the screen are not in the report at all. The code questions to a cloud model make this more pressing, because they cost money and leave the house.

## User Stories

1. As Darren, I want to open one answer and see every step it took, in order, with how long each took and what failed.
2. As Darren, I want every warning to name the answer it belongs to.
3. As Darren, I want to see each cloud request: when, which model, how many tokens, which files were read, and what it cost.
4. As Darren, I want to ask Jarvis why an answer was slow or what went wrong, and hear and see it from the traces.
5. As Darren, I want Jarvis to tell me by itself when something is broken.

## What was checked (2026-12-29)

- Rig 0.42.0 already makes spans with the OpenTelemetry names for AI calls (`gen_ai.*`): the run, each model call with its tokens, and each tool call with its outcome. Nothing collects them today.
- Rig leaves prompts, replies, tool arguments and tool results out of them unless `record_telemetry_content` is switched on. It is off by default.
- `tracing` 0.1.44 is already compiled in, through Rig. `tracing-opentelemetry` 0.34.0 and `opentelemetry-otlp` 0.33.1 fit each other, and the exporter can use the `reqwest` 0.13 that Jarvis already has. Not built yet.
- Jaeger 2.23.0 has one program for the Pi (arm64, 57 MB download), with a web page for traces. Its memory use on the Pi is not measured. The 8 GB Pi has 6.3 GB available and 192 GB of disk.

## Decisions

O1 and O2 are settled (Darren, 2026-12-29). O9 is his wish of the same day: "jaegar is good but i want jarvis to be able to display or announce stuff too from the traces etc." The rest are Claude's recommendations.

| ID | Recommendation |
| --- | --- |
| O1 | **OpenTelemetry through `tracing`,** the usual way in Rust, and what Rig already speaks. New direct crates, exact versions: `tracing`, `tracing-subscriber`, `tracing-opentelemetry`, `opentelemetry`, `opentelemetry_sdk`, `opentelemetry-otlp`. |
| O2 | **Jaeger on the 8 GB Pi to look at them,** as a user service that listens on 127.0.0.1 only. The Mac opens it through SSH. Because the format is a standard, another viewer can replace it without a change in Jarvis. |
| O3 | **One trace per turn,** from the tap or typed line to the end of speech: hearing, speech-to-text, memory search, each model call, each tool, calendar and cloud requests, first sound, saving. Its id is stored beside the turn's report, and `/report` prints it. |
| O4 | **No private text in a trace:** no prompt, reply, tool argument, tool result, fact, event title or key (as turn-reports D4). Only names, times, counts, sizes, outcomes. Checked by an allowed list in the exporter, not by care, and by a test that runs a turn full of marked private words. |
| O5 | **Warnings become log events** that carry the turn's trace id, and still show in the journal. |
| O6 | **It can never slow or stop Jarvis:** sent in the background from a bounded queue, dropped when the viewer is away, and off without its setting. |
| O7 | **Nothing leaves the LAN.** The exporter goes through the same guard as the local servers, and trace ids are never put on a request to Google or OpenRouter. |
| O8 | SQLite stays the only durable store. Traces are for looking, are kept 14 days, and may be lost. |
| O9 | **Jarvis shows and says what the traces hold.** It asks Jaeger on the same Pi for them, so there is one set of traces and no copy that can disagree. With Jaeger away it says so and falls back to the turn report. |
| O10 | **Code picks the words and figures, not Gemma,** as with "how fast are you": a fixed question opens a Panel with the steps as bars, and one or two spoken sentences name the slowest step or the failure. No invented numbers. |
| O11 | **It speaks up by itself only when something is broken and stays broken,** once per problem and once when it is fixed: a model server or speech-to-text is down, the calendar needs signing in, the cloud limit is nearly used, saving fails. Never while someone speaks or it answers, and between midnight and 8:00 only on the screen (speaks-first S4). A single slow answer is never announced. |

### Example sentences

Proposed by Claude; Darren, 2026-12-29: "i think the examples are fine for now".

| # | Darren says, or it happens | Expected |
| --- | --- | --- |
| T1 | "Why was that slow?" | The steps of the last answer as bars, and "Seven seconds, sir. Five of them were reading the calendar." |
| T2 | "What went wrong?" | The last failure in plain words, with its time |
| T3 | "Were there any problems today?" | How many answers, how many failed or were slow, and the worst one |
| T4 | "How much did the cloud cost this month?" | The sum, how many questions, and what is left of $5 |
| T5 | The model server stops for a minute | "I have lost my language model, sir." once, and one line when it is back |
| T6 | The calendar login ends at 2 in the morning | Only on the screen until morning |

Looked at and not chosen: Langfuse (needs four services, among them ClickHouse and Postgres), the Grafana stack (one service each for traces, logs, numbers and pages), and writing our own trace page.

## Tickets to write

| | Ticket | Needs |
| --- | --- | --- |
| A | Turn on Rig's spans, one trace per turn, the allowed list, the exporter | O1, the running tickets joined |
| B | Spans for hearing, memory, calendar, speech and saving; warnings with their trace | A |
| C | The trace id in the turn report and in `/report` (a schema step, so a backup first) | A |
| D | The cloud requests: tokens, files read, cost | A, code-questions 01 |
| E | Jaeger on the Pi, with its memory and Jarvis's speed before and after | O2, A |
| F | "Why was that slow?" and the other questions, with a Panel of bars (the Panel by an Opus agent) | A, B, E |
| G | Speaking up when something is broken | B; built as speaks-first 06 |
| H | The Activity page, from what `/report` already stores (ticket 02) | None |
| I | The backup on the Stats page and in his words (ticket 03) | Memory page |

## Words on the screen

Darren, 2026-12-30, about the Activity page: "i feel like the traces shld include, what i said/send/prompt to jarvis and his reply so i cld also debug on the ui". So the page shows them, from `turns`, on the Pi's own screen. O4 is unchanged for exported traces: no private text leaves in a span.
