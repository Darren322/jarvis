#!/usr/bin/env python3
"""Let GEPA search for a better wording, and hand Darren at most one winner.

    python3 scripts/wording-loop/gepa_loop.py --aim J1,J2,J3,J4
    python3 scripts/wording-loop/gepa_loop.py --pretend FILE --writer "python3 pretend_writer.py"

Runs on the Mac, with gepa 0.1.4 in its own environment (requirements-gepa.txt).
GEPA picks which wording to build on. A writer (Claude Code without tools) writes
the next one, 01's guard judges it, and the 8 GB Pi asks the aimed questions once
(pi_worker.py). When the search ends, the best wordings get 01's own baseline and
round on real builds, and 01's rule names the winner. Nothing is committed,
pushed or deployed.

Questions kept apart are never asked by a try and never given to GEPA or the
writer. Nothing from the full score goes back to them.

To stop: create data/wording-loop/stop, or press Ctrl-C. Both end the run without
a full score. The report is in data/wording-loop/<stamp>-gepa-*/report.txt.
"""

import argparse
import contextlib
import functools
import importlib.metadata
import json
import os
import re
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from datetime import date, datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import guard  # noqa: E402
import pi_link  # noqa: E402
import pi_worker  # noqa: E402
import texts as wordings  # noqa: E402
import wording_loop as loop01  # noqa: E402

REPO = HERE.parents[1]
GEPA_VERSION = "0.1.4"
VENV = f"{loop01.DATA}/gepa-venv"  # git-ignored
# No tools, no session, none of this Mac's CLAUDE.md, skills or servers. The model
# and the effort are Darren's choice, so no account's own settings decide them.
WRITER = ("claude -p --model claude-opus-5-6 --effort medium --safe-mode --tools '' "
          "--strict-mcp-config --no-session-persistence --disable-slash-commands --output-format text")
WRITER_SECONDS = 300
MAX_WRITER_BYTES = 20_000
# A refusal goes back to the writer this often before GEPA's turn counts as used.
ATTEMPTS = 3
MAX_WRITER_FAILURES = 3
TRY_SECONDS = loop01.BUILD_SECONDS + loop01.CHECK_SECONDS
# Never given to a program that is not the SSH login.
SECRETS = ("JARVIS_PASS",)


class Ended(BaseException):
    """The search is over. Not an Exception, so that GEPA cannot swallow it."""

    def __init__(self, reason, *, score=False, code=0):
        super().__init__(reason)
        self.reason, self.score, self.code = reason, score, code


class Watch:
    """What can end the run while it waits."""

    def __init__(self, stop_file):
        self.stop_file = stop_file
        self.signalled = False
        self.deadline = None

    def signal(self, *_signal):
        self.signalled = True

    def halted(self):
        if self.signalled:
            return Ended("stopped by Ctrl-C or a signal", code=130)
        if self.stop_file.exists():
            return Ended("stopped by the stop file")
        return None

    def check(self):
        if ended := self.halted():
            raise ended
        if self.deadline is not None and time.monotonic() >= self.deadline:
            raise Ended("the time limit", score=True)


# The writer --------------------------------------------------------------------


class WriterFailed(Exception):
    pass


