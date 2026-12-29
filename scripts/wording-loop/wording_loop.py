#!/usr/bin/env python3
"""Score new wordings of what Jarvis tells its model, on the real model.

    python3 wording_loop.py check PATCH... [--repo DIR]     would the guard accept them?
    python3 wording_loop.py baseline [--repo DIR]           score the wording in use
    python3 wording_loop.py round PATCH... [--repo DIR]     build and score each patch

`baseline` and `round` run on the 8 GB Pi (standard library only). A round is
compared with the last baseline, so that one has to be of the same commit, model
and day. Each score is two runs of scripts/model-check/model_check.py on a build
made in a scratch worktree beside the checkout. Nothing is committed, pushed or
deployed, and the running Jarvis is left alone. About a quarter of the questions
are kept apart: the report and the logs hold only counts of them, and
baseline.json their verdicts, never an answer. `--pretend FILE` tries the whole
command without a build or a model. The skill .claude/skills/improve-wordings
says how to use it.
"""

import argparse
import contextlib
import fcntl
import hashlib
import json
import os
import re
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

REPO = HERE.parents[1]
DATA = "data/wording-loop"  # git-ignored
CHECK_SCRIPT = "scripts/model-check/model_check.py"
QUESTIONS = "scripts/model-check/questions.json"

# A win has to repeat.
RUNS = 2
# A question without two verdicts decides nothing, so a loss could hide in it. A
# healthy run of the list has none (92 of 92 on 2026-12-29, and model_check.py
# already asks a too slow question twice). Three allows for Darren asking the live
# Jarvis something meanwhile; more means the model server was not healthy, or the
# wording made it slow.
MAX_UNDECIDED = 3
KEPT_APART_ONE_IN = 4
BUILD_SECONDS = 3600
CHECK_SECONDS = 3600
# model_check.py needs a moment to stop its Jarvises and remove their folders.
STOP_SECONDS = 30

# The calendar questions only run on a build that asks model_check.py's fake
# Google (docs/agents/pi.md, the calendar build).
CALENDAR_SOURCE = "src/clients/google_calendar.rs"
CALENDAR_EDITS = (
    ("https://oauth2.googleapis.com/token", "http://127.0.0.1:8790/token"),
    ("https://www.googleapis.com/calendar/v3/calendars/primary/events", "http://127.0.0.1:8790/events"),
    ("constant(EVENTS_URL), true)", "constant(EVENTS_URL), false)"),
)


class CannotRun(Exception):
    """The run cannot start or go on, and no wording is to blame for that."""


class NotScored(Exception):
    """One wording got no valid score."""


class Stopped(Exception):
    """A signal asked the run to end."""


class RefusedPatches(Exception):
    """The guard did not accept a patch."""


def say(text):
    with contextlib.suppress(OSError):  # A dropped session has no output left.
        print(text, flush=True)


# The rules for a score ---------------------------------------------------------


def is_kept_apart(name):
    """The same questions on every run and machine, whatever else the list holds."""
    return int(hashlib.sha256(name.encode()).hexdigest(), 16) % KEPT_APART_ONE_IN == 0


def verdict(outcomes):
    """`right` needs every run right. Without a verdict from every run, nothing."""
    if len(outcomes) != RUNS or any(o not in ("right", "wrong") for o in outcomes):
        return "undecided"
    return "right" if all(o == "right" for o in outcomes) else "wrong"


def verdicts(score):
    return {name: verdict(question["runs"]) for name, question in score.items()}


def compare(before, after):
    """The ids gained and lost between two scores' verdicts."""
    gained = [n for n, now in after.items() if now == "right" and before[n] == "wrong"]
    lost = [n for n, now in after.items() if now == "wrong" and before[n] == "right"]
    return gained, lost


def why_not_kept(gained, lost):
    """None for a wording to keep: at least one gained and none lost, over all questions."""
    if lost:
        return f"lost {len(lost)}"
    if not gained:
        return "nothing gained"
    return None


def best(kept):
    """Most gained, then fewest undecided, then the shortest wording, then as given."""
    return max(kept, key=lambda c: (len(c["gained"]), -c["undecided"], -c["added"]), default=None)


def read_run(path, expected):
    """One saved run of model_check.py, holding every question of the list."""
    try:
        saved = json.loads(Path(path).read_text(encoding="utf-8"))
        model, questions = saved["model"], saved["questions"]
    except (OSError, ValueError, KeyError) as error:
        raise NotScored(f"the model check saved no result ({type(error).__name__})") from None
    if set(questions) != set(expected):
        missing = len(set(expected) - set(questions))
        raise NotScored(f"{missing} of {len(expected)} questions were not asked, "
                        f"and {len(set(questions) - set(expected))} unknown ones were")
    return model, questions


