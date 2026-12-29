# 02: GEPA picks what to try

Status: in-progress
Stories: US1
Blocked by: none (Darren, 2026-12-29: "u shld get gepa inside", before 01's first round; the times are below)
Assignee: Claude (Sonnet agent)
Owns: `scripts/wording-loop/`, `.claude/skills/improve-wordings/`
Traces to: L1, L3, L4, L5

Darren, 2026-12-29: "wait i thought we are using gepa?" GEPA 0.1.4 (MIT, no required packages) chooses which wording to build on and what to try next. 01 keeps the scoring, the wording-only check and the rule for a winner.

**What to build:** one command on the Mac that runs GEPA until a limit and ends with a report and at most one winner for Darren.

## What was read in GEPA 0.1.4 (not run yet)
- It plugs in through one adapter: `evaluate` (questions and texts in, a score per question out) and `make_reflective_dataset` (what went wrong, as text).
- `custom_candidate_proposer` lets Claude Code write the new text, so GEPA needs no model or key of its own.
- It stops at `max_metric_calls`, and has stops for time, a file that appears, no improvement and a number of proposals.
- It can report to wandb and mlflow; both are off unless switched on.
- It keeps a wording that is best at some questions, even when it is worse at others. That is its way of searching, not the rule for a winner.

## Decisions
- It runs on the Mac first, in its own Python environment at exactly 0.1.4. It is never part of Jarvis. Running it in the Pi's `claude` account needs a way to the model server, which is closed there.
- Its texts are the preamble and named texts of the tools. Every proposal goes through 01's check before it is built.
- The questions kept apart never reach GEPA or Claude Code, in no form.
- A small try asks only the questions it aims at; a full score asks all, twice, by 01's rule: at least one gained, none lost.
- It has a time limit and a limit on tries, stops when Darren creates a stop file, and never commits or deploys.

## Acceptance criteria
- [x] A pretend run on the Mac goes from start to a winner, with no Pi, model or Claude Code, and is a test.
- [x] A test shows that no question kept apart is in anything given to GEPA or the writer.
- [x] A refused proposal is never built, and the reason goes back to the writer.
- [x] Each limit ends the run, and a report is there also after an early end.
- [ ] One real run on jokes, compared with the round of 01 done by hand: time, score, and whether it was worth it.

## Comments

- 2026-12-29, measured on the Pi: the 97 questions take 8 min 20 s, a changed build 1.5 to 2 min, nine questions with a new preamble 1 min 45 s (the first one reads the whole prompt anew, 45 s).
- 2026-12-29: a preamble can be tried without a build. It is one text inside the program, so a copy of the program with that text overwritten, padded to the same length, asks the real model at once. Only for trying: a winner is always scored on a real build.
- 2026-12-29: the first run after a changed prompt can fail questions that pass in every later run (H5, S2 and G4 did, with a text that had not changed). Warm the prompt up first, and never judge a wording on one run.
- 2026-12-29: `scripts/wording-loop/gepa_loop.py` is built and reviewed. Its tests use the real GEPA with a pretend writer, build and model. Checked for real, apart from each other: the writer (`claude -p`, 5 s for a short text), the SSH login, and that the live program holds the preamble once, so it can be tried in place. Left: the real run on jokes, at a time Darren agrees to. A try asks once, right after the prompt changed, so its score is a weak sign (see the comment above); only the full score decides.
- 2026-12-29, 16:23, first real run, on J1 to J4: 7 minutes, and it ended by itself. The wording in use had all four right, so there was nothing to gain and nothing was scored in full. The build, the questions, the report and the clean-up on the Pi worked. J1 to J4 are too easy to be an aim: what Darren heard live (an offer of a joke in place of one) is not caught by them in one pass. Started again at 16:30 without `--aim`, on the open questions that are answered wrong.
- 2026-12-29, 16:30, second real run, no aim: 11.7 minutes. None of the 71 questions a try may ask was wrong in one pass, so there was no try, no winner, and no text was changed. GEPA has nothing to work on until there are harder made-up questions. The best source is what Darren heard go wrong: a joke offered in place of one, and "What do you send to the internet?", which also has to name the code questions. The next step is to ask Darren for examples, add them to `scripts/model-check/questions.json`, deploy, and run it again. Reports: `data/wording-loop/20261229-16*-gepa-*/report.txt` on the Mac.