def write(command, prompt, check, seconds):
    """The writer's answer. Its prompt goes in on stdin, in an empty folder."""
    env = {k: v for k, v in os.environ.items()
           if k not in SECRETS and k not in ("CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT")}
    with tempfile.TemporaryDirectory(prefix="wording-writer-") as folder:
        given, answer, errors = (Path(folder) / name for name in ("in", "out", "err"))
        given.write_text(prompt, encoding="utf-8")
        empty = Path(folder) / "empty"
        empty.mkdir()
        with open(given, "rb") as stdin, open(answer, "wb") as stdout, open(errors, "wb") as stderr:
            try:
                child = subprocess.Popen(command, stdin=stdin, stdout=stdout, stderr=stderr, cwd=empty,
                                         env=env, start_new_session=True)
            except OSError as error:
                raise WriterFailed(f"{command[0]} did not start: {error.strerror}") from None
            try:
                deadline = time.monotonic() + seconds
                while child.poll() is None:
                    check()
                    if time.monotonic() > deadline:
                        raise WriterFailed(f"no answer within {seconds:.0f} s")
                    if answer.stat().st_size > MAX_WRITER_BYTES:
                        raise WriterFailed(f"it wrote more than {MAX_WRITER_BYTES} bytes")
                    time.sleep(0.05)
            finally:  # Also what it started itself.
                with contextlib.suppress(ProcessLookupError, PermissionError):
                    os.killpg(child.pid, signal.SIGKILL)
                child.wait()
        if child.returncode:
            raise WriterFailed(f"it ended with {child.returncode}: {loop01.last_lines(errors, 2)}")
        if answer.stat().st_size > MAX_WRITER_BYTES:
            raise WriterFailed(f"it wrote more than {MAX_WRITER_BYTES} bytes")
        written = answer.read_text(encoding="utf-8", errors="replace")
    if not written.strip():
        raise WriterFailed("it wrote nothing")
    return written


def longest(seed_text):
    """The model reads about 58 tokens a second, so a text may not grow much."""
    return len(seed_text) * 3 // 2 + 200


def prompt_for(name, text, limit, records, refusals):
    where = ("the system prompt" if name == wordings.PREAMBLE_NAME
             else f"a text in {name.partition(':')[0]} (a tool's description, result or note)")
    lines = [
        "You improve one text that a small local model (Gemma 4 E2B) reads inside Jarvis, a voice",
        "assistant. Reply with the whole new text and nothing else: no quotes, no code fence, no comment.",
        "",
        "Rules:",
        "- Change wording only. Keep every {placeholder} and every brace as it is.",
        f"- Keep it about as short as it is. More than {limit} characters is refused.",
        "- Do not copy a question below or write its answer into the text: say the general rule.",
        "",
        f"The text is {where}. As it is now:",
        "<<<",
        text,
        ">>>",
        "",
        "What the model did with it, one question a line. `failed` names what was wrong: the tool it",
        "called, the arguments, or the answer.",
        *(json.dumps(record, ensure_ascii=False) for record in records),
    ]
    if refusals:
        lines += ["", "Texts refused before, and why:", *(f"- {reason}" for reason in refusals)]
    return "\n".join(lines) + "\n"


def record(ask, result):
    """One question, as the writer sees it."""
    if result["outcome"] == "right":
        return {"question": ask, "right": True}
    return {
        "question": ask,
        "failed": [part for part in ("tool", "args", "answer") if result.get(part) is False],
        "called": [f"{tool} {args}" for tool, args in result.get("called") or []],
        "said": (result.get("said") or "")[:300],
        "note": result.get("note") or "",
    }


# What GEPA drives --------------------------------------------------------------


def unswallowed(method):
    """GEPA logs and goes on when these two raise, so a fault here ends the run."""

    @functools.wraps(method)
    def call(*args):
        try:
            return method(*args)
        except Exception as error:
            raise Ended(f"{type(error).__name__}: {error}", code=2) from error

    return call


