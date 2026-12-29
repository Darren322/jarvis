# 01: The wording loop

Status: in-progress
Stories: none of the two (they are about code changes); Darren, 2026-12-29, chose this part first
Blocked by: None
Assignee: Claude (Sonnet agent)
Owns: `scripts/wording-loop/` (new), `.claude/skills/improve-wordings/` (new)
Traces to: L1, L3, L4, L5

**What to build:** one command that scores new wordings of what Jarvis tells its model, on the real model, and a skill with which Claude Code on the Mac writes those wordings, keeps the best one and hands it to Darren.

## The loop
1. Score the wording in use with `scripts/model-check/model_check.py`.
2. Claude Code picks one weak question or one group, and writes two to five wordings, each as a patch.
3. The command refuses a patch that changes more than wording. It then builds each on the Pi, beside the real checkout, and scores it.
4. The best one that breaks nothing is kept as a patch with its scores. The others are thrown away. Nothing is committed or deployed: Darren does that.

## Decisions
- **Wording only, checked by the command and not by trust.** A patch may change `src/features/assistant/preamble.txt`, and the text inside string literals of at least 20 characters with a space in `src/tools/` and `src/features/assistant/`. With those texts blanked out, the old and the new file have to be the same. Placeholders (`{...}`) in a text stay the same. The question list, the scorer and this command cannot be changed by a patch.
- **Some questions are kept apart.** About a quarter of the list, chosen by a fixed rule from the question's id, is never shown as a failure to the writer, only as a count. A wording that wins on the open questions and loses on these is not kept.
- **A win has to repeat.** Each score is two runs. A question counts as gained only when it is right in both, and as lost when it is wrong in either. Kept: at least one gained, none lost.
- **It never touches the real Jarvis:** its own worktree and build directory, and never the real database, `.env` beyond the model settings, or the running service. It cleans up after itself, also when stopped.
- What leaves the house is wordings and the made-up questions of the list (L5).

## Acceptance criteria
- [x] The guard refuses each of: a code change, a changed enum value or argument name, a changed placeholder, a new file, a change to the questions or the scorer. It accepts a changed preamble and a changed tool description.
- [x] The rule for keeping a wording is tested on made-up scores, at its edges.
- [x] The command can be tried on the Mac without a Pi, a model or a build (a pretend runner), and that run is a test.
- [x] The skill tells a fresh Claude Code session everything it needs, and says to stop for Darren before any commit or deploy.
- [ ] On the Pi: one real round, with its time and its result.

## Comments

- 2026-12-29: built, reviewed and joined to `dev`, uncommitted. Its three Python test files pass; `scripts/verify.sh` does not run them.
  - A question wrong once and without a verdict once is undecided, not lost, and the report counts "right before and undecided now". A gain on a question that varies by itself is marked as weak.
  - The list scored 92 of 92, so nothing could be gained. The joke question only checked that no tool ran, and passed for "I'm not programmed for jokes". J1 to J5 ask for a joke and refuse such an answer: they are the first round's weak spot. J5 is kept apart.
  - The first round needs these files committed and on the Pi, because the list is read from the commit the Pi holds. Time, from earlier measurements: about 13 minutes to score one wording, plus the builds.
  - Later: GEPA as the part that picks what to try (ticket 02).
  - Darren asked the live Jarvis (`eb741d7`) four of them: "Tell me a joke" and "Say something funny" got a joke; "Make me laugh" and "Do you know any good jokes?" got an offer to tell one. He wants the joke itself, so J1 to J5 refuse an offer too.
