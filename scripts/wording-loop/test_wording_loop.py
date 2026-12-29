#!/usr/bin/env python3
"""Tests for wording_loop.py, on temporary git repositories: the rules on made-up
scores, the command with the pretend check, and the command with the real
model_check.py, a fake cargo, a fake Jarvis and a fake model server.

    python3 -B scripts/wording-loop/test_wording_loop.py
"""

import fcntl
import io
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from contextlib import redirect_stdout
from datetime import date, timedelta
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(REPO / "scripts" / "model-check"))
import guard  # noqa: E402
import model_check  # noqa: E402
import wording_loop as loop  # noqa: E402
from test_guard import make_patch, make_repo, quiet_git, replace, several  # noqa: E402
from test_model_check import FAKE_JARVIS, FakeModel  # noqa: E402

SCRIPT = HERE / "wording_loop.py"
PREAMBLE = "You are Jarvis, a cheeky voice assistant.\nAnswer in one short sentence.\n"
TOOL = 'pub const DESCRIPTION: &str = "Reads the clock of this Pi.";\npub const NAME: &str = "clock";\n'

# Ids that the fixed rule opens and keeps apart.
OPEN = [n for n in (f"Q{i}" for i in range(1, 60)) if not loop.is_kept_apart(n)][:8]
APART = [n for n in (f"Q{i}" for i in range(1, 60)) if loop.is_kept_apart(n)][:4]


def said(name, outcome="wrong"):
    return f"pretend answer {outcome} to {name}"


# The rules ---------------------------------------------------------------------