class Search:
    """GEPA's adapter and writer, and the journal of every wording tried."""

    propose_new_texts = None  # GEPA reads it, and takes its proposals from `propose`.

    def __init__(self, texts, asks, session, writer, folder, on_change):
        self.texts, self.asks, self.session, self.writer = texts, asks, session, writer
        self.folder, self.on_change = folder, on_change
        self.tries = {}  # candidate -> its journal entry, the seed first
        self.refusals = []
        self.rounds = self.writer_failures = 0

    @staticmethod
    def key(candidate):
        return tuple(sorted(candidate.items()))

    def entry(self, candidate):
        key = self.key(candidate)
        if key not in self.tries:
            name = f"try-{len(self.tries)}" if self.tries else "seed"
            patch = self.texts.patch(candidate)
            if patch:
                (self.folder / "patches" / f"{name}.patch").write_text(patch, encoding="utf-8")
            self.tries[key] = {
                "name": name, "patch": patch, "results": {}, "how": [], "seconds": 0, "failed": None,
                "added": self.texts.check(patch) if patch else 0,
                "changed": [n for n, text in candidate.items() if text != self.texts.seed[n]],
            }
        return self.tries[key]

    def measure(self, candidate, ids):
        """The results for `ids`, asking only what this wording was not asked yet."""
        entry = self.entry(candidate)
        missing = [name for name in ids if name not in entry["results"]]
        if missing:
            self.ask(entry, missing)
        return {name: entry["results"][name] for name in ids}, len(missing)

    def ask(self, entry, ids):
        request = {"name": entry["name"], "patch": entry["patch"], "ids": ids}
        reply = self.session.ask(request, TRY_SECONDS)
        if "error" in reply:
            raise Ended(f"the Pi could not go on: {reply['error']}", code=2)
        if "failed" in reply:
            entry["failed"] = reply["failed"]
            entry["results"].update({n: {"outcome": "not_built", "note": reply["failed"]} for n in ids})
        else:
            results = reply["questions"]
            if set(results) != set(ids):
                raise Ended("the Pi answered other questions than asked", code=2)
            entry["results"].update(results)
            entry["how"].append(reply["how"])
            entry["seconds"] += reply["seconds"]
            silent = sum(r["outcome"] == "did_not_run" for r in results.values())
            if silent * 2 > len(ids):
                self.on_change()
                raise Ended(f"{silent} of {len(ids)} questions got no verdict: is the model server "
                            "healthy?", code=2)
        self.on_change()

    def evaluate(self, batch, candidate, capture_traces=False):
        from gepa.core.adapter import EvaluationBatch

        results, asked = self.measure(candidate, list(batch))
        return EvaluationBatch(
            outputs=[results[name].get("said", "") for name in batch],
            scores=[float(results[name]["outcome"] == "right") for name in batch],
            trajectories=[{"id": name, **results[name]} for name in batch] if capture_traces else None,
            num_metric_calls=asked)

    @unswallowed
    def make_reflective_dataset(self, candidate, eval_batch, components_to_update):
        records = [record(self.asks[t["id"]], t) for t in eval_batch.trajectories
                   if t["outcome"] != "did_not_run"]  # No verdict is not a failure.
        return {name: records for name in components_to_update}

    def refusal(self, name, child):
        """Why a proposed wording is not tried, or None."""
        limit = longest(self.texts.seed[name])
        if len(child[name]) > limit:
            return f"it has {len(child[name])} characters and at most {limit} are allowed"
        try:
            patch = self.texts.patch(child)
            if not patch or self.key(child) in self.tries:
                return "this text was tried already"
            self.texts.check(patch)
        except guard.Refused as error:
            return str(error)
        return None

    @unswallowed
    def propose(self, candidate, reflective_dataset, components_to_update):
        proposed = {}
        for name in components_to_update:
            self.rounds += 1
            for attempt in range(1, ATTEMPTS + 1):
                prompt = prompt_for(name, candidate[name], longest(self.texts.seed[name]),
                                    reflective_dataset.get(name, []), self.refusals[-ATTEMPTS:])
                (self.folder / "prompts" / f"{self.rounds}-{attempt}.txt").write_text(prompt, "utf-8")
                try:
                    written = self.writer(prompt)
                except WriterFailed as error:
                    self.writer_failures += 1
                    loop01.say(f"wording loop: the writer failed: {error}")
                    if self.writer_failures >= MAX_WRITER_FAILURES:
                        raise Ended(f"the writer does not work: {error}", score=True, code=2) from None
                    break
                self.writer_failures = 0
                text = wordings.tidy(candidate[name], written)
                reason = self.refusal(name, {**candidate, name: text})
                if reason is None:
                    proposed[name] = text
                    break
                self.refusals.append(reason)
                loop01.say(f"wording loop: refused ({attempt} of {ATTEMPTS}): {reason}")
                self.on_change()
        return proposed

    # What the journal says -----------------------------------------------------

    def right(self, entry, aims):
        return sum(entry["results"].get(n, {}).get("outcome") == "right" for n in aims)

    def lost(self, entry):
        """What the seed had right and this wording got wrong. No verdict is no loss."""
        seed = next(iter(self.tries.values()))["results"]
        return [n for n, r in entry["results"].items()
                if seed.get(n, {}).get("outcome") == "right" and r["outcome"] == "wrong"]

    def finalists(self, aims, count):
        """The wordings worth a full score: more aimed questions right, none of the seed's lost."""
        if not self.tries:
            return []
        seed, *others = self.tries.values()
        better = [t for t in others if not t["failed"] and not self.lost(t)
                  and self.right(t, aims) > self.right(seed, aims)]
        return sorted(better, key=lambda t: (-self.right(t, aims), t["added"]))[:count]