def combine(runs):
    """The runs of one wording, question by question."""
    score = {}
    for name, first in runs[0].items():
        if len({run[name]["spec"] for run in runs}) != 1:
            raise NotScored("a question changed between the two runs")
        score[name] = {
            "spec": first["spec"],
            "runs": [run[name]["outcome"] for run in runs],
            "seen": [{key: run[name].get(key) for key in ("called", "said", "note")} for run in runs],
        }
    return score


def check_decided(score):
    undecided = sum(v == "undecided" for v in verdicts(score).values())
    if undecided > MAX_UNDECIDED:
        raise NotScored(f"{undecided} questions got no two verdicts, and at most {MAX_UNDECIDED} may")


# The report --------------------------------------------------------------------


def split(names):
    """(open ids, how many are kept apart)."""
    apart = sum(map(is_kept_apart, names))
    return [n for n in names if not is_kept_apart(n)], apart


def listed(names, weak=()):
    open_ids, apart = split(names)
    shown = [f"{n} (right once before already)" if n in weak else n for n in open_ids]
    return f"open {', '.join(shown) or 'none'}; kept apart {apart}"


def totals(score):
    found = verdicts(score)
    open_ids = [n for n in found if not is_kept_apart(n)]
    apart_ids = [n for n in found if is_kept_apart(n)]
    right = [sum(found[n] == "right" for n in ids) for ids in (open_ids, apart_ids)]
    return (f"right: open {right[0]}/{len(open_ids)}, kept apart {right[1]}/{len(apart_ids)}; "
            f"undecided: {sum(v == 'undecided' for v in found.values())}")


def failures(score, asks):
    """What was said, for the open questions that were not right. Never for the others."""
    lines = []
    for name, found in verdicts(score).items():
        if found == "right" or is_kept_apart(name):
            continue
        lines.append(f"  {name} ({found}) {asks[name]}")
        for number, (outcome, seen) in enumerate(zip(score[name]["runs"], score[name]["seen"]), 1):
            if outcome == "right":
                lines.append(f"    run {number}: right")
            elif outcome == "wrong":
                calls = "; ".join(f"{tool} {args}" for tool, args in seen["called"] or [])
                said = " / ".join((seen["said"] or "").splitlines())[:200]
                lines.append(f"    run {number}: called {calls or 'nothing'}")
                lines.append(f"      said: {said}")
                if seen["note"]:
                    lines.append(f"      note: {seen['note']}")
            else:
                lines.append(f"    run {number}: no verdict ({seen['note']})")
    return lines


def heading(mode, commit, model, pretend, asks):
    open_ids, apart = split(list(asks))
    lines = [f"wording loop {mode}: commit {commit[:12]}, model {model}, {date.today().isoformat()}",
             f"{len(asks)} questions: {len(open_ids)} open, {apart} kept apart"]
    if pretend:
        lines.insert(0, "PRETEND: nothing was built and no model was asked.")
    return lines


def baseline_advice(score):
    wrong = [n for n, v in verdicts(score).items() if v == "wrong"]
    open_ids, apart = split(wrong)
    if not wrong:
        return ["No question is wrong, so no wording can gain anything. Stop here: harder "
                "made-up questions are needed first."]
    if not open_ids:
        return [f"No open question is wrong, only {apart} kept apart, which are not shown. "
                "There is nothing to aim a wording at: stop here."]
    return [f"wrong: {len(open_ids)} open, {apart} kept apart"]


def candidate_lines(candidate, asks):
    title = f"== {candidate['name']}: "
    if candidate["failed"]:
        return ["", f"{title}NOT SCORED: {candidate['failed']}"]
    reason = why_not_kept(candidate["gained"], candidate["lost"])
    # A question that varies by itself is a weak gain, so the open ones are marked.
    flaky = {n for n, q in candidate["before"].items() if "right" in q["runs"]}
    gained = listed(candidate["gained"], flaky)
    found = verdicts(candidate["score"])
    hidden = sum(found[n] == "undecided" and verdict(candidate["before"][n]["runs"]) == "right"
                 for n in found)
    return [
        "",
        title + (f"NOT KEPT: {reason}" if reason else "KEPT"),
        f"  wording: {candidate['added']:+d} characters",
        f"  {totals(candidate['score'])}",
        f"  gained: {gained}",
        f"  lost: {listed(candidate['lost'])}",
        f"  undecided: {listed([n for n, v in found.items() if v == 'undecided'])}; "
        f"right before and undecided now: {hidden}",
        *failures(candidate["score"], asks),
    ]