class Rules(unittest.TestCase):
    def test_a_question_has_a_verdict_only_with_one_from_every_run(self):
        cases = [
            (["right", "right"], "right"), (["right", "wrong"], "wrong"), (["wrong", "right"], "wrong"),
            (["wrong", "wrong"], "wrong"), (["right", "did_not_run"], "undecided"),
            (["wrong", "did_not_run"], "undecided"), (["did_not_run", "did_not_run"], "undecided"),
            (["right"], "undecided"),
        ]
        for outcomes, expected in cases:
            with self.subTest(outcomes=outcomes):
                self.assertEqual(loop.verdict(outcomes), expected)

    def test_keeping_needs_one_gained_and_none_lost(self):
        # before, after, gained, lost
        cases = [
            ("wrong", "right", True, False),
            ("right", "wrong", False, True),
            ("right", "right", False, False),
            ("wrong", "wrong", False, False),
            ("undecided", "right", False, False),
            ("undecided", "wrong", False, False),
            ("right", "undecided", False, False),
            ("wrong", "undecided", False, False),
        ]
        for before, after, gained, lost in cases:
            with self.subTest(before=before, after=after):
                found = loop.compare({"a": before}, {"a": after})
                self.assertEqual(found, (["a"] if gained else [], ["a"] if lost else []))
        for gained, lost, reason in [(["a"], [], None), ([], [], "nothing gained"),
                                     (["a", "b"], ["c"], "lost 1"), ([], ["c"], "lost 1")]:
            with self.subTest(gained=gained, lost=lost):
                self.assertEqual(loop.why_not_kept(gained, lost), reason)

    def test_the_best_gains_most_then_decides_most_then_says_least(self):
        def candidate(name, gained, undecided=0, added=0):
            return {"name": name, "gained": ["x"] * gained, "undecided": undecided, "added": added}

        cases = [
            ([candidate("a", 1), candidate("b", 2, undecided=3, added=500)], "b"),
            ([candidate("a", 1, undecided=1), candidate("b", 1, added=500)], "b"),
            ([candidate("a", 1, added=10), candidate("b", 1, added=-10)], "b"),
            ([candidate("a", 1), candidate("b", 1)], "a"),
        ]
        for candidates, name in cases:
            self.assertEqual(loop.best(candidates)["name"], name)
        self.assertIsNone(loop.best([]))

    def test_the_questions_kept_apart_are_fixed_and_about_a_quarter(self):
        for name, apart in [("K7", True), ("K9", True), ("T1", True), ("K1", False), ("P1", False)]:
            self.assertEqual(loop.is_kept_apart(name), apart, name)
        names = loop.read_questions(REPO / loop.QUESTIONS)
        share = sum(map(loop.is_kept_apart, names)) / len(names)
        self.assertGreater(share, 0.15)
        self.assertLess(share, 0.35)

    def test_at_most_three_questions_may_go_undecided(self):
        def score(undecided):
            return {f"q{i}": {"runs": ["right", "did_not_run" if i < undecided else "right"]}
                    for i in range(10)}

        loop.check_decided(score(3))
        with self.assertRaisesRegex(loop.NotScored, "4 questions"):
            loop.check_decided(score(4))

    def test_a_saved_run_holds_every_question_and_no_other(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "run.json"
            path.write_text(json.dumps({"model": "m", "questions": {"a": {}, "b": {}}}))
            self.assertEqual(loop.read_run(path, ["a", "b"])[0], "m")
            for expected in (["a", "b", "c"], ["a"]):
                with self.assertRaises(loop.NotScored):
                    loop.read_run(path, expected)
            path.write_text("{}")
            with self.assertRaises(loop.NotScored):
                loop.read_run(path, [])

    def test_a_round_is_compared_only_with_a_baseline_of_the_same_things(self):
        yesterday = (date.today() - timedelta(days=1)).isoformat()
        good = {"commit": "c", "model": "m", "day": date.today().isoformat(), "pretend": False,
                "questions": {"a": {"spec": "s", "runs": ["wrong", "wrong"]}}}
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "baseline.json"
            with self.assertRaisesRegex(loop.CannotRun, "no baseline"):
                loop.load_baseline(path, "c", False)
            path.write_text(json.dumps(good))
            self.assertEqual(loop.load_baseline(path, "c", False), ("m", good["questions"]))
            flaky_only = {"a": {"spec": "s", "runs": ["right", "right"]},
                          "b": {"spec": "s", "runs": ["did_not_run", "right"]}}
            for change, reason in [({"commit": "d"}, "another commit"), ({"pretend": True}, "a pretend run"),
                                   ({"day": yesterday}, "another day"),
                                   ({"questions": flaky_only}, "no wrong question")]:
                path.write_text(json.dumps(good | change))
                with self.subTest(change=change), self.assertRaisesRegex(loop.CannotRun, reason):
                    loop.load_baseline(path, "c", False)

    def test_the_calendar_build_still_fits_the_real_source(self):
        source = (REPO / loop.CALENDAR_SOURCE).read_text(encoding="utf-8")
        for real, fake in loop.CALENDAR_EDITS:
            self.assertEqual(source.count(real), 1, real)
        for _, fake in loop.CALENDAR_EDITS[:2]:
            self.assertTrue(fake.startswith(model_check.FAKE_GOOGLE_URL.decode()), fake)


# The command -------------------------------------------------------------------


class Checkout(unittest.TestCase):
    """A small repository with the files the command touches, as ~/jarvis has them."""

    questions = [{"id": name, "ask": f"question {name}?", "tool": None} for name in OPEN + APART]

    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="wording-test-")).resolve()
        self.addCleanup(shutil.rmtree, self.root)
        self.repo = self.root / "jarvis"
        make_repo(self.repo, {
            guard.PREAMBLE: PREAMBLE,
            "src/tools/clock.rs": TOOL,
            loop.CALENDAR_SOURCE: (REPO / loop.CALENDAR_SOURCE).read_text(encoding="utf-8"),
            loop.QUESTIONS: json.dumps(self.suite()),
            ".gitignore": "/data/\n.env\n__pycache__/\n",
        })
        self.start = self.state()

    def suite(self):
        return {"questions": self.questions}

    def state(self):
        """Everything of the real checkout that a run must leave alone."""
        return [quiet_git(self.repo, *args) for args in (
            ("rev-parse", "HEAD"), ("branch", "--all"), ("status", "--porcelain"), ("stash", "list"),
            ("worktree", "list"))]

    def patch(self, name, *edits):
        return str(make_patch(self.repo, self.root / f"{name}.patch", several(*edits)))

    def wording(self, name, text):
        return self.patch(name, replace(guard.PREAMBLE, "cheeky", text))

    def command(self, *args):
        return subprocess.run([sys.executable, "-B", str(SCRIPT), *args, "--repo", str(self.repo)],
                              capture_output=True, text=True, timeout=120)

    def assert_left_alone(self):
        self.assertEqual(self.state(), self.start)
        for suffix in ("-wording-loop", "-wording-loop-target"):
            self.assertFalse((self.root / f"jarvis{suffix}").exists(), suffix)

    def runs(self, mode):
        return sorted((self.repo / loop.DATA).glob(f"*-{mode}-*"))


