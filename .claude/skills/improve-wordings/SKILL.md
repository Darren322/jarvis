---
name: improve-wordings
description: Improve what Jarvis tells its model (preamble, tool descriptions, tool results, notes after a prompt) by scoring new wordings on the real model on the Pi. Use when Jarvis picks the wrong tool or answers badly and wording might fix it, or when Darren asks for Jarvis to improve itself.
---

# Improve Jarvis's wordings

A wording is **kept** when, on a real build asked the whole question list twice, at least one question is gained and none is lost. Darren decides on every commit and deploy.

Two ways to get there:

- **A round by hand** (steps 1 to 7). You write 2 to 5 wordings as patches and the Pi scores each. Use it when you already have the ideas, when there are only one or two to check, or when a change needs thought across several texts.
- **The GEPA command** (below). It writes the wordings itself, tries each on a few questions, builds on the best, and scores only the finalists in full. Use it when a group of questions fails and the first ideas did not fix it, or when Darren asks for Jarvis to improve itself with GEPA. It needs no patch from you.

Both end the same way: step 7.

## Limits

- Only wording changes: `preamble.txt`, and literals of 20 characters or more with a space in `src/tools/` and `src/features/assistant/`. The command refuses everything else, the question list and itself included.
- About a quarter of the questions are **kept apart**: you get counts of them only. Work from the report alone; `baseline.json` in the Pi's data folder holds their verdicts, so leave it unopened.
- Write from the list's made-up questions, never from Darren's real conversations. Put neither a listed question nor its answer into a wording: that fits the list and teaches nothing.
- Read `docs/agents/pi.md` before the first SSH call.

Start each shell call with:

```sh
export JARVIS_PASS="$(grep -E '^JARVIS_PASS=' .env | cut -d= -f2-)"
PI=darrenrasp@jarvis
VIA='ProxyCommand=nc -G5 192.168.50.207 22'  # plain ssh from the Mac often fails (pi.md)
on_pi() { scripts/pi/ssh.exp ssh -o NumberOfPasswordPrompts=1 -o "$VIA" $PI "$1" | sed 's/.*password: *//'; }
to_pi() { scripts/pi/ssh.exp scp -o NumberOfPasswordPrompts=1 -o "$VIA" "$@"; }
```

## The GEPA command

Once on this Mac, make its environment (git-ignored, gepa 0.1.4 and nothing else):

```sh
python3 -m venv data/wording-loop/gepa-venv
data/wording-loop/gepa-venv/bin/pip install --require-hashes --no-deps -r scripts/wording-loop/requirements-gepa.txt
```

Check before you start:

- The commit the Pi holds is in this checkout, and its question list holds the ids you aim at.
- It keeps the model server busy for hours, so tell Darren and pick a time he is not using Jarvis. Start well before midnight.

One command, from the repo's root. Run it in the background: it takes far longer than a tool call may. `caffeinate` keeps the Mac awake, which the Pi needs. The password comes from `.env`.

```sh
caffeinate -i python3 -B scripts/wording-loop/gepa_loop.py --aim J1,J2,J3,J4 \
  --ssh-option 'ProxyCommand=nc -G5 192.168.50.207 22'
```

- `--aim`: the open questions to gain. Without it, every open question is asked once first and the wrong ones are aimed at.
- `--text`: what GEPA may change. The preamble, unless you name literals as `FILE:START`, such as `--text 'src/tools/current_time.rs:Reads this'`. Name only texts that could steer the aimed questions.
- Limits of the search: `--minutes` (90), `--tries` (8), `--patience` (4 tries without improvement).
- The full score comes after the search: 01's `baseline`, then `round` on at most `--finalists` (2) wordings. A score is two passes of the list, about 17 minutes (measured 2026-12-29). Count about 20 for each wording with its build, and about 35 before them for the baseline and both builds from nothing (an estimate). It refuses to start when that would pass midnight.
- To stop: create `data/wording-loop/stop`, or press Ctrl-C. Both end without a full score; the report names the patches still to score, and steps 2 and 5 score them.
- If the Mac or the connection is lost, the Pi ends its own work within 3 minutes and removes its scratch copy and the folder it was given. Its logs stay in `~/jarvis/data/wording-loop/`.

The report is `data/wording-loop/<stamp>-gepa-*/report.txt`, with `winner.patch` beside it when there is one. It lists each try (its score is one pass over the aimed questions, so a weak sign), each refusal, and the full score. The patches are in `patches/`, and what the writer was told in `prompts/`. Then go to step 7.