# The scratch checkout ----------------------------------------------------------


class Scratch:
    """The one worktree and the one build directory, beside the real checkout."""

    def __init__(self, repo):
        self.repo = repo
        self.worktree = repo.parent / f"{repo.name}-wording-loop"
        self.target = repo.parent / f"{repo.name}-wording-loop-target"
        self.results = self.target / "results"  # holds every answer, so never kept
        self.program = self.target / "release" / "jarvis"

    def remove(self):
        """Also what a killed run left, whether git still knows the worktree or not."""
        with contextlib.suppress(guard.Refused):  # Git does not know it.
            guard.git(self.repo, "worktree", "remove", "--force", "--force", str(self.worktree))
        for folder in (self.worktree, self.target):
            shutil.rmtree(folder, ignore_errors=True)

    def create(self, commit):
        guard.git(self.repo, "worktree", "add", "--quiet", "--detach", str(self.worktree), commit)
        self.results.mkdir(parents=True)

    def reset(self):
        # Without its own .git file, git would act on whatever repository is above.
        if not (self.worktree / ".git").is_file():
            raise CannotRun(f"{self.worktree} is no longer a worktree")
        guard.git(self.worktree, "reset", "--quiet", "--hard")
        guard.git(self.worktree, "clean", "--quiet", "-fdx")

    def point_calendar_at_the_fake(self):
        path = self.worktree / CALENDAR_SOURCE
        source = path.read_text(encoding="utf-8")
        for real, fake in CALENDAR_EDITS:
            if source.count(real) != 1:
                raise CannotRun(f"{CALENDAR_SOURCE} no longer fits the calendar build (pi.md)")
            source = source.replace(real, fake)
        path.write_text(source, encoding="utf-8")


# Running the build and the check -----------------------------------------------


class Steps:
    """Runs one long program at a time, and ends it when a signal asks."""

    def __init__(self):
        self.child = None
        self.stopped = False
        self.lock = None  # Its descriptor, so a child left behind keeps the lock.

    def stop(self, *_signal):
        self.stopped = True
        self.end(signal.SIGTERM)

    def end(self, number):
        if self.child:
            with contextlib.suppress(ProcessLookupError, PermissionError):
                os.killpg(self.child.pid, number)

    def check(self):
        if self.stopped:
            raise Stopped

    def run(self, args, seconds, **options):
        """The program's exit code, or None when it ran too long."""
        self.check()
        self.child = subprocess.Popen(args, stdin=subprocess.DEVNULL, start_new_session=True,
                                      pass_fds=(self.lock,), **options)
        if self.stopped:  # The signal came before there was a child to tell.
            self.end(signal.SIGTERM)
        deadline, late, ending = time.monotonic() + seconds, False, None
        while self.child.poll() is None:
            now = time.monotonic()
            if not late and not self.stopped and now > deadline:
                late = True
                self.end(signal.SIGTERM)
            if (late or self.stopped) and ending is None:
                ending = now + STOP_SECONDS
            if ending is not None and now > ending:
                self.end(signal.SIGKILL)
            time.sleep(0.05)
        if late or self.stopped:
            self.end(signal.SIGKILL)  # What the program itself started.
        code, self.child = self.child.returncode, None
        self.check()
        return None if late else code


def last_lines(path, count):
    with contextlib.suppress(OSError):
        return "\n".join(path.read_text(errors="replace").strip().splitlines()[-count:])
    return ""