class FileLog:
    def __init__(self, path):
        self.path = path

    def log(self, message):
        with open(self.path, "a", encoding="utf-8") as log:
            log.write(f"{message}\n")


def optimize(search, aims, arguments, watch):
    """Runs GEPA until a limit. Returns which one ended it."""
    from gepa import optimize as gepa_optimize
    from gepa.utils import (
        FileStopper,
        MaxCandidateProposalsStopper,
        NoImprovementStopper,
        ScoreThresholdStopper,
        TimeoutStopCondition,
    )

    ended = []

    def named(reason, stopper):
        def stop(state):
            if not stopper(state):
                return False
            ended.append(reason)
            return True

        return stop

    gepa_optimize(
        seed_candidate=dict(search.texts.seed),
        trainset=list(aims),
        adapter=search,
        custom_candidate_proposer=search.propose,
        reflection_minibatch_size=len(aims),  # Every aimed question, each time.
        stop_callbacks=[
            named("every aimed question is right", ScoreThresholdStopper(1.0)),
            named(f"the limit on tries ({arguments.tries})", MaxCandidateProposalsStopper(arguments.tries)),
            named(f"no improvement in {arguments.patience} tries", NoImprovementStopper(arguments.patience)),
            named("the time limit", TimeoutStopCondition(max(0, watch.deadline - time.monotonic()))),
            named("stopped by the stop file", FileStopper(str(watch.stop_file))),
            named("stopped by Ctrl-C or a signal", lambda _state: watch.signalled),
        ],
        logger=FileLog(search.folder / "gepa.log"),
        skip_perfect_score=True,
        perfect_score=1.0,
        use_wandb=False,
        use_mlflow=False,
        display_progress_bar=False,
        track_best_outputs=False,
        raise_on_exception=True,
    )
    return ended[0] if ended else "GEPA ended"


# The run -----------------------------------------------------------------------


class Run:
    """One run of the command: its folder, what it knows so far, and its report."""

    def __init__(self, arguments, repo, folder):
        self.arguments, self.repo, self.folder = arguments, repo, folder
        self.watch = Watch(repo / loop01.DATA / "stop")
        self.started = time.monotonic()
        self.search = self.commit = None
        self.head, self.aims, self.scored, self.ending = [], [], [], []

    def report(self):
        lines = [*self.head]
        if self.aims:
            lines.append(f"aimed: {', '.join(self.aims)} (asked once by each try)")
        search = self.search
        if search and search.tries:
            seed, *others = search.tries.values()
            if self.aims:
                lines.append(f"seed: {search.right(seed, self.aims)}/{len(self.aims)} aimed right")
            for entry in others:
                title = (f"{entry['name']}: {', '.join(entry['changed'])} {entry['added']:+d} characters"
                         f", {', '.join(entry['how']) or 'not asked'}, {entry['seconds']:.0f} s")
                if entry["failed"]:
                    lines.append(f"{title}: NOT SCORED: {entry['failed']}")
                    continue
                gained = [n for n in self.aims if entry["results"].get(n, {}).get("outcome") == "right"
                          and seed["results"].get(n, {}).get("outcome") != "right"]
                lines.append(f"{title}: {search.right(entry, self.aims)}/{len(self.aims)} aimed right; "
                             f"gained {', '.join(gained) or 'none'}; "
                             f"lost {', '.join(search.lost(entry)) or 'none'}")
            lines += [f"refused: {reason}" for reason in search.refusals]
        lines += [*self.scored, *self.ending, f"took {(time.monotonic() - self.started) / 60:.1f} min"]
        text = "\n".join(lines) + "\n"
        (self.folder / "report.txt").write_text(text, encoding="utf-8")
        return text


