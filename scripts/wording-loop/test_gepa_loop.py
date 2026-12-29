#!/usr/bin/env python3
"""Tests for gepa_loop.py, pi_worker.py, pi_link.py and texts.py.

    python3 -B scripts/wording-loop/test_gepa_loop.py

The runs use the real GEPA (skipped without it, see requirements-gepa.txt), the
real worker and 01's real baseline and round, with a pretend writer, a pretend
model check and, for the connection, a fake ssh.exp. No Pi, model or network.
"""

import contextlib
import fcntl
import importlib.metadata
import json
import os
import shlex
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(REPO / "scripts" / "model-check"))
import gepa_loop  # noqa: E402
import guard  # noqa: E402
import model_check  # noqa: E402
import pi_link  # noqa: E402
import pi_worker  # noqa: E402
import texts as wordings  # noqa: E402
import wording_loop as loop01  # noqa: E402
from test_guard import make_repo, quiet_git  # noqa: E402
from test_model_check import FAKE_JARVIS, FakeModel  # noqa: E402


def gepa_python():
    """A Python that has the pinned GEPA, or None."""
    with contextlib.suppress(importlib.metadata.PackageNotFoundError):
        if importlib.metadata.version("gepa") == gepa_loop.GEPA_VERSION:
            return sys.executable
    python = REPO / gepa_loop.VENV / "bin" / "python"
    return str(python) if python.exists() else None


GEPA = gepa_python()
NEEDS_GEPA = unittest.skipIf(GEPA is None, f"gepa {gepa_loop.GEPA_VERSION} is not installed "
                             "(scripts/wording-loop/requirements-gepa.txt)")

PREAMBLE = "You are Jarvis, a cheeky voice assistant.\nAnswer in one short sentence.\n"
CLOCK = 'pub const DESCRIPTION: &str = "Reads the clock of this Pi in {zone}.";\n'
CLOCK_TEXT = "src/tools/clock.rs:Reads the clock"

OPEN = [n for n in (f"Q{i}" for i in range(1, 60)) if not loop01.is_kept_apart(n)][:5]
APART = [n for n in (f"Q{i}" for i in range(1, 60)) if loop01.is_kept_apart(n)][:3]
TWIN = OPEN[4]  # Open, but asks the same as a question kept apart.
AIMS = OPEN[:3]


def ask(name):
    if name in APART or name == TWIN:
        return f"SECRETASK {APART[0] if name == TWIN else name}?"
    return f"question {name}?"


QUESTIONS = [{"id": name, "ask": ask(name), "tool": None} for name in OPEN + APART]

# A writer that does what its plan says, one step a call, and keeps what it read.
WRITER = '''import json, os, sys, time
from pathlib import Path
folder = Path(sys.argv[1])
prompt = sys.stdin.read()
calls = len(list(folder.glob("prompt-*")))
(folder / f"prompt-{calls}").write_text(prompt)
(folder / "env").write_text(json.dumps(sorted(os.environ)))
plan = json.loads((folder / "plan.json").read_text())
step = plan[min(calls, len(plan) - 1)]
text = prompt.split("<<<\\n", 1)[1].split("\\n>>>", 1)[0]
if "touch" in step:
    Path(step["touch"]).write_text("")
time.sleep(step.get("sleep", 0))
for old, new in step.get("replace", []):
    text = text.replace(old, new)
if "add" in step:
    text += " " + step["add"].replace("N", str(calls))
print(text)
'''

# Stands in for scripts/pi/ssh.exp: the "Pi" is a folder of this machine.
FAKE_SSH = '''#!{python}
import os, shutil, subprocess, sys
from pathlib import Path
home, args = Path({home!r}), sys.argv[1:]
with open({log!r}, "a") as log:
    log.write(repr(args) + "\\n")
program, args = args[0], args[1:]
options = []
while args and args[0] == "-o":
    options.append(args[1])
    args = args[2:]
assert options[0] == "NumberOfPasswordPrompts=1", options
assert os.environ["JARVIS_PASS"] == "not-a-real-one"
assert "not-a-real-one" not in " ".join(sys.argv)
if Path({refuse!r}).exists():
    print("host's password: \\nPermission denied, please try again.")
    sys.exit(5)
if program == "scp" and args[-1].endswith("req.partial") and Path({flaky!r}).exists():
    Path({flaky!r}).unlink()
    print("ssh: connect to host jarvis port 22: Undefined error: 0")
    sys.exit(255)
if Path({dead!r}).exists():
    print("ssh: connect to host jarvis port 22: Operation timed out")
    sys.exit(255)
print("host's password: ", end="", flush=True)
if program == "scp":
    source, target = args
    shutil.copyfile(source, home / target.split(":", 1)[1])
else:
    host, command = args
    sys.exit(subprocess.run(["sh", "-c", command], cwd=home, env={{**os.environ, "HOME": str(home)}},
                            stdin=subprocess.DEVNULL).returncode)
'''