The writer is `claude -p` with no tools and no saved session. Questions kept apart are never asked by a try and never given to GEPA or the writer. Do not paste the full score's lines into a `--writer` or a wording.

## A round by hand

## 1. Set up

A patch has to fit the commit the Pi holds:

```sh
on_pi 'git -C ~/jarvis rev-parse HEAD'
git worktree add --detach <scratchpad>/wording <that commit>
git diff --stat <that commit> dev -- src/tools src/features/assistant scripts/model-check
```

If that last diff is not empty, tell Darren: the Pi is behind `dev`, and a winner may not fit it.

Copy the command over, so the Pi runs the one in this checkout:

```sh
on_pi 'mkdir -p ~/wording-loop-kit/patches'
to_pi scripts/wording-loop/wording_loop.py scripts/wording-loop/guard.py "${PI}:wording-loop-kit/"
```

## 2. Baseline

A baseline and its round keep the model server busy for an hour or more, so tell Darren before you start and pick a time he is not using Jarvis: his answers get slow, and his questions can leave listed ones without a verdict.

```sh
on_pi 'cd ~/wording-loop-kit; (setsid nohup python3 -B wording_loop.py baseline --repo ~/jarvis) > baseline.log 2>&1 < /dev/null &'
```

It builds from nothing and then takes about 17 minutes. A round must have the baseline's commit and calendar day, so start well before midnight.

The wrapper gives up after 300 s, so look every few minutes rather than waiting inside one call:

```sh
on_pi 'kill -0 "$(cat ~/jarvis/data/wording-loop/lock)" 2>/dev/null && echo running || echo ended; tail -n 3 ~/wording-loop-kit/baseline.log'
```

Once it has ended, `cat` the log: it ends with the report. To stop a run early: `on_pi 'kill "$(cat ~/jarvis/data/wording-loop/lock)"'`.

## 3. Pick the weak spot

One open question, or one group that fails the same way. Read what the model called and said, then the text that should have steered it and the `///` comments above it, which record what already failed. `src/tools/CLAUDE.md` holds the lessons on tool descriptions.

If the report says to stop (nothing open is wrong), tell Darren that the list needs harder questions, and stop.

## 4. Write the wordings

Each patch tries one idea, different from the others. Keep texts short: the model reads about 58 tokens a second.

In the worktree, for each: edit, `git diff > <scratchpad>/<name>.patch`, `git checkout -- .`. Then, for all of them:

```sh
python3 -B scripts/wording-loop/wording_loop.py check <scratchpad>/*.patch --repo <scratchpad>/wording
```

Done when every patch is accepted. Change a refused wording to fit; the guard stays as it is.

## 5. Run the round

```sh
to_pi <scratchpad>/<name>.patch ... "${PI}:wording-loop-kit/patches/"
on_pi 'cd ~/wording-loop-kit; (setsid nohup python3 -B wording_loop.py round patches/<name>.patch ... --repo ~/jarvis) > round.log 2>&1 < /dev/null &'
```

One build from nothing, then about 20 minutes per patch. Poll as above with `round.log`.

## 6. Read the result

- `KEPT`, and `winner:` names the best of those kept.
- `NOT KEPT: lost N`: a lost open question shows what the wording broke. A lost kept-apart one shows only that it went too far for something you cannot see.
- `NOT SCORED`: the reason is beside it. No verdict on the wording.
- A gain marked "right once before already" is weak: that question varies by itself. Say so to Darren.
- "right before and undecided now" above 0 may hide a loss. Say so too.

Run another round from what you learned, with the same baseline. Stop when a wording is kept, or after two rounds with none, or when your ideas only repeat earlier ones.

## 7. Hand over to Darren

Apply the winner to the `dev` checkout (`git apply <name>.patch`), run `cargo fmt --all` if it changed a Rust text, and run `scripts/verify.sh`: the Pi compiled no tests, and a test may pin the old text. Show Darren the diff, the report's lines for the winner and its baseline, and any test that needs the new text. Then **stop**: committing and deploying are his to decide.

Clean up after a round by hand: `on_pi 'rm -rf ~/wording-loop-kit'` and `git worktree remove <scratchpad>/wording`. The GEPA command cleans up by itself. Reports stay in `~/jarvis/data/wording-loop/` on the Pi.