class Loop:
    """One run of the command: its checkout, its scratch copy and its folder."""

    def __init__(self, repo, arguments, steps, folder):
        self.repo = repo
        self.arguments = arguments
        self.steps = steps
        self.folder = folder
        self.scratch = Scratch(repo)

    def build(self, name):
        """Builds what the scratch worktree holds. Returns the program's hash."""
        self.scratch.point_calendar_at_the_fake()
        say(f"wording loop: building {name}")
        if self.arguments.pretend:
            self.pretend_build()
        else:
            cargo = Path(self.arguments.cargo).expanduser()
            env = {**os.environ, "CARGO_TARGET_DIR": str(self.scratch.target),
                   "PATH": f"{cargo.parent}{os.pathsep}{os.environ.get('PATH', '')}"}
            log = self.folder / f"build-{name}.log"
            with open(log, "wb") as output:
                try:
                    code = self.steps.run(
                        [str(cargo), "build", "--release", "--locked", "--offline", "-p", "jarvis"],
                        BUILD_SECONDS, cwd=self.scratch.worktree, env=env, stdout=output,
                        stderr=subprocess.STDOUT)
                except OSError as error:
                    raise CannotRun(f"cargo did not start: {error.strerror}") from None
            if code != 0:
                raise NotScored(f"the build failed (see {log}):\n{last_lines(log, 15)}")
        self.steps.check()
        try:
            return hashlib.sha256(self.scratch.program.read_bytes()).hexdigest()
        except OSError:
            raise NotScored("the build made no program") from None

    def pretend_build(self):
        """A "program" that changes exactly when the model's wording does."""
        sources = [self.scratch.worktree / guard.PREAMBLE]
        for folder in guard.RUST_FOLDERS:
            sources += sorted((self.scratch.worktree / folder).rglob("*.rs"))
        self.scratch.program.parent.mkdir(parents=True, exist_ok=True)
        self.scratch.program.write_bytes(b"".join(path.read_bytes() for path in sources))
        self.scratch.program.chmod(0o755)

    def ask(self, saved, program, expected, only=False):
        """One run of the model check. With `only`, it asks just the expected ids."""
        script = HERE / "pretend_check.py" if self.arguments.pretend else self.scratch.worktree / CHECK_SCRIPT
        env = dict(os.environ)
        if self.arguments.pretend:
            env["WORDING_LOOP_PRETEND"] = str(Path(self.arguments.pretend).resolve())
        errors = self.scratch.results / f"{saved}.log"
        # Its output names every failure, also of the questions kept apart.
        with open(errors, "wb") as output:
            code = self.steps.run(
                [sys.executable, "-B", str(script), str(program),
                 "--env", str(self.repo / ".env"), "--questions", str(self.scratch.worktree / QUESTIONS),
                 "--results", str(self.scratch.results), "--save", saved,
                 *(["--only", ",".join(expected)] if only else [])],
                CHECK_SECONDS, cwd=self.scratch.worktree, env=env,
                stdout=subprocess.DEVNULL, stderr=output)
        if code != 0:
            raise CannotRun(f"the model check could not run while scoring {saved.rsplit('-', 1)[0]}: "
                            f"{last_lines(errors, 3) or 'it ran too long'}")
        return read_run(self.scratch.results / f"{saved}.json", expected)

    def score(self, name):
        """Two runs of the model check on the program just built."""
        expected = read_questions(self.scratch.worktree / QUESTIONS)
        started, runs, models = date.today(), [], set()
        for run in range(1, RUNS + 1):
            say(f"wording loop: scoring {name}, run {run} of {RUNS}")
            model, found = self.ask(f"{name}-{run}", self.scratch.program, expected)
            models.add(model)
            runs.append(found)
        if date.today() != started:
            raise NotScored("the day changed while it was scored, and the made-up calendar with it")
        if len(models) != 1:
            raise NotScored("the model changed between the two runs")
        score = combine(runs)
        check_decided(score)
        return models.pop(), score

    def report(self, lines):
        text = "\n".join(lines) + "\n"
        (self.folder / "report.txt").write_text(text, encoding="utf-8")
        return text


def read_questions(path):
    """The list's ids with what each asks."""
    try:
        return {q["id"]: q["ask"] for q in json.loads(path.read_text(encoding="utf-8"))["questions"]}
    except (OSError, ValueError, KeyError) as error:
        raise CannotRun(f"could not read the question list: {type(error).__name__}") from None


# The baseline ------------------------------------------------------------------


def save_baseline(path, commit, model, pretend, score):
    saved = {"commit": commit, "model": model, "day": date.today().isoformat(), "pretend": pretend,
             "questions": {n: {"spec": q["spec"], "runs": q["runs"]} for n, q in score.items()}}
    partial = path.with_suffix(".partial")
    partial.write_text(json.dumps(saved, indent=1) + "\n", encoding="utf-8")
    partial.replace(path)