# Runs gepa_loop.py with the network shut, and records all that GEPA is given.
SPY = '''import json, sys
sys.path.insert(0, {here!r})
def shut(event, args):
    if event in ("socket.connect", "socket.getaddrinfo", "socket.sendto"):
        raise RuntimeError("this test has no network: " + event)
sys.addaudithook(shut)
import gepa
import gepa_loop
log = open(sys.argv[1], "a")
real = gepa.optimize

def spying(**options):
    log.write(json.dumps([options["seed_candidate"], options["trainset"]]) + "\\n")
    adapter = options["adapter"]
    for name in ("evaluate", "make_reflective_dataset"):
        def watched(*args, method=getattr(adapter, name), **more):
            found = method(*args, **more)
            log.write(repr((args, more, found)) + "\\n")
            return found
        setattr(adapter, name, watched)
    return real(**options)

gepa.optimize = spying
code = gepa_loop.main(sys.argv[2:])
unwanted = ("litellm", "wandb", "mlflow", "requests", "httpx", "urllib3", "dspy", "cloudpickle", "tqdm")
log.write("loaded: " + json.dumps(sorted(m for m in sys.modules if m.split(".")[0] in unwanted)) + "\\n")
sys.exit(code)
'''


def alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


# The parts that need no GEPA ---------------------------------------------------


class Parts(unittest.TestCase):
    def test_a_try_never_asks_a_question_kept_apart_or_its_words(self):
        asks = loop01.read_questions(REPO / loop01.QUESTIONS)
        shown = pi_worker.visible(asks)
        apart = {n: a for n, a in asks.items() if loop01.is_kept_apart(n)}
        self.assertTrue(apart)
        self.assertFalse(set(shown) & set(apart))
        self.assertFalse(set(shown.values()) & set(apart.values()))
        self.assertNotIn("K1", shown)  # K9, kept apart, asks the same.
        self.assertIn("J1", shown)

    def test_every_tool_text_of_the_real_source_can_be_rewritten_and_passes_the_guard(self):
        with tempfile.TemporaryDirectory() as folder:
            files = {str(path.relative_to(REPO)): path.read_text(encoding="utf-8")
                     for top in guard.RUST_FOLDERS for path in (REPO / top).rglob("*.rs")}
            files[guard.PREAMBLE] = (REPO / guard.PREAMBLE).read_text(encoding="utf-8")
            repo = Path(folder) / "repo"
            make_repo(repo, files)
            names = [wordings.PREAMBLE_NAME]
            for path, source in sorted(files.items()):
                if path.endswith(".rs"):
                    found, at = wordings.wording_literals(source)
                    values = [found[i].value for i in at]
                    names += [f"{path}:{value}" for value in values
                              if sum(other.startswith(value) for other in values) == 1]
            self.assertGreater(len(names), 50)
            scratch = Path(folder) / "scratch"
            scratch.mkdir()
            texts = wordings.Texts(repo, "HEAD", names, scratch)
            self.assertEqual(texts.patch(dict(texts.seed)), "")
            added = ' Say "so" once,\nthen stop\\go.'
            for name in names:
                with self.subTest(name=name[:80]):
                    child = {**texts.seed, name: texts.seed[name] + added}
                    self.assertEqual(texts.check(texts.patch(child)), len(added))
                    path, number = texts.places[name]
                    if number is not None:
                        found, at = wordings.wording_literals(texts.rewritten(path, child))
                        self.assertEqual(found[at[number]].value, child[name])
            self.assertEqual(quiet_git(texts.clone, "status", "--porcelain"), b"")

    def test_a_text_is_named_exactly(self):
        with tempfile.TemporaryDirectory() as folder:
            repo = Path(folder) / "repo"
            make_repo(repo, {guard.PREAMBLE: PREAMBLE, "src/tools/clock.rs": CLOCK})
            for number, (name, reason) in enumerate([
                ("clock", "a text is"), ("src/tools/clock.rs:Nothing like it", "0 texts"),
                ("src/tools/none.rs:x", "could not read"), ("src/app.rs:x", "a text is"),
            ]):
                with self.subTest(name=name), self.assertRaisesRegex(wordings.Unknown, reason):
                    wordings.Texts(repo, "HEAD", [name], Path(folder) / str(number))
            with self.assertRaisesRegex(wordings.Unknown, "does not have the Pi's commit"):
                wordings.Texts(repo, "0" * 40, ["preamble"], Path(folder) / "gone")

    def test_a_raw_string_keeps_its_quotes_and_a_fence_is_taken_off(self):
        self.assertEqual(wordings.literal('r#"old"#', 'a "b"'), 'r#"a "b""#')
        with self.assertRaisesRegex(guard.Refused, "closes its raw string"):
            wordings.literal('r#"old"#', 'ends "# here')
        self.assertEqual(wordings.tidy("\n\n(old)\n", "```text\n(new)\n```\n"), "\n\n(new)\n")
        self.assertEqual(wordings.tidy(" old", "new\n"), " new")

    def test_the_writer_gets_no_password_and_is_cut_off(self):
        def run(code, seconds=20):
            return gepa_loop.write([sys.executable, "-c", code], "prompt", lambda: None, seconds)

        os.environ["JARVIS_PASS"] = "not-a-real-one"
        self.addCleanup(os.environ.pop, "JARVIS_PASS")
        self.assertEqual(run("import os, sys; print('JARVIS_PASS' in os.environ, sys.stdin.read())"),
                         "False prompt\n")
        for code, seconds, reason in [
            ("import time; time.sleep(60)", 0.3, "no answer within"),
            (f"print('x' * {gepa_loop.MAX_WRITER_BYTES + 1})", 20, "wrote more than"),
            (f"import time\nwhile True: print('x' * 4096, flush=True); time.sleep(0.01)", 20,
             "wrote more than"),
            ("raise SystemExit('broken')", 20, "it ended with 1: broken"),
            ("pass", 20, "it wrote nothing"),
        ]:
            with self.subTest(reason=reason), self.assertRaisesRegex(gepa_loop.WriterFailed, reason):
                run(code, seconds)


