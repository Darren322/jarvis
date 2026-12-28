# Turn reports

Status: active
Resume here: every ticket is done and deployed (`e4d8e1d`). First audio in `/report` was checked on the Pi on 2026-12-29. Nothing is left.

Written 2026-12-28 from round 1 of the grilling (Darren: "yes to all"). It is roadmap step 8. Tickets are in `issues/`; their `Status:` lines are the progress record.

## Problem Statement

Prompts and replies are kept in `turns`, but how long each answer took is only printed to the journal, which rotates. Nobody can ask later which answers were slow, which failed, or whether a change made Jarvis faster. Darren (2026-11-21): "keep the audit of the prompts and replies with how fast it replies ... for future self improvement agentic loop".

## User Stories

1. As Darren, I want each turn's timings kept beside it, so that slow and failed answers can be studied later.
2. As Darren, I want to type `/report` and see how the last answer went and the recent averages, so that I can tell whether Jarvis got faster.

## Implementation Decisions

| ID | Decision | Settled |
| --- | --- | --- |
| D1 | **Every archived run gets a report:** answered, failed, timed out, and timer reminders, each marked with its kind (`prompt` or `reminder`). The outcome is already in `turns`. A turn archived after its run was cut off (`record_interrupted`) has no `RunReport`, so it gets no report. | Darren, 2026-12-28 |
| D2 | **What a report holds:** total time; per model stage its elapsed time, first text, and input, cached and output tokens; the tool's name, outcome and time; whether a memory search ran; time to first audio. | Roadmap step 8 |
| D3 | **Not observed is NULL,** never 0 or an estimate. | AGENTS, "Run reports" |
| D4 | **No raw reasoning, tool arguments or tool results.** Prompt and reply stay in `turns` and are not copied. | AGENTS, "Privacy" |
| D5 | **Kept as long as the turns.** No expiry. | Darren, 2026-12-28 |
| D6 | **First audio is written later.** A turn is archived when its text is complete, and first audio is known only when its speech settles. The report is saved with the turn in one transaction; first audio is one later update by turn id. If Jarvis stops in between it stays NULL. | From the code, 2026-12-28 |
| D7 | **`/report` is typed.** It shows the last answer and the averages of the last 50 answered prompts, leaving out values that were not observed and saying how many were counted. | Darren, 2026-12-28 (the command); the 50 is Claude's default |
| P1 | **An answer Darren drops with a tap gets no report,** because it is never archived. | Darren, 2026-12-28 |
| P2 | **`/report` is printed, not spoken.** | Darren, 2026-12-28 |

## Data shape

- `turn_reports`: one row per turn, keyed by `turn_id`. Kind, total time, searched, tool name, outcome and time, first audio.
- `turn_report_stages`: one row per model stage (at most two), keyed by `turn_id` and stage number. Policy allows two stages, so a second table avoids columns that can disagree.
- Times are whole milliseconds.

## Out of Scope

The self-improvement loop that reads the reports, a Panel for them, and Jarvis answering questions about its own speed (roadmap step 9).