class Pretend(Checkout):
    def setUp(self):
        super().setUp()
        self.script = self.root / "pretend.json"
        # Wrong at the start: two open questions, one kept apart, and a flaky one.
        self.before = {OPEN[0]: "wrong", OPEN[1]: "wrong", APART[0]: "wrong", OPEN[2]: "right wrong"}
        self.outcomes()

    def outcomes(self, **script):
        self.script.write_text(json.dumps({"baseline": self.before, **script}))

    def pretend(self, *args):
        return self.command(*args, "--pretend", str(self.script))

    def baseline(self):
        done = self.pretend("baseline")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        return done.stdout

    def test_a_baseline_and_a_round_keep_the_best_wording(self):
        better = {OPEN[2]: "right"}  # gains all four
        worse = self.before | {OPEN[0]: "right", APART[1]: "right wrong"}
        same = self.before
        small = self.before | {OPEN[0]: "right"}
        self.outcomes(better=better, worse=worse, same=same, small=small)
        first = self.baseline()
        self.assertIn(f"wrong: 3 open, 1 kept apart", first)
        self.assertIn(said(OPEN[0]), first)
        self.assertIn("PRETEND", first)

        patches = [self.wording(name, name) for name in ("small", "better", "worse", "same")]
        done = self.pretend("round", *patches)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        report = (self.runs("round")[0] / "report.txt").read_text()
        sections = dict(re.findall(r"== (\w+): (.*?)(?=\n== |\n\nwinner)", report, re.DOTALL))
        self.assertIn("\n== ", report)
        self.assertEqual({name: text.splitlines()[0] for name, text in sections.items()},
                         {"small": "KEPT", "better": "KEPT", "worse": "NOT KEPT: lost 1",
                          "same": "NOT KEPT: nothing gained"})
        self.assertIn(f"gained: open {OPEN[0]}, {OPEN[1]}, {OPEN[2]} (right once before already); "
                      "kept apart 1", sections["better"])
        self.assertIn("lost: open none; kept apart 1", sections["worse"])
        self.assertIn(said(OPEN[1]), sections["worse"])
        self.assertIn("winner: better", report)
        self.assertIn("Nothing was committed or deployed", report)
        winner = self.runs("round")[0] / "winner.patch"
        self.assertEqual(winner.read_bytes(), Path(patches[1]).read_bytes())
        self.assert_left_alone()

        # Nothing written down names a question kept apart, except the baseline's verdicts.
        shown = first + done.stdout + done.stderr + report
        for name in APART:
            self.assertNotRegex(shown, rf"\b{name}\b")
        for path in (self.repo / loop.DATA).rglob("*"):
            if path.is_file():
                for name in APART:
                    for outcome in ("right", "wrong"):
                        self.assertNotIn(said(name, outcome), path.read_text(), path)

    def test_nothing_wrong_means_nothing_to_gain(self):
        self.before = {}
        self.outcomes()
        self.assertIn("no wording can gain anything", self.baseline())
        done = self.pretend("round", self.wording("any", "dry"))
        self.assertEqual(done.returncode, 2, done.stdout)
        self.assertIn("no wrong question", done.stdout)
        self.assertNotIn("building", done.stdout)
        self.assert_left_alone()

    def test_a_round_needs_a_baseline_of_this_commit(self):
        patch = self.wording("any", "dry")
        done = self.pretend("round", patch)
        self.assertEqual(done.returncode, 2)
        self.assertIn("run `baseline` first", done.stdout)
        self.baseline()
        quiet_git(self.repo, "commit", "--quiet", "--allow-empty", "-m", "moved on")
        self.start = self.state()
        done = self.pretend("round", patch)
        self.assertEqual(done.returncode, 2)
        self.assertIn("another commit", done.stdout)
        self.assert_left_alone()

    def rewrite_baseline(self, change):
        path = self.repo / loop.DATA / "baseline.json"
        saved = json.loads(path.read_text())
        change(saved)
        path.write_text(json.dumps(saved))

    def test_a_score_of_another_model_or_question_is_not_compared(self):
        self.outcomes(any={OPEN[2]: "right"})
        patch = self.wording("any", "dry")
        for change, reason in [
            (lambda saved: saved.update(model="older"), "the model is not the baseline's"),
            (lambda saved: saved["questions"][OPEN[5]].update(spec="older"), "a question is not the baseline's"),
        ]:
            with self.subTest(reason=reason):
                self.baseline()
                self.rewrite_baseline(change)
                done = self.pretend("round", patch)
                self.assertIn(f"== any: NOT SCORED: {reason}", done.stdout)
                self.assertIn("winner: none", done.stdout)

    def in_process(self, *args):
        """The command in this process, so that a test can move the clock."""
        before = {n: signal.getsignal(n) for n in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)}
        output = io.StringIO()
        try:
            with redirect_stdout(output):
                code = loop.main([*args, "--repo", str(self.repo), "--pretend", str(self.script)])
        finally:
            for number, handler in before.items():
                signal.signal(number, handler)
        return code, output.getvalue()

    def test_a_score_from_another_day_is_not_compared(self):
        self.outcomes(late={OPEN[2]: "right"})
        self.baseline()
        patches = [self.wording("late", "dry"), self.wording("after", "wry")]
        tomorrow = date.today() + timedelta(days=1)

        class Clock(date):
            now = date.today()

            @classmethod
            def today(cls):
                return cls.now

        def score_then_midnight(*args):
            found = real_score(*args)
            Clock.now = tomorrow
            return found

        def midnight_while_scoring(*args, **kwargs):
            code = real_run(*args, **kwargs)
            Clock.now = tomorrow
            return code

        real_score, real_run = loop.Loop.score, loop.Steps.run
        for owner, name, moved, reason in [
            (loop.Loop, "score", score_then_midnight, "another day than the baseline's"),
            (loop.Steps, "run", midnight_while_scoring, "the day changed while it was scored"),
        ]:
            Clock.now = date.today()
            with self.subTest(reason=reason), mock.patch.object(loop, "date", Clock), \
                    mock.patch.object(owner, name, moved):
                code, output = self.in_process("round", *patches)
                self.assertEqual(code, 2, output)
                self.assertIn("== late: NOT SCORED:", output)
                self.assertIn(reason, output)
                self.assertIn("stopped early (1 of 2 scored): it is another day", output)
                self.assertNotIn("building after", output)
                self.assertIn("winner: none", output)
        self.assert_left_alone()

    def test_every_refused_patch_is_named_and_nothing_is_built(self):
        self.baseline()
        patches = [self.wording("fine", "dry"),
                   self.patch("renames", replace("src/tools/clock.rs", '"clock"', '"watch"')),
                   self.patch("cheats", replace(loop.QUESTIONS, "question", "easy question"))]
        done = self.pretend("round", *patches)
        self.assertEqual(done.returncode, 1, done.stdout)
        self.assertIn("renames: src/tools/clock.rs", done.stdout)
        self.assertIn("cheats: scripts/model-check/questions.json", done.stdout)
        self.assertNotIn("building", done.stdout)
        self.assert_left_alone()

    def test_a_patch_name_is_checked_before_anything_starts(self):
        self.baseline()
        patch = self.wording("fine", "dry")
        for names, reason in [(["a b"], "is named by"), (["baseline"], "is named by"),
                              (["twice", "twice"], "two patches are named")]:
            with self.subTest(names=names):
                paths = []
                for number, name in enumerate(names):
                    path = self.root / str(number) / f"{name}.patch"
                    path.parent.mkdir(exist_ok=True)
                    shutil.copy(patch, path)
                    paths.append(str(path))
                done = self.pretend("round", *paths)
                self.assertEqual(done.returncode, 2, done.stdout)
                self.assertIn(reason, done.stdout)

    def test_check_only_says_what_the_guard_would(self):
        fine = self.wording("fine", "dry")
        bad = self.patch("bad", replace("src/tools/clock.rs", '"clock"', '"watch"'))
        done = self.command("check", fine)
        self.assertEqual(done.returncode, 0, done.stdout)
        self.assertIn(f"accepted fine: {guard.PREAMBLE} (-3 characters)", done.stdout)
        done = self.command("check", fine, bad)
        self.assertEqual(done.returncode, 1)
        self.assertIn("refused bad:", done.stdout)
        self.assertFalse((self.repo / "data").exists())
        self.assert_left_alone()

    def test_a_wording_without_a_valid_score_is_not_kept(self):
        gains = {OPEN[2]: "right"}
        three = gains | {name: "did_not_run right" for name in OPEN[3:6]}
        four = gains | {name: "did_not_run right" for name in OPEN[3:7]}
        self.outcomes(three=three, four=four, missing=gains | {APART[1]: "missing"})
        self.baseline()
        done = self.pretend("round", *(self.wording(n, n) for n in ("four", "missing", "three")))
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("== four: NOT SCORED: 4 questions got no two verdicts", done.stdout)
        self.assertIn("== missing: NOT SCORED: 1 of 12 questions were not asked", done.stdout)
        self.assertIn("== three: KEPT", done.stdout)
        self.assertIn("right before and undecided now: 3", done.stdout)
        self.assertIn("winner: three", done.stdout)
        for name in APART:
            self.assertNotRegex(done.stdout, rf"\b{name}\b")

    def test_a_build_that_did_not_change_is_not_scored(self):
        gains = {OPEN[0]: "right"}
        self.outcomes(first=gains, again=gains)
        self.baseline()
        first = self.wording("first", "dry")
        again = self.root / "again.patch"
        shutil.copy(first, again)
        done = self.pretend("round", first, str(again))
        self.assertIn("== again: NOT SCORED: the build made the same program as first", done.stdout)
        self.assertNotIn("scoring again", done.stdout)

    def test_a_round_that_cannot_go_on_keeps_what_it_has_scored(self):
        self.outcomes(first={OPEN[2]: "right"}, fail="second")
        self.baseline()
        done = self.pretend("round", self.wording("first", "dry"), self.wording("second", "wry"),
                            self.wording("third", "sly"))
        self.assertEqual(done.returncode, 2, done.stdout)
        self.assertIn("== first: KEPT", done.stdout)
        self.assertIn("stopped early (1 of 3 scored): the model check could not run while scoring second: "
                      "model check: pretend failure", done.stdout)
        self.assertIn("winner: first", done.stdout)
        self.assertNotIn("third", done.stdout.replace(str(self.root), ""))
        self.assert_left_alone()

    def test_a_calendar_source_that_moved_on_stops_the_run(self):
        path = self.repo / loop.CALENDAR_SOURCE
        path.write_text(path.read_text().replace("constant(EVENTS_URL), true)", "events, true)"))
        quiet_git(self.repo, "commit", "--quiet", "-am", "moved")
        self.start = self.state()
        done = self.pretend("baseline")
        self.assertEqual(done.returncode, 2, done.stdout)
        self.assertIn("no longer fits the calendar build", done.stdout)
        self.assert_left_alone()

    def hang(self):
        """A baseline that stops in its first check; returns it and the check's pid."""
        self.outcomes(hang="baseline")
        running = subprocess.Popen(
            [sys.executable, "-B", str(SCRIPT), "baseline", "--repo", str(self.repo),
             "--pretend", str(self.script)],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        self.addCleanup(running.stdout.close)
        self.addCleanup(running.kill)
        pid_file = Path(f"{self.script}.pid")
        self.wait_until(lambda: pid_file.exists() and pid_file.read_text(), "the check never started")
        pid = int(pid_file.read_text())
        pid_file.unlink()
        return running, pid

    def wait_until(self, done, failure):
        deadline = time.monotonic() + 30
        while not done():
            self.assertLess(time.monotonic(), deadline, failure)
            time.sleep(0.05)

    def alive(self, pid):
        try:
            os.kill(pid, 0)
        except ProcessLookupError:
            return False
        return True

    def test_a_signal_ends_the_check_and_removes_the_scratch_checkout(self):
        for number in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP):
            with self.subTest(signal=number.name):
                running, check = self.hang()
                self.assertTrue((self.root / "jarvis-wording-loop").is_dir())
                running.send_signal(number)
                output = running.communicate(timeout=60)[0]
                self.assertEqual(running.returncode, 130, output)
                self.assertIn("wording loop: stopped", output)
                self.assertFalse(self.alive(check))
                self.assert_left_alone()

    def test_only_one_run_at_a_time(self):
        running, _check = self.hang()
        done = self.pretend("baseline")
        self.assertEqual(done.returncode, 2, done.stdout)
        self.assertIn("another run is going", done.stdout)
        self.assertTrue((self.root / "jarvis-wording-loop").is_dir(), "it removed the other run's work")
        lock = (self.repo / loop.DATA / "lock").read_text()
        self.assertEqual(int(lock), running.pid)
        running.terminate()
        running.communicate(timeout=60)

    def test_what_a_killed_run_left_is_removed_by_the_next(self):
        running, check = self.hang()
        running.kill()
        running.wait(timeout=30)
        self.assertTrue((self.root / "jarvis-wording-loop-target").is_dir())
        self.outcomes()
        # The check it left running still holds the lock.
        done = self.pretend("baseline")
        self.assertEqual(done.returncode, 2, done.stdout)
        self.assertIn("something it started still is", done.stdout)
        os.kill(check, signal.SIGKILL)
        self.wait_until(lambda: not self.alive(check), "the check did not die")
        self.baseline()
        self.assert_left_alone()

    def test_a_leftover_git_no_longer_knows_is_removed_too(self):
        for name in ("jarvis-wording-loop", "jarvis-wording-loop-target"):
            (self.root / name / "debris").mkdir(parents=True)
        self.baseline()
        self.assert_left_alone()

    def test_a_worktree_removed_by_hand_does_not_block_the_next_run(self):
        scratch = self.root / "jarvis-wording-loop"
        quiet_git(self.repo, "worktree", "add", "--quiet", "--detach", str(scratch))
        shutil.rmtree(scratch)
        self.baseline()
        self.assert_left_alone()