# The worker on the Pi ----------------------------------------------------------

# Stands in for `cargo build`. The "program" is model_check's fake Jarvis holding
# the preamble as it is written, as the real one does, so overwriting that text in
# the program changes what it says.
FAKE_CARGO = '''#!{python}
import os
from pathlib import Path
with open({log!r}, "a") as log:
    log.write("build\\n")
addresses = [line for line in Path("{calendar}").read_text().splitlines()
             if line.startswith(("const TOKEN_URL", "const EVENTS_URL"))]
jarvis = Path({jarvis!r}).read_text().replace(
    "print(text, flush=True)",
    "print(text.replace('Pariss', 'Paris') if 'BETTER' in PREAMBLE else text, flush=True)")
program = Path(os.environ["CARGO_TARGET_DIR"], "release", "jarvis")
program.parent.mkdir(parents=True, exist_ok=True)
program.write_text("#!{python}\\n# " + "\\n# ".join(addresses) + '\\nPREAMBLE = """'
                   + Path("{preamble}").read_text() + '"""\\n' + jarvis)
program.chmod(0o755)
'''


class Worker(unittest.TestCase):
    """pi_worker.py itself, asked as gepa_loop.py asks it, with the real model check."""

    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="gepa-worker-test-")).resolve()
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.repo = self.root / "jarvis"
        suite = {"questions": [{"id": name, "ask": f"Where is {name}?", "tool": None, "has": ["\\bParis\\b"]}
                               for name in OPEN[:3] + APART[:1]]}
        make_repo(self.repo, {
            guard.PREAMBLE: PREAMBLE,
            "src/tools/clock.rs": CLOCK,
            loop01.CALENDAR_SOURCE: (REPO / loop01.CALENDAR_SOURCE).read_text(encoding="utf-8"),
            loop01.QUESTIONS: json.dumps(suite),
            loop01.CHECK_SCRIPT: (REPO / loop01.CHECK_SCRIPT).read_text(encoding="utf-8"),
            ".gitignore": "/data/\n.env\n__pycache__/\n",
        })
        model = model_check.serve(FakeModel({f"Where is {name}?": ("Pariss, master.", None)
                                             for name in OPEN[:3]}))
        self.addCleanup(model.server_close)
        self.addCleanup(model.shutdown)
        (self.repo / ".env").write_text(
            f"LOCAL_LLM_BASE_URL={model.url}/v1\nLOCAL_LLM_HEALTH_URL={model.url}/health\n"
            f"LOCAL_LLM_MODEL=a-model\nJARVIS_EMBEDDING_BASE_URL={model.url}\n"
            "JARVIS_EMBEDDING_MODEL=an-embedder\n")
        jarvis = self.root / "fake_jarvis.py"
        jarvis.write_text(FAKE_JARVIS)
        cargo = self.root / "cargo"
        self.builds = self.root / "builds"
        cargo.write_text(FAKE_CARGO.format(python=sys.executable, log=str(self.builds), jarvis=str(jarvis),
                                           calendar=loop01.CALENDAR_SOURCE, preamble=guard.PREAMBLE))
        cargo.chmod(0o755)
        clean = {k: v for k, v in os.environ.items() if k not in model_check.SETTINGS}
        patched = mock.patch.dict(os.environ, clean | {"NO_PROXY": "*"}, clear=True)
        patched.start()
        self.addCleanup(patched.stop)
        self.pi = pi_link.Session(pi_link.Local(self.root), "tries", str(self.repo), ["--cargo", str(cargo)],
                                  lease=30, poll=0.05, check=lambda: None)
        self.addCleanup(self.pi.close)
        self.pi.start()
        ready = self.pi.reply(60)
        self.assertIn("commit", ready)
        scratch = self.root / "texts"
        scratch.mkdir()
        self.texts = wordings.Texts(self.repo, ready["commit"], ["preamble", CLOCK_TEXT], scratch)

    def ask(self, name, ids, **texts):
        patch = self.texts.patch(self.texts.seed | texts) if texts else ""
        return self.pi.ask({"name": name, "patch": patch, "ids": ids}, 60)

    def outcomes(self, reply):
        return {name: question["outcome"] for name, question in reply["questions"].items()}

    def test_a_preamble_that_fits_is_tried_without_a_build(self):
        ids = OPEN[:2]
        seed = self.ask("seed", ids)
        self.assertEqual(self.outcomes(seed), dict.fromkeys(ids, "wrong"), seed)
        self.assertIn("Pariss, master.", seed["questions"][ids[0]]["said"])

        same_length = self.ask("try-1", ids, preamble=PREAMBLE.replace("cheeky", "BETTER"))
        self.assertEqual(same_length["how"], "in place", same_length)
        self.assertEqual(self.outcomes(same_length), dict.fromkeys(ids, "right"), same_length)
        self.assertEqual(self.builds.read_text().count("build"), 1)

        longer = self.ask("try-2", ids[:1], preamble=PREAMBLE + "BETTER.\n")
        self.assertEqual(longer["how"], "built", longer)
        self.assertEqual(self.outcomes(longer), {ids[0]: "right"})
        self.assertEqual(self.builds.read_text().count("build"), 2)

        # And the program of the wording in use is still the one from the start.
        again = self.ask("seed", ids)
        self.assertEqual(self.outcomes(again), dict.fromkeys(ids, "wrong"), again)
        self.assertTrue(self.pi.close())
        self.assertEqual(sorted(p.name for p in self.root.glob("wording-gepa-*")), [])
        self.assertEqual(sorted(p.name for p in self.root.glob("jarvis-*")), [])

    def test_the_worker_judges_a_patch_itself_and_never_builds_a_refused_one(self):
        code = ("diff --git a/src/tools/clock.rs b/src/tools/clock.rs\n--- a/src/tools/clock.rs\n"
                "+++ b/src/tools/clock.rs\n@@ -1 +1 @@\n"
                f"-{CLOCK}+{CLOCK.replace('pub const', 'const')}")
        reply = self.pi.ask({"name": "try-1", "patch": code, "ids": OPEN[:1]}, 60)
        self.assertIn("code changed", reply.get("failed", ""), reply)
        self.assertEqual(self.builds.read_text().count("build"), 1)

    def test_the_worker_never_asks_a_question_kept_apart(self):
        reply = self.pi.ask({"name": "seed", "patch": "", "ids": [OPEN[0], APART[0]]}, 60)
        self.assertIn("not open", reply.get("error", ""), reply)