def load_baseline(path, commit, pretend):
    """The last baseline, if a round may be compared with it."""
    try:
        saved = json.loads(path.read_text(encoding="utf-8"))
        day, was_commit, was_pretend = saved["day"], saved["commit"], saved["pretend"]
        score = saved["questions"]
    except (OSError, ValueError, KeyError):
        raise CannotRun("there is no baseline: run `baseline` first") from None
    for differs, what in ((was_commit != commit, "another commit"),
                          (was_pretend != pretend, "a pretend run" if was_pretend else "a real run"),
                          (day != date.today().isoformat(), f"another day ({day})")):
        if differs:
            raise CannotRun(f"the baseline is of {what}: run `baseline` again")
    if "wrong" not in verdicts(score).values():
        raise CannotRun("the baseline has no wrong question, so no wording can gain anything")
    return saved["model"], score


# The commands ------------------------------------------------------------------


def head(repo):
    return guard.git(repo, "rev-parse", "HEAD").decode().strip()


def read_patches(paths):
    patches = {}
    for path in map(Path, paths):
        name = path.stem
        if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]*", name) or name == "baseline":
            raise CannotRun(f"{path.name}: a patch is named by letters, digits, '-' and '_'")
        if name in patches:
            raise CannotRun(f"two patches are named {name}")
        try:
            patches[name] = path.read_bytes()
        except OSError as error:
            raise CannotRun(f"could not read {path}: {error.strerror}") from None
    return patches


def guard_patches(repo, paths):
    """Checks every patch, so that one refusal does not hide the next."""
    checked, refused = {}, []
    for name, path in paths.items():
        try:
            checked[name] = guard.check_patch(repo, path)
        except guard.Refused as error:
            refused.append(f"{name}: {error}")
    return checked, refused


def check_command(repo, arguments):
    with tempfile.TemporaryDirectory(prefix="wording-patches-") as folder:
        paths = {}
        for name, data in read_patches(arguments.patches).items():
            paths[name] = Path(folder) / f"{name}.patch"
            paths[name].write_bytes(data)
        checked, refused = guard_patches(repo, paths)
    for name, (found, added) in checked.items():
        say(f"accepted {name}: {', '.join(c.path for c in found)} ({added:+d} characters)")
    for line in refused:
        say(f"refused {line}")
    return 1 if refused else 0


def baseline_command(loop):
    commit, scratch = head(loop.repo), loop.scratch
    scratch.create(commit)
    loop.build("baseline")
    model, score = loop.score("baseline")
    asks = read_questions(scratch.worktree / QUESTIONS)
    pretend = bool(loop.arguments.pretend)
    save_baseline(loop.repo / DATA / "baseline.json", commit, model, pretend, score)
    say(loop.report([*heading("baseline", commit, model, pretend, asks), totals(score),
                     *baseline_advice(score), *failures(score, asks)]))
    return 0


def round_command(loop):
    commit, scratch = head(loop.repo), loop.scratch
    pretend = bool(loop.arguments.pretend)
    # The copies are what is checked, applied and, for the winner, handed back.
    (loop.folder / "patches").mkdir()
    paths = {}
    for name, data in read_patches(loop.arguments.patches).items():
        paths[name] = loop.folder / "patches" / f"{name}.patch"
        paths[name].write_bytes(data)
    checked, refused = guard_patches(loop.repo, paths)
    if refused:
        raise RefusedPatches("\n".join(refused))
    model, before = load_baseline(loop.repo / DATA / "baseline.json", commit, pretend)
    day = date.today()  # The baseline's, as just checked.

    scratch.create(commit)
    asks = read_questions(scratch.worktree / QUESTIONS)
    if set(asks) != set(before):
        raise CannotRun("the baseline has other questions: run `baseline` again")
    top = [*heading("round", commit, model, pretend, asks), f"baseline: {totals(before)}"]
    try:
        built = {loop.build("the-wording-in-use"): "the wording in use"}
    except NotScored as error:
        raise CannotRun(str(error)) from None

    candidates, stopped_by = [], None
    for name, (found, added) in checked.items():
        candidate = {"name": name, "added": added, "failed": None, "before": before}
        try:
            if date.today() != day:  # Scoring the rest would be time wasted.
                raise CannotRun("it is another day than the baseline's: run `baseline` again")
            scratch.reset()
            guard.git(scratch.worktree, "apply", "--index", "--whitespace=nowarn", str(paths[name]))
            if guard.changes(scratch.worktree) != found:
                raise CannotRun(f"{name} did not give the files that were checked")
            digest = loop.build(name)
            if digest in built:
                raise NotScored(f"the build made the same program as {built[digest]}, so the "
                                "wording did not reach the program")
            built[digest] = name
            scored_by, score = loop.score(name)
            if date.today() != day:
                raise NotScored("it is another day than the baseline's: run `baseline` again")
            if scored_by != model:
                raise NotScored("the model is not the baseline's: run `baseline` again")
            if any(score[n]["spec"] != before[n]["spec"] for n in score):
                raise NotScored("a question is not the baseline's: run `baseline` again")
            gained, lost = compare(verdicts(before), verdicts(score))
            candidate.update(score=score, gained=gained, lost=lost,
                             undecided=sum(v == "undecided" for v in verdicts(score).values()))
        except NotScored as error:
            candidate["failed"] = str(error)
        except CannotRun as error:
            stopped_by = str(error)
            break
        candidates.append(candidate)
        loop.report([*top, *(line for c in candidates for line in candidate_lines(c, asks))])

    lines = [*top, *(line for c in candidates for line in candidate_lines(c, asks)), ""]
    if stopped_by:
        lines.append(f"The round stopped early ({len(candidates)} of {len(checked)} scored): {stopped_by}")
    winner = best([c for c in candidates
                   if not c["failed"] and why_not_kept(c["gained"], c["lost"]) is None])
    if winner:
        kept = loop.folder / "winner.patch"
        shutil.copyfile(paths[winner["name"]], kept)
        lines += [f"winner: {winner['name']} ({kept})",
                  "Nothing was committed or deployed. Darren decides."]
    else:
        lines.append("winner: none. The wording in use stays.")
    say(loop.report(lines))
    return 2 if stopped_by else 0