# With the real model check -----------------------------------------------------

# Stands in for `cargo build`: the "program" is the fake Jarvis of model_check's
# tests, carrying the addresses the source was built with. A preamble that says
# BETTER makes it answer better.
FAKE_CARGO = """#!{python}
import os, sys
from pathlib import Path

assert sys.argv[1:] == ["build", "--release", "--locked", "--offline", "-p", "jarvis"], sys.argv
addresses = [line for line in Path("{calendar}").read_text().splitlines()
             if line.startswith(("const TOKEN_URL", "const EVENTS_URL"))]
program = Path(os.environ["CARGO_TARGET_DIR"], "release", "jarvis")
program.parent.mkdir(parents=True, exist_ok=True)
jarvis = Path({jarvis!r}).read_text()
preamble = Path("{preamble}").read_text()
if "BETTER" in preamble:
    jarvis = jarvis.replace("print(text, flush=True)", "print(text.replace('Pariss', 'Paris'), flush=True)")
program.write_text("#!{python}\\n# " + "\\n# ".join(addresses) + "\\n# " + repr(preamble) + "\\n" + jarvis)
program.chmod(0o755)
"""


class RealCheck(Checkout):
    def suite(self):
        ask = {name: f"Where is {name}?" for name in (OPEN[0], APART[0], APART[1])}
        return {
            "facts": ["My cat is called Biscuit"],
            "events": [{"day": "tonight", "title": "Quiz night"}],
            "questions": [
                {"id": OPEN[0], "ask": ask[OPEN[0]], "tool": None, "has": ["\\bParis\\b"]},
                {"id": OPEN[1], "ask": "diary", "state": "calendar", "tool": None, "has": ["Quiz"]},
                {"id": OPEN[2], "ask": "hello", "state": "facts", "tool": None, "has": ["Hello"]},
                {"id": APART[0], "ask": ask[APART[0]], "tool": None, "has": ["\\bParis\\b"]},
                {"id": APART[1], "ask": ask[APART[1]], "tool": None, "has": ["never said"]},
            ],
        }

    def setUp(self):
        super().setUp()
        model = model_check.serve(FakeModel({
            f"Where is {OPEN[0]}?": ("Pariss, master.", None),
            f"Where is {APART[0]}?": ("Paris, master.", None),
            f"Where is {APART[1]}?": ("A secret answer.", None),
            "hello": ("Hello, master.", None),
        }))
        self.addCleanup(model.server_close)
        self.addCleanup(model.shutdown)
        shutil.copy(REPO / loop.CHECK_SCRIPT, self.repo / loop.CHECK_SCRIPT)
        quiet_git(self.repo, "add", "-A")
        quiet_git(self.repo, "commit", "--quiet", "-m", "the real model check")
        self.start = self.state()
        (self.repo / ".env").write_text(
            f"LOCAL_LLM_BASE_URL={model.url}/v1\nLOCAL_LLM_HEALTH_URL={model.url}/health\n"
            f"LOCAL_LLM_MODEL=a-model\nJARVIS_EMBEDDING_BASE_URL={model.url}\n"
            "JARVIS_EMBEDDING_MODEL=an-embedder\n")
        jarvis = self.root / "fake_jarvis.py"
        jarvis.write_text(FAKE_JARVIS)
        self.cargo = self.root / "cargo"
        self.cargo.write_text(FAKE_CARGO.format(
            python=sys.executable, calendar=loop.CALENDAR_SOURCE, preamble=guard.PREAMBLE,
            jarvis=str(jarvis)))
        self.cargo.chmod(0o755)
        self.temporary = self.root / "tmp"
        self.temporary.mkdir()

    def environment(self):
        env = {k: v for k, v in os.environ.items() if k not in model_check.SETTINGS}
        return env | {"TMPDIR": str(self.temporary), "NO_PROXY": "*"}

    def arguments(self, *args):
        return [sys.executable, "-B", str(SCRIPT), *args, "--repo", str(self.repo),
                "--cargo", str(self.cargo)]

    def real(self, *args):
        return subprocess.run(self.arguments(*args), env=self.environment(), capture_output=True,
                              text=True, timeout=180)

    def test_a_round_through_the_real_model_check(self):
        done = self.real("baseline")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("model a-model", done.stdout)
        self.assertIn("right: open 2/3, kept apart 1/2; undecided: 0", done.stdout)
        self.assertIn("said: Pariss, master.", done.stdout)

        done = self.real("round", self.wording("better", "BETTER"))
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("== better: KEPT", done.stdout)
        self.assertIn(f"gained: open {OPEN[0]}; kept apart 0", done.stdout)
        self.assertIn("winner: better", done.stdout)
        written = done.stdout + done.stderr + "".join(
            p.read_text() for p in (self.repo / loop.DATA).rglob("*") if p.is_file())
        self.assertNotIn("A secret answer", written)
        self.assertFalse(list(self.temporary.glob(model_check.TEMP_PREFIX + "*")))
        self.assert_left_alone()

    def test_a_build_that_fails_is_reported_and_leaves_nothing(self):
        self.cargo.write_text(f"#!{sys.executable}\nimport sys\nprint('error: no such thing')\nsys.exit(101)\n")
        done = self.real("baseline")
        self.assertEqual(done.returncode, 2, done.stdout)
        self.assertIn("the build failed", done.stdout)
        self.assertIn("error: no such thing", done.stdout)
        self.assert_left_alone()

    def test_stopping_the_run_also_stops_every_jarvis_the_check_started(self):
        suite = {"questions": [{"id": OPEN[0], "ask": "hang", "tool": None}]}
        (self.repo / loop.QUESTIONS).write_text(json.dumps(suite))
        quiet_git(self.repo, "commit", "--quiet", "-am", "one question that never ends")
        self.start = self.state()
        running = subprocess.Popen(self.arguments("baseline"), env=self.environment(),
                                   stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        self.addCleanup(running.stdout.close)
        self.addCleanup(running.kill)
        pids = self.root / "jarvis-wording-loop-target" / "release" / "pids"
        deadline = time.monotonic() + 30
        while not (pids.exists() and pids.read_text()):
            self.assertLess(time.monotonic(), deadline, "Jarvis never started the hanging question")
            time.sleep(0.05)
        started = [int(pid) for pid in pids.read_text().split()]
        running.send_signal(signal.SIGTERM)
        output = running.communicate(timeout=60)[0]
        self.assertEqual(running.returncode, 130, output)
        for pid in started:
            deadline = time.monotonic() + 10
            while True:
                try:
                    os.kill(pid, 0)
                except ProcessLookupError:
                    break
                self.assertLess(time.monotonic(), deadline, f"{pid} is still running")
                time.sleep(0.05)
        self.assertFalse(list(self.temporary.glob(model_check.TEMP_PREFIX + "*")))
        self.assert_left_alone()


class Lock(unittest.TestCase):
    def test_a_lock_another_process_holds_is_not_taken(self):
        with tempfile.TemporaryDirectory() as folder:
            held = os.open(Path(folder) / "lock", os.O_RDWR | os.O_CREAT)
            self.addCleanup(os.close, held)
            fcntl.flock(held, fcntl.LOCK_EX)
            with self.assertRaisesRegex(loop.CannotRun, "another run"):
                with loop.only_one(Path(folder), loop.Steps()):
                    pass


if __name__ == "__main__":
    unittest.main()