# Whole runs --------------------------------------------------------------------


class Checkout(unittest.TestCase):
    """A small repository standing for both the Mac's checkout and the Pi's."""

    def setUp(self):
        self.root = Path(tempfile.mkdtemp(prefix="gepa-test-")).resolve()
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.repo = self.root / "jarvis"
        make_repo(self.repo, {
            guard.PREAMBLE: PREAMBLE,
            "src/tools/clock.rs": CLOCK,
            loop01.CALENDAR_SOURCE: (REPO / loop01.CALENDAR_SOURCE).read_text(encoding="utf-8"),
            loop01.QUESTIONS: json.dumps({"questions": QUESTIONS}),
            ".gitignore": "/data/\n.env\n__pycache__/\n",
        })
        self.start = self.state()
        self.temporary = self.root / "tmp"
        self.writer_folder = self.root / "writer"
        for folder in (self.temporary, self.writer_folder):
            folder.mkdir()
        (self.writer_folder / "writer.py").write_text(WRITER)
        (self.root / "spy.py").write_text(SPY.format(here=str(HERE)))
        self.script = self.root / "pretend.json"
        # Wrong at the start: the aims and one kept apart. Words in a text decide.
        self.wrong = dict.fromkeys([*AIMS, APART[0]], "wrong")
        self.outcomes()
        self.plan({"replace": [["cheeky", "BETTER"]]})
        self.stop_file = self.repo / loop01.DATA / "stop"

    def outcomes(self, **script):
        right = dict.fromkeys(AIMS, "right")
        self.script.write_text(json.dumps({
            "always": self.wrong,
            "when": {"BETTER": right | {APART[0]: "right"}, "HALF": {AIMS[0]: "right"},
                     "REFUSED_MARK": {}},
            **script}))

    def plan(self, *steps):
        (self.writer_folder / "plan.json").write_text(json.dumps(steps))

    def state(self):
        return [quiet_git(self.repo, *args) for args in (
            ("rev-parse", "HEAD"), ("branch", "--all"), ("status", "--porcelain"), ("stash", "list"),
            ("worktree", "list"))]

    def arguments(self, *more, spy=True):
        program = [str(self.root / "spy.py"), str(self.root / "given-to-gepa")] if spy else [
            str(HERE / "gepa_loop.py")]
        writer = shlex.join([sys.executable, str(self.writer_folder / "writer.py"), str(self.writer_folder)])
        return [GEPA, "-B", *program, "--repo", str(self.repo), "--pretend", str(self.script),
                "--writer", writer, "--poll", "0.05", *more]

    def environment(self):
        return {**os.environ, "TMPDIR": str(self.temporary)}

    def gepa(self, *more):
        return subprocess.run(self.arguments(*more), env=self.environment(), capture_output=True, text=True,
                              timeout=90)

    def start_run(self, *more):
        running = subprocess.Popen(self.arguments(*more), env=self.environment(), stdout=subprocess.PIPE,
                                   stderr=subprocess.STDOUT, text=True, start_new_session=True)
        self.addCleanup(running.stdout.close)
        self.addCleanup(running.kill)
        return running

    def folder(self):
        [folder] = (self.repo / loop01.DATA).glob("*-gepa-*")
        return folder

    def report(self):
        return (self.folder() / "report.txt").read_text()

    def asked(self):
        path = Path(f"{self.script}.asked")
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []

    def wait_until(self, done, failure, seconds=30):
        deadline = time.monotonic() + seconds
        while not done():
            self.assertLess(time.monotonic(), deadline, failure)
            time.sleep(0.05)

    def hung_check(self):
        """The pid of the pretend check that never ends, once it runs."""
        path = Path(f"{self.script}.pid")
        self.wait_until(lambda: path.exists() and path.read_text(), "the check never started")
        return int(path.read_text())

    def unlocked(self):
        with open(self.repo / loop01.DATA / "lock", "a") as lock:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                return False
        return True

    def assert_left_alone(self, temporary=True):
        """No scratch checkout, no kit, no lock held, and the checkout as it was."""
        self.assertEqual(self.state(), self.start)
        self.assertEqual(sorted(p.name for p in self.root.glob("jarvis-*")), [])
        self.assertEqual(sorted(p.name for p in self.root.glob("wording-gepa-*")), [])
        self.assertTrue(self.unlocked())
        if temporary:
            self.assertEqual(sorted(p.name for p in self.temporary.iterdir()), [])

    def assert_full_score_never_ran(self):
        self.assertNotIn("baseline", [wording for wording, _ids, _markers in self.asked()])
        self.assertFalse((self.folder() / "winner.patch").exists())


