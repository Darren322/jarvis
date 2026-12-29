---
name: improve-wordings
description: Improve what Jarvis tells its model (preamble, tool descriptions, tool results, notes after a prompt) by scoring new wordings on the real model on the Pi. Use when Jarvis picks the wrong tool or answers badly and wording might fix it, or when Darren asks for Jarvis to improve itself.
---

# Improve Jarvis's wordings

A **round**: you write 2 to 5 wordings as patches, the 8 GB Pi builds each and asks the real model the fixed question list twice, and a wording is **kept** when at least one question is gained and none is lost. Darren decides on every commit and deploy.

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

It builds from nothing and then takes about 13 minutes. A round must have the baseline's commit and calendar day, so start well before midnight.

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

One build from nothing, then about 14 minutes per patch. Poll as above with `round.log`.

## 6. Read the result

- `KEPT`, and `winner:` names the best of those kept.
- `NOT KEPT: lost N`: a lost open question shows what the wording broke. A lost kept-apart one shows only that it went too far for something you cannot see.
- `NOT SCORED`: the reason is beside it. No verdict on the wording.
- A gain marked "right once before already" is weak: that question varies by itself. Say so to Darren.
- "right before and undecided now" above 0 may hide a loss. Say so too.

Run another round from what you learned, with the same baseline. Stop when a wording is kept, or after two rounds with none, or when your ideas only repeat earlier ones.

## 7. Hand over to Darren

Apply the winner to the `dev` checkout (`git apply <name>.patch`) and run `scripts/verify.sh`: the Pi compiled no tests, and a test may pin the old text. Show Darren the diff, the report's lines for the winner and its baseline, and any test that needs the new text. Then **stop**: committing and deploying are his to decide.

Clean up: `on_pi 'rm -rf ~/wording-loop-kit'` and `git worktree remove <scratchpad>/wording`. Reports stay in `~/jarvis/data/wording-loop/` on the Pi.