@contextlib.contextmanager
def only_one(data, steps):
    """One run at a time: of this command, or of anything an earlier one left running."""
    path = data / "lock"
    descriptor = os.open(path, os.O_RDWR | os.O_CREAT, 0o644)
    try:
        try:
            fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise CannotRun(f"another run is going, or something it started still is "
                            f"(its pid is in {path})") from None
        os.ftruncate(descriptor, 0)
        os.write(descriptor, f"{os.getpid()}\n".encode())
        steps.lock = descriptor
        yield
    finally:
        os.close(descriptor)


def run_command(repo, arguments, steps):
    data = repo / DATA
    data.mkdir(parents=True, exist_ok=True)
    with only_one(data, steps):
        stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
        folder = Path(tempfile.mkdtemp(prefix=f"{stamp}-{arguments.command}-", dir=data))
        loop = Loop(repo, arguments, steps, folder)
        loop.scratch.remove()  # What a killed run left.
        say(f"wording loop: writing to {folder}")
        try:
            return (round_command if arguments.command == "round" else baseline_command)(loop)
        except NotScored as error:
            raise CannotRun(str(error)) from None
        finally:
            loop.scratch.remove()


def parse_arguments(argv):
    shared = argparse.ArgumentParser(add_help=False)
    shared.add_argument("--repo", default=str(REPO), help="the checkout to start from")
    running = argparse.ArgumentParser(add_help=False, parents=[shared])
    running.add_argument("--cargo", default="~/.cargo/bin/cargo", help="cargo, not on the SSH PATH")
    running.add_argument("--pretend", metavar="FILE",
                         help="no build and no model: take the outcomes from this file")
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check", parents=[shared]).add_argument("patches", nargs="+")
    commands.add_parser("baseline", parents=[running])
    commands.add_parser("round", parents=[running]).add_argument("patches", nargs="+")
    return parser.parse_args(argv)


def main(argv=None):
    arguments = parse_arguments(argv)
    steps = Steps()
    for number in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        # Under nohup a hang-up stays ignored.
        if number != signal.SIGHUP or signal.getsignal(number) != signal.SIG_IGN:
            signal.signal(number, steps.stop)
    try:
        try:
            repo = Path(guard.git(arguments.repo, "rev-parse", "--show-toplevel").decode().strip())
        except guard.Refused:
            raise CannotRun(f"{arguments.repo} is not a git checkout") from None
        if arguments.command == "check":
            return check_command(repo, arguments)
        code = run_command(repo, arguments, steps)
        steps.check()
        say("wording loop: done" if code == 0 else "wording loop: ended early")
        return code
    except Stopped:
        say("wording loop: stopped")
        return 130
    except RefusedPatches as error:
        say(f"wording loop: refused\n{error}")
        return 1
    except (CannotRun, guard.Refused) as error:  # The latter: git itself failed.
        say(f"wording loop: {error}")
        return 2


if __name__ == "__main__":
    sys.exit(main())