@NEEDS_GEPA
class Runs(Checkout):
    # From start to a winner --------------------------------------------------------

    def test_a_pretend_run_goes_from_start_to_a_winner(self):
        done = self.gepa()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        report = self.report()
        for line in ("PRETEND", f"aimed: {', '.join(AIMS)}", "seed: 0/3 aimed right",
                     "try-1: preamble +0 characters, in place", "3/3 aimed right",
                     "search ended: every aimed question is right", "== try-1: KEPT",
                     f"winner: try-1 ({self.folder() / 'winner.patch'})", "Nothing was committed or deployed"):
            self.assertIn(line, report)
        quiet_git(self.repo, "apply", "--check", str(self.folder() / "winner.patch"))
        self.assertIn("BETTER", (self.folder() / "winner.patch").read_text())
        # The seed asks every open question once; a try asks only the aimed ones.
        tries = [(wording, ids) for wording, ids, _ in self.asked() if wording not in ("baseline", "try-1")]
        self.assertEqual(tries, [("seed", OPEN[:4])])
        self.assertIn(["try-1", AIMS, ["BETTER"]], self.asked())
        # Then 01's baseline and round ask the whole list, twice each.
        everything = [q["id"] for q in QUESTIONS]
        self.assertEqual([ids for wording, ids, _ in self.asked() if wording == "baseline"], [everything] * 2)
        self.assertIn(["try-1", everything, ["BETTER"]], self.asked())
        self.assertIn("loaded: []", (self.root / "given-to-gepa").read_text())
        self.assert_left_alone()

    def test_nothing_kept_apart_reaches_gepa_or_the_writer(self):
        # HALF gains one aim, so there is a second round with a refusal behind it.
        self.plan({"add": "HALF"}, {"replace": [["HALF", "HALF"]]}, {"replace": [["cheeky", "BETTER"]]})
        done = self.gepa("--finalists", "2")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("winner: try-", done.stdout)
        given = [self.root / "given-to-gepa", *self.writer_folder.glob("prompt-*"),
                 *(p for p in self.folder().rglob("*") if p.is_file())]
        self.assertGreater(len(list(self.writer_folder.glob("prompt-*"))), 1)
        everything = done.stdout + "".join(path.read_text() for path in given)
        self.assertIn(ask(AIMS[0]), everything)
        self.assertNotIn("SECRETASK", everything)
        for name in [*APART, TWIN]:
            self.assertNotRegex(everything, rf"\b{name}\b")

    def test_an_aim_kept_apart_is_refused_before_anything_starts(self):
        for name in (APART[0], TWIN, "NONE1"):
            with self.subTest(name=name):
                done = self.gepa("--aim", f"{AIMS[0]},{name}")
                self.assertEqual(done.returncode, 2, done.stdout)
                self.assertIn("1 of the aimed ids are not open questions", done.stdout)
                self.assertEqual(self.asked(), [])
        self.assertFalse(list(self.writer_folder.glob("prompt-*")))

    def test_a_longer_text_is_built_and_an_aim_is_all_that_is_asked(self):
        self.plan({"add": "BETTER"})
        done = self.gepa("--aim", AIMS[0], "--finalists", "0")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("try-1: preamble +8 characters, built", self.report())
        self.assertIn("not scored in full, as asked: try-1", self.report())
        self.assertEqual([ids for _, ids, _ in self.asked()], [[AIMS[0]], [AIMS[0]]])
        self.assert_full_score_never_ran()
        self.assert_left_alone()

    def test_a_writer_that_thinks_longer_than_the_lease_does_not_end_the_worker(self):
        self.plan({"sleep": 6, "replace": [["cheeky", "BETTER"]]})
        done = self.gepa("--lease", "3")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("winner: try-1", self.report())
        self.assert_left_alone()

    # Refusals ----------------------------------------------------------------------

    def test_a_refused_proposal_is_never_built_and_the_reason_goes_back(self):
        self.plan({"replace": [["{zone}", "REFUSED_MARK"]]}, {"add": "BETTER"})
        done = self.gepa("--text", CLOCK_TEXT)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        reason = "the placeholders of a text changed"
        self.assertIn(reason, (self.writer_folder / "prompt-1").read_text())
        self.assertNotIn(reason, (self.writer_folder / "prompt-0").read_text())
        self.assertIn("refused: src/tools/clock.rs: line 1: " + reason, self.report())
        self.assertIn(f"try-1: {CLOCK_TEXT} +7 characters, built", self.report())
        self.assertIn("winner: try-1", self.report())
        self.assertEqual([markers for _, _, markers in self.asked() if "REFUSED_MARK" in markers], [])
        built = [p for p in (self.repo / loop01.DATA).rglob("*.patch")]
        self.assertTrue(built)
        for path in built:
            self.assertNotIn("REFUSED_MARK", path.read_text())

    def test_a_writer_that_only_repeats_itself_uses_up_its_tries(self):
        self.plan({})
        done = self.gepa("--tries", "2", "--patience", "9")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertEqual(self.report().count("refused: this text was tried already"), 6)
        self.assertEqual([wording for wording, _, _ in self.asked()], ["seed"])

    # Limits ------------------------------------------------------------------------

    def test_the_limit_on_tries_ends_the_run(self):
        self.plan({"add": "againN"})
        done = self.gepa("--tries", "2", "--patience", "9")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        report = self.report()
        self.assertIn("search ended: the limit on tries (2)", report)
        self.assertIn("try-2: preamble", report)
        self.assertNotIn("try-3", report)
        self.assertIn("winner: none. No try was better", report)
        self.assert_full_score_never_ran()
        self.assert_left_alone()

    def test_no_improvement_ends_the_run(self):
        self.plan({"add": "againN"})
        done = self.gepa("--tries", "9", "--patience", "2")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("search ended: no improvement in 2 tries", self.report())
        self.assertNotIn("try-3", self.report())
        self.assert_left_alone()

    def test_the_stop_file_ends_the_run_without_a_full_score(self):
        self.plan({"add": "HALF"}, {"touch": str(self.stop_file), "sleep": 60})
        done = self.gepa()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        report = self.report()
        self.assertIn("search ended: stopped by the stop file", report)
        self.assertIn("not scored in full: try-1", report)
        self.assertIn("winner: none", report)
        self.assert_full_score_never_ran()
        self.assert_left_alone()

    def test_an_old_stop_file_does_not_end_the_next_run(self):
        self.stop_file.parent.mkdir(parents=True)
        self.stop_file.write_text("")
        done = self.gepa()
        self.assertIn("winner: try-1", done.stdout, done.stdout + done.stderr)

    def test_the_time_limit_ends_a_hanging_writer_and_the_best_is_still_scored(self):
        self.plan({"add": "HALF"}, {"sleep": 60})
        done = self.gepa("--minutes", "0.1")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        report = self.report()
        self.assertIn("search ended: the time limit", report)
        self.assertIn("== try-1: KEPT", report)
        self.assertIn("winner: try-1", report)
        self.assert_left_alone()

    def test_the_time_limit_ends_a_hanging_try(self):
        self.outcomes(hang="try-1")
        done = self.gepa("--minutes", "0.1")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("search ended: the time limit", self.report())
        self.assertIn("winner: none", self.report())
        self.assertFalse(alive(self.hung_check()))
        self.assert_full_score_never_ran()
        self.assert_left_alone()

    def test_ctrl_c_ends_a_hanging_try_and_leaves_nothing(self):
        self.outcomes(hang="try-1")
        running = self.start_run()
        check = self.hung_check()
        os.killpg(running.pid, signal.SIGINT)  # As a terminal does.
        output = running.communicate(timeout=60)[0]
        self.assertEqual(running.returncode, 130, output)
        self.assertIn("search ended: stopped by Ctrl-C", self.report())
        self.assertFalse(alive(check))
        self.assert_full_score_never_ran()
        self.assert_left_alone()

    def test_ctrl_c_during_the_full_score_leaves_nothing_and_no_winner(self):
        self.outcomes(hang="baseline")
        running = self.start_run()
        check = self.hung_check()
        os.killpg(running.pid, signal.SIGINT)
        output = running.communicate(timeout=60)[0]
        self.assertEqual(running.returncode, 130, output)
        report = self.report()
        self.assertIn("the full score was cut short: stopped by Ctrl-C", report)
        self.assertIn("not scored in full: try-1", report)
        self.assertFalse((self.folder() / "winner.patch").exists())
        self.assertFalse(alive(check))
        self.assert_left_alone()

    def test_a_full_score_that_cannot_run_names_what_is_left_to_score(self):
        self.outcomes(fail="baseline")
        done = self.gepa()
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
        report = self.report()
        self.assertIn("the model check could not run while scoring baseline", report)
        self.assertIn("not scored in full: try-1", report)
        self.assertFalse((self.folder() / "winner.patch").exists())
        self.assert_left_alone()

    def test_a_model_server_that_gives_no_verdict_ends_the_run(self):
        self.outcomes(seed=dict.fromkeys(OPEN[:3], "did_not_run"))
        done = self.gepa()
        self.assertEqual(done.returncode, 2, done.stdout)
        self.assertIn("3 of 4 questions got no verdict", self.report())
        self.assertFalse(list(self.writer_folder.glob("prompt-*")))
        self.assert_left_alone()

    def test_a_writer_that_does_not_work_ends_the_run(self):
        done = self.gepa("--writer", f"{sys.executable} -c \"raise SystemExit('no login')\"")
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
        self.assertIn("search ended: the writer does not work: it ended with 1: no login", self.report())
        self.assert_left_alone()


