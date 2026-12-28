# Jarvis changes itself

Status: parked
Resume here: last in line. Darren agreed to the direction on 2026-12-29 (Q1 to Q3, Q5). His idea of a self-improving loop is written down as L1 to L5, not settled. Still open before any ticket file: the exact text of the cloud opt-in, the monthly budget, how the Pi reaches the Mac, and three changes he would ask for.

Draft written 2026-12-28 at Darren's request to plan the whole roadmap. Darren agreed to planning it around Claude Code on the Mac (2026-12-29); the rest is a recommendation for the grilling. Ticket files are written after it, so the ticket table is only a proposed split.

## Problem Statement

Roadmap step 12. Darren (2026-11-21): "in the future, i will ask jarvis modify itself with external harness or openrouter api call via our own rust subagents/agents." It is the riskiest step: it sends code to a cloud model and brings back code that could run in his home.

## User Stories

1. As Darren, I want to ask Jarvis for a change by voice and get a proposed change to review.
2. As Darren, I want nothing to be merged or deployed unless I approve that exact change.

## Proposed decisions

| ID | Recommendation |
| --- | --- |
| Q1 | **Use Claude Code on Darren's Mac, not our own agent,** at first (Darren, 2026-12-29). Jarvis writes the request, starts it and reports. Our own Rust agents come only if that falls short. |
| Q2 | **It never runs on the Pi that runs Jarvis.** The work happens in a separate checkout, on a branch, with no access to the database, `.env` or the Pis. |
| Q3 | **Darren approves twice:** what is sent, before it leaves the LAN, and the finished change, on a real screen and not by voice alone. |
| Q4 | **`scripts/verify.sh` must pass** before he is asked, and the previous binary is kept so that a bad deploy can be undone. |
| Q5 | **Smallest first case:** a code-generated Panel (jarvis-ui D10), shown in isolation. |

## A loop that improves what is already there

Darren, 2026-12-29: "i think there is a self improvinhg loop skill or smnth that makes an agent improve its skill". A proposal, not settled.

It exists, and it fits Jarvis better than writing new code by itself, because the risk is small and the result can be scored. What Jarvis can and says he can do is text: the system prompt, the tools' descriptions and the notes after a prompt. Those were improved by hand on 2026-12-28 and 29 in exactly this loop: write two to five wordings, ask the real model the same questions with each, keep the best, check that nothing else got worse.

| ID | Recommendation |
| --- | --- |
| L1 | **One change, one score, keep or throw away.** The score is a fixed list of questions with their right answers, run on the Pi at night. It has to exist first: without it the loop only collects opinions. |
| L2 | **Where the questions come from:** Darren says "that was wrong" after a bad answer, and that question joins the list with the answer he expected. |
| L3 | **What it may change:** wordings only. Never code, permissions, stored facts or the list of questions itself. |
| L4 | **Darren approves the winner,** as a normal commit with the scores beside it. A wording that wins on the list can still be worse in a way the list does not test. |
| L5 | **Who writes the wordings:** Claude Code on the Mac (Q1). Only wordings and made-up questions leave the house; a question Darren really asked is his speech, so sending it needs its own yes. |

Ready-made parts: pstack's `reflect` (reads a finished session and proposes edits to skills, for approval) and its Hillclimb playbook (one change, one measurement, keep or revert) are installed on the Mac. [Skill Evolution](https://hermesatlas.com/projects/Carlo1911/skill-evolution) does the same for Claude Code from past sessions; not tried, and it needs a look at its code first. [Warp](https://claude.com/blog/how-warp-builds-self-improving-agents-on-claude) runs one skill and a second one that improves it, with changes arriving as pull requests.

## Proposed tickets

| | Ticket | Needs |
| --- | --- | --- |
| A | The cloud opt-in: exactly what may be sent, shown before each request | Grilling |
| B | A request by voice becomes a written task for the agent | A |
| C | Run it, verify, and show the result for review | B |
| D | Approve, deploy and undo | C |

## Needs from Darren

- Which service and what monthly budget.
- Three changes he would ask for.
