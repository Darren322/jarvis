# Jarvis changes itself

Status: active
Resume here: Darren chose the wording loop first (2026-12-29): L1, L3, L4 and L5 are settled. 01 and 02 (GEPA) are built. GEPA ran twice on the Pi on 2026-12-29 and found nothing wrong to work on: it needs harder questions, from what Darren heard go wrong. 03 (GEPA on the Pi) is not started. L2 (questions from "that was wrong") and code changes by voice (A to D) still need a grilling: how the Pi reaches the Mac, and three changes he would ask for.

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

Darren, 2026-12-29: "i think there is a self improvinhg loop skill or smnth that makes an agent improve its skill". **Chosen first the same day,** in these words: "Claude Code on the Mac tries new wordings for Jarvis's instructions, the Pi scores each on the fixed question list, and you approve the winner. No code changes." That settles L1, L3, L4 and L5. L2 is not settled.

It exists, and it fits Jarvis better than writing new code by itself, because the risk is small and the result can be scored. What Jarvis can and says he can do is text: the system prompt, the tools' descriptions and the notes after a prompt. Those were improved by hand on 2026-12-28 and 29 in exactly this loop: write two to five wordings, ask the real model the same questions with each, keep the best, check that nothing else got worse.

| ID | Recommendation |
| --- | --- |
| L1 | **One change, one score, keep or throw away.** The score is a fixed list of questions with their right answers, run on the Pi at night. It has to exist first: without it the loop only collects opinions. |
| L2 | **Where the questions come from:** Darren says "that was wrong" after a bad answer, and that question joins the list with the answer he expected. |
| L3 | **What it may change:** wordings only. Never code, permissions, stored facts or the list of questions itself. |
| L4 | **Darren approves the winner,** as a normal commit with the scores beside it. A wording that wins on the list can still be worse in a way the list does not test. |
| L5 | **Who writes the wordings:** Claude Code on the Mac (Q1). Only wordings and made-up questions leave the house; a question Darren really asked is his speech, so sending it needs its own yes. **Changed on 2026-12-29 (Darren: "it shld all be done on pi then, make sure the opus 5.6 is medium effort"):** GEPA and its writer move to the 8 GB Pi (03), and the writer is Claude Opus 5.6 at medium effort. |

Ready-made parts: pstack's `reflect` (reads a finished session and proposes edits to skills, for approval) and its Hillclimb playbook (one change, one measurement, keep or revert) are installed on the Mac. [Skill Evolution](https://hermesatlas.com/projects/Carlo1911/skill-evolution) does the same for Claude Code from past sessions; not tried, and it needs a look at its code first. [Warp](https://claude.com/blog/how-warp-builds-self-improving-agents-on-claude) runs one skill and a second one that improves it, with changes arriving as pull requests.

## Claude Code on the 8 GB Pi (Darren, 2026-12-29)

"is it possible for cc to be on my jarvis? my mac may not always be on", and yes ("that sounds good") to an account of its own. This changes Q2: the work may happen on the Pi that runs Jarvis, but in an account that cannot reach him.

- `scripts/pi/claude-account.sh` made it, and says how to undo it. The account `claude` has no password and no admin rights. It cannot open Darren's home directory, Jarvis's ports, the model servers or the rest of the home network; the internet is open. Each was tried from the account.
- Claude Code 2.1.358 and a clone of the public repo (`dev`) are in it. Darren signed in on 2026-12-29 and it works.
- Before the wording loop can run there, it needs a way to a model that opens nothing private: the model server is closed to the account now.
- Not measured: Jarvis's speed while Claude Code builds there. Limit its share of the processor first.
- Seeing it from Jarvis: Claude Code's OpenTelemetry traces (beta), sent to the Jaeger of the observability spec.

## Tickets

- 01: [The wording loop](issues/01-the-wording-loop.md)
- 02: [GEPA picks what to try](issues/02-gepa-picks-what-to-try.md)
- 03: [GEPA runs on the Pi, and shows on the screen](issues/03-gepa-on-the-pi.md)

## Proposed tickets for code changes by voice

| | Ticket | Needs |
| --- | --- | --- |
| A | The cloud opt-in: exactly what may be sent, shown before each request | Grilling |
| B | A request by voice becomes a written task for the agent | A |
| C | Run it, verify, and show the result for review | B |
| D | Approve, deploy and undo | C |

## Needs from Darren

- Which service and what monthly budget.
- Three changes he would ask for.