def password():
    """JARVIS_PASS from the environment, or from the checkout's .env."""
    if value := os.environ.get("JARVIS_PASS"):
        return value
    with contextlib.suppress(OSError):
        for line in (REPO / ".env").read_text(encoding="utf-8").splitlines():
            if line.startswith("JARVIS_PASS="):
                return line.partition("=")[2]
    raise loop01.CannotRun("JARVIS_PASS is not set, and .env does not hold it")


def connect(run, home):
    """The link to the Pi, and where the checkout is there."""
    arguments = run.arguments
    if arguments.pretend and not arguments.wrapper:
        return pi_link.Local(home), arguments.pi_repo or str(run.repo)
    env = {**os.environ, "JARVIS_PASS": password()}
    wrapper = arguments.wrapper or REPO / "scripts" / "pi" / "ssh.exp"
    link = pi_link.Ssh(wrapper, arguments.host, arguments.ssh_option, env)
    return link, arguments.pi_repo or "jarvis"


def session(run, link, mode, pi_repo):
    arguments = run.arguments
    passed = ["--cargo", arguments.cargo]
    if arguments.pretend:
        passed += ["--pretend", str(Path(arguments.pretend).resolve())]
    return pi_link.Session(link, mode, pi_repo, passed, lease=arguments.lease, poll=arguments.poll,
                           check=run.watch.check)


def close(worker):
    if not worker.close():
        loop01.say(f"wording loop: the Pi could not be reached to clean up. Its worker stops by "
                   f"itself within {worker.lease:.0f} s.")


def search_phase(run, link, pi_repo, texts, asks, open_asks):
    """Returns the Ended that cut the search short, or None."""
    arguments = run.arguments
    command = shlex.split(arguments.writer)
    worker = session(run, link, "tries", pi_repo)
    writer = functools.partial(write, command, check=run.watch.check, seconds=WRITER_SECONDS)
    search = run.search = Search(texts, asks, worker, writer, run.folder, run.report)
    run.watch.deadline = run.started + arguments.minutes * 60
    try:
        loop01.say("wording loop: starting on the Pi (the first build there is from nothing)")
        worker.start()
        ready = worker.reply(loop01.BUILD_SECONDS)
        if "error" in ready:
            raise Ended(f"the Pi could not start: {ready['error']}", code=2)
        if ready["commit"] != run.commit:
            raise Ended("the checkout on the Pi moved to another commit", code=2)
        aims = arguments.aim.split(",") if arguments.aim else list(open_asks)
        results, _asked = search.measure(dict(texts.seed), aims)
        if not arguments.aim:
            aims = [n for n in aims if results[n]["outcome"] == "wrong"]
        run.aims = aims
        run.report()
        if not any(results[n]["outcome"] == "wrong" for n in aims):
            run.ending.append("search ended: no aimed question is wrong, so no wording can gain "
                              "anything. Harder made-up questions are needed.")
            return None
        reason = optimize(search, aims, arguments, run.watch)
        run.ending.append(f"search ended: {reason}")
        ended = run.watch.halted()
        return ended
    finally:
        close(worker)