# Over the fake ssh -------------------------------------------------------------


@NEEDS_GEPA
class Connection(Checkout):
    def setUp(self):
        super().setUp()
        self.calls = self.root / "ssh-calls"
        self.dead, self.refuse, self.flaky = (self.root / name for name in ("dead", "refuse", "flaky"))
        self.wrapper = self.root / "ssh.exp"
        self.wrapper.write_text(FAKE_SSH.format(
            python=sys.executable, home=str(self.root), log=str(self.calls), dead=str(self.dead),
            refuse=str(self.refuse), flaky=str(self.flaky)))
        self.wrapper.chmod(0o755)

    def arguments(self, *more, spy=True):
        return super().arguments("--wrapper", str(self.wrapper), "--pi-repo", "jarvis", *more, spy=spy)

    def environment(self):
        return super().environment() | {"JARVIS_PASS": "not-a-real-one"}

    def test_a_run_over_ssh_reaches_a_winner_and_removes_its_kit(self):
        done = self.gepa()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertIn("winner: try-1", self.report())
        calls = self.calls.read_text()
        self.assertIn("darrenrasp@jarvis", calls)
        self.assertIn("'scp'", calls)
        self.assert_left_alone()

    def test_a_connection_that_dies_leaves_nothing_behind(self):
        self.outcomes(hang="try-1")
        running = self.start_run("--lease", "3")
        check = self.hung_check()
        self.dead.write_text("")
        output = running.communicate(timeout=60)[0]
        self.assertEqual(running.returncode, 2, output)
        self.assertIn("search ended: the Pi was not reached", self.report())
        self.wait_until(lambda: not alive(check), "the check on the Pi never ended")
        self.wait_until(lambda: not list(self.root.glob("wording-gepa-*")), "the kit stayed")
        self.assert_left_alone()

    def test_one_blip_while_sending_a_try_does_not_end_the_search(self):
        self.flaky.write_text("")
        done = self.gepa()
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        self.assertFalse(self.flaky.exists(), "the blip never happened")
        self.assertIn("winner: try-1", self.report())
        self.assert_left_alone()

    def test_a_connection_lost_between_two_tries_still_names_what_to_score(self):
        self.plan({"add": "HALF"}, {"touch": str(self.dead), "add": "againN"})
        done = self.gepa("--lease", "3")
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
        report = self.report()
        self.assertIn("search ended: the Pi was not reached", report)
        self.assertIn("not scored in full: try-1", report)
        self.wait_until(lambda: not list(self.root.glob("wording-gepa-*")), "the kit stayed")
        self.wait_until(self.unlocked, "the worker held the lock")
        self.assert_left_alone()

    def test_a_mac_that_is_killed_leaves_nothing_on_the_pi(self):
        for hang in ("try-1", "baseline"):  # In the search, and in the full score.
            with self.subTest(hang=hang):
                self.outcomes(hang=hang)
                for path in (Path(f"{self.script}.pid"), self.writer_folder / "prompt-0"):
                    path.unlink(missing_ok=True)
                running = self.start_run("--lease", "3")
                check = self.hung_check()
                running.kill()
                running.wait(timeout=30)
                self.wait_until(lambda: not alive(check), "the check on the Pi never ended")
                self.wait_until(lambda: not list(self.root.glob("wording-gepa-*")), "the kit stayed")
                self.wait_until(self.unlocked, "the worker held the lock")
                # The Mac's own scratch folders stay after a kill -9, the Pi's do not.
                self.assert_left_alone(temporary=False)

    def test_a_refused_password_is_tried_once(self):
        self.refuse.write_text("")
        done = self.gepa()
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
        self.assertIn("the Pi refused the password", self.report())
        self.assertEqual(len(self.calls.read_text().splitlines()), 1)


if __name__ == "__main__":
    unittest.main()