def full_score(run, link, pi_repo, finalists):
    """01's baseline and round on real builds. Nothing of it goes back to GEPA."""
    worker = session(run, link, "full", pi_repo)
    patches = {entry["name"]: run.folder / "patches" / f"{entry['name']}.patch" for entry in finalists}
    loop01.say(f"wording loop: full score of {', '.join(patches)} "
               "(01's baseline and round: about 20 minutes a wording, and some 35 before them)")
    try:
        worker.start(patches.values())
        printed = worker.reply((len(patches) + 1) * (loop01.BUILD_SECONDS + 2 * loop01.CHECK_SECONDS))
    finally:
        close(worker)
    if "error" in printed:
        raise loop01.CannotRun(f"the full score could not run: {printed['error']}")
    run.scored += ["", "== full score: 01's baseline and round, on real builds ==",
                   printed.get("baseline", "").strip(), "", printed.get("round", "").strip()]
    winner = re.search(r"^winner: (\S+) \(", printed.get("round", ""), re.MULTILINE)
    if winner and winner[1] in patches:
        kept = run.folder / "winner.patch"
        shutil.copyfile(patches[winner[1]], kept)
        return f"winner: {winner[1]} ({kept})"
    if not re.search(r"^winner: none", printed.get("round", ""), re.MULTILINE):
        raise loop01.CannotRun("the full score did not reach a result")
    return "winner: none. The wording in use stays."


def search_and_score(run, home):
    arguments = run.arguments
    link, pi_repo = connect(run, home)
    run.commit = link.run(f"git -C {pi_link.remote_path(pi_repo)} rev-parse HEAD").strip()
    with tempfile.TemporaryDirectory(prefix="wording-gepa-texts-") as scratch:
        try:
            texts = wordings.Texts(run.repo, run.commit, arguments.text or [wordings.PREAMBLE_NAME], scratch)
        except (wordings.Unknown, guard.Refused) as error:
            raise loop01.CannotRun(str(error)) from None
        asks = loop01.read_questions(texts.clone / loop01.QUESTIONS)
        open_asks = pi_worker.visible(asks)
        if arguments.aim and (other := set(arguments.aim.split(",")) - set(open_asks)):
            raise loop01.CannotRun(f"{len(other)} of the aimed ids are not open questions of this list")
        run.head += [
            f"wording loop gepa: commit {run.commit[:12]}, {date.today().isoformat()}",
            f"texts GEPA may change: {', '.join(texts.seed)}",
            f"writer: {arguments.writer}",
            f"{len(asks)} questions: {len(open_asks)} a try may ask; the others are never asked by a "
            "try or given to GEPA or the writer",
        ]
        try:
            ended = search_phase(run, link, pi_repo, texts, asks, open_asks)
        except (Ended, pi_link.LinkError) as error:  # What was tried is still reported.
            ended = error if isinstance(error, Ended) else Ended(str(error), code=2)
            run.ending.append(f"search ended: {ended.reason}")
        searched = (time.monotonic() - run.started) / 60
        run.ending.append(f"search took {searched:.1f} min")
        better = run.search.finalists(run.aims, None)
        finalists = better[:arguments.finalists]
        names = ", ".join(entry["name"] for entry in better)
        run.watch.deadline = None
        if ended and not ended.score:
            if better:
                run.ending.append(f"not scored in full: {names} (patches in {run.folder / 'patches'})")
            run.ending.append("winner: none. Nothing was scored in full.")
            return ended.code
        if not finalists:
            run.ending.append(f"not scored in full, as asked: {names} (patches in {run.folder / 'patches'})"
                              if better else "winner: none. No try was better at the aimed questions.")
            return ended.code if ended else 0
        try:
            verdict = full_score(run, link, pi_repo, finalists)
        except (Ended, loop01.CannotRun, pi_link.LinkError) as error:
            names = ", ".join(entry["name"] for entry in finalists)
            run.ending += [f"the full score was cut short: {error}",
                           f"not scored in full: {names} (patches in {run.folder / 'patches'})",
                           "winner: none. Nothing was scored in full."]
            return error.code if isinstance(error, Ended) else 2
        run.ending += [verdict, "Nothing was committed or deployed. Darren decides."]
        return ended.code if ended else 0


def use_gepa():
    """Goes on in the environment that holds the pinned GEPA, or says how to make it."""
    try:
        if importlib.metadata.version("gepa") == GEPA_VERSION:
            return
    except importlib.metadata.PackageNotFoundError:
        pass
    python = REPO / VENV / "bin" / "python"
    if python.exists() and Path(sys.prefix).resolve() != (REPO / VENV).resolve():
        os.execv(python, [str(python), "-B", str(Path(__file__).resolve()), *sys.argv[1:]])
    sys.exit(f"wording loop: gepa {GEPA_VERSION} is not installed. Make its environment as "
             "scripts/wording-loop/requirements-gepa.txt says.")


def parse_arguments(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--aim", metavar="IDS", help="open questions to gain, such as J1,J2; "
                        "without it, every open question is asked once and the wrong ones are aimed at")
    parser.add_argument("--text", action="append", metavar="NAME", help="a text GEPA may change: "
                        "`preamble` (the default), or FILE:START for one literal of a tool; may repeat")
    parser.add_argument("--tries", type=int, default=8, help="limit on tries (default 8)")
    parser.add_argument("--minutes", type=float, default=90,
                        help="time limit of the search (default 90); the full score comes after it")
    parser.add_argument("--patience", type=int, default=4, help="tries without improvement (default 4)")
    parser.add_argument("--finalists", type=int, default=2,
                        help="wordings to score in full (default 2, 0 for none)")
    parser.add_argument("--writer", default=WRITER, metavar="CMD",
                        help="reads a prompt on stdin, prints the new text (default: Claude Code)")
    parser.add_argument("--repo", default=str(REPO), help="the checkout on this Mac")
    parser.add_argument("--host", default="darrenrasp@jarvis", help="the 8 GB Pi")
    parser.add_argument("--ssh-option", action="append", default=[], metavar="OPT", help="for ssh -o")
    parser.add_argument("--pi-repo", help="the checkout on the Pi (default: jarvis, from its home)")
    parser.add_argument("--cargo", default="~/.cargo/bin/cargo", help="cargo on the Pi")
    parser.add_argument("--pretend", metavar="FILE", help="no Pi, build or model: outcomes from FILE")
    parser.add_argument("--wrapper", help="in place of scripts/pi/ssh.exp")
    parser.add_argument("--lease", type=float, default=pi_worker.LEASE_SECONDS,
                        help="seconds without a word from the Mac before the Pi's worker ends")
    parser.add_argument("--poll", type=float, default=20, help="seconds between looks at the Pi")
    arguments = parser.parse_args(argv)
    if arguments.tries < 1 or arguments.patience < 1 or arguments.finalists < 0 or arguments.minutes < 0:
        parser.error("--tries and --patience are at least 1, --finalists and --minutes at least 0")
    return arguments


def main(argv=None):
    arguments = parse_arguments(argv)
    use_gepa()
    try:
        repo = Path(guard.git(arguments.repo, "rev-parse", "--show-toplevel").decode().strip())
    except guard.Refused:
        loop01.say(f"wording loop: {arguments.repo} is not a git checkout")
        return 2
    data = repo / loop01.DATA
    data.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    folder = Path(tempfile.mkdtemp(prefix=f"{stamp}-gepa-", dir=data))
    for name in ("patches", "prompts"):
        (folder / name).mkdir()
    run = Run(arguments, repo, folder)
    run.watch.stop_file.unlink(missing_ok=True)  # From an earlier run.
    for number in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        if number != signal.SIGHUP or signal.getsignal(number) != signal.SIG_IGN:
            signal.signal(number, run.watch.signal)
    if arguments.pretend:
        run.head.append("PRETEND: nothing was built and no model was asked.")
    loop01.say(f"wording loop: writing to {folder}\nwording loop: to stop, create {run.watch.stop_file}")
    code = 2
    try:
        with tempfile.TemporaryDirectory(prefix="wording-gepa-pretend-") as home:
            code = search_and_score(run, home)
    except (loop01.CannotRun, pi_link.LinkError, guard.Refused) as error:
        run.ending.append(f"the run could not go on: {error}")
    except Ended as error:
        run.ending.append(f"the run ended: {error.reason}")
        code = error.code
    except BaseException as error:  # A fault of this program still leaves a report.
        run.ending.append(f"the run broke: {type(error).__name__}: {error}")
        raise
    finally:
        loop01.say(run.report())
        loop01.say(f"wording loop: report in {folder / 'report.txt'}")
    return code


if __name__ == "__main__":
    sys.exit(main())
