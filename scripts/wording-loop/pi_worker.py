#!/usr/bin/env python3
"""The Pi's side of gepa_loop.py: tries wordings, or runs 01's full score.

    python3 pi_worker.py tries|full --repo DIR [--cargo C] [--pretend FILE] [--lease SECONDS]

Standard library only. gepa_loop.py copies it into a kit folder of its own, beside
wording_loop.py and guard.py, and starts it detached. They talk in JSON files in
the kit's `exchange/`. It ends when `exchange/stop` appears, or when
`exchange/alive` was not touched for the lease, so that a dead connection leaves
nothing behind: it stops what it started, removes its scratch checkout and then
the kit.

`tries` builds HEAD once, then answers one request at a time: a patch and the ids
to ask, once each. Questions kept apart are never asked here. `full` runs
`wording_loop.py baseline` and then `round` on the kit's patches, and returns what
they printed.
"""

import argparse
import contextlib
import json
import os
import shutil
import signal
import sys
import tempfile
import threading
import time
from datetime import datetime, timedelta
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import guard  # noqa: E402
import wording_loop as loop01  # noqa: E402

KIT_PREFIX = "wording-gepa-"
LEASE_SECONDS = 180
# Only to refuse a full score that would cross midnight. A score is two passes of
# 8 min 20 s (measured 2026-12-29); the builds from nothing are an estimate.
BASELINE_MINUTES = 35
PATCH_MINUTES = 20
# wording_loop.py gives its own child 30 s to end before it removes its scratch
# copy, so it gets longer than that itself.
FULL_STOP_SECONDS = 75


def visible(asks):
    """The questions a try may ask and a writer may see: the open ones whose words
    no question kept apart shares (K1 and K9 ask the same thing)."""
    apart = {ask for name, ask in asks.items() if loop01.is_kept_apart(name)}
    return {name: ask for name, ask in asks.items() if not loop01.is_kept_apart(name) and ask not in apart}


class Exchange:
    def __init__(self, steps, folder=HERE / "exchange"):
        self.steps = steps
        self.folder = folder
        self.replies = self.requests = 0

    def reply(self, data):
        partial = self.folder / "reply.partial"
        partial.write_text(json.dumps(data), encoding="utf-8")
        partial.replace(self.folder / f"rep-{self.replies}.json")
        self.replies += 1

    def request(self):
        """The next request. Raises Stopped when there will be none."""
        self.requests += 1
        path = self.folder / f"req-{self.requests}.json"
        while not path.exists():
            self.steps.check()
            time.sleep(0.05)
        return json.loads(path.read_text(encoding="utf-8"))

    def watch(self, lease):
        def look():
            while not self.steps.stopped:
                try:
                    age = time.time() - (self.folder / "alive").stat().st_mtime
                except OSError:
                    age = lease + 1
                if (self.folder / "stop").exists() or age > lease:
                    self.steps.stop()
                time.sleep(0.1)

        threading.Thread(target=look, daemon=True).start()


# A try -------------------------------------------------------------------------


def overwritten(loop, head_program, found, name):
    """A preamble can be tried without a build: it is one text inside the program,
    so a copy with that text overwritten and padded asks the real model at once.
    Only for trying; a winner is always scored on a real build. None where only a
    build will do."""
    if [change.path for change in found] != [guard.PREAMBLE]:
        return None
    old, new = (guard.git(loop.repo, "cat-file", "blob", blob)
                for blob in (found[0].old_blob, found[0].new_blob))
    data = head_program.read_bytes()
    if len(new) > len(old) or data.count(old) != 1:
        return None
    program = loop.scratch.results / f"{name}-jarvis"
    program.write_bytes(data.replace(old, new.ljust(len(old))))
    program.chmod(0o755)
    return program


def try_wording(loop, commit, head_program, head_hash, request):
    """One wording, the requested questions, once."""
    started = time.monotonic()
    name, ids, patch = request["name"], request["ids"], request["patch"]
    scratch = loop.scratch
    scratch.reset()
    asks = loop01.read_questions(scratch.worktree / loop01.QUESTIONS)
    if not ids or set(ids) - set(visible(asks)):
        raise loop01.CannotRun("a try was asked for a question that is not open")
    if loop01.head(loop.repo) != commit:
        raise loop01.CannotRun("the checkout on the Pi moved to another commit")
    program, how = head_program, "the wording in use"
    if patch:
        path = loop.folder / f"{name}.patch"
        path.write_text(patch, encoding="utf-8")
        found, _added = guard.check_patch(loop.repo, path)
        program, how = overwritten(loop, head_program, found, name), "in place"
        if program is None:
            guard.git(scratch.worktree, "apply", "--index", "--whitespace=nowarn", str(path))
            if loop.build(name) == head_hash:
                raise loop01.NotScored("the build made the same program, so the wording did not "
                                       "reach it")
            program, how = scratch.program, "built"
    loop01.say(f"wording loop: asking {len(ids)} questions of {name} ({how})")
    model, found = loop.ask(f"{name}-1", program, ids, only=True)
    keep = ("outcome", "tool", "args", "answer", "called", "said", "note")
    return {"model": model, "how": how, "seconds": round(time.monotonic() - started, 1),
            "questions": {n: {key: q.get(key) for key in keep} for n, q in found.items()}}


def serve_tries(repo, arguments, steps, exchange):
    data = repo / loop01.DATA
    data.mkdir(parents=True, exist_ok=True)
    with loop01.only_one(data, steps):
        stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
        folder = Path(tempfile.mkdtemp(prefix=f"{stamp}-tries-", dir=data))
        loop = loop01.Loop(repo, arguments, steps, folder)
        loop.scratch.remove()  # What a killed run left.
        try:
            commit = loop01.head(repo)
            loop.scratch.create(commit)
            head_hash = loop.build("head")
            head_program = loop.scratch.results / "head-jarvis"  # A later build replaces the other.
            shutil.copy2(loop.scratch.program, head_program)
            exchange.reply({"commit": commit})
            while True:
                request = exchange.request()
                try:
                    exchange.reply(try_wording(loop, commit, head_program, head_hash, request))
                except (loop01.NotScored, guard.Refused) as error:  # This wording's fault.
                    exchange.reply({"failed": str(error)})
        finally:
            loop.scratch.remove()


# The full score ----------------------------------------------------------------


def serve_full(repo, arguments, steps, exchange):
    """01's own baseline and round, in that order, on the same day."""
    patches = sorted(str(path) for path in (HERE / "patches").glob("*.patch"))
    ends = datetime.now() + timedelta(minutes=BASELINE_MINUTES + PATCH_MINUTES * len(patches))
    if not arguments.pretend and ends.date() != datetime.now().date():
        raise loop01.CannotRun("too close to midnight: the baseline and the round must be of one day")
    steps.lock = os.open(os.devnull, os.O_RDONLY)  # The runs take the real lock themselves.
    loop01.STOP_SECONDS = FULL_STOP_SECONDS
    passed = ["--repo", str(repo), "--cargo", arguments.cargo]
    if arguments.pretend:
        passed += ["--pretend", arguments.pretend]
    printed = {}
    for command, more in (("baseline", []), ("round", patches)):
        path = exchange.folder / f"{command}.log"
        with open(path, "wb") as output:
            code = steps.run([sys.executable, "-B", str(HERE / "wording_loop.py"), command, *more, *passed],
                             (len(patches) + 1) * (loop01.BUILD_SECONDS + loop01.RUNS * loop01.CHECK_SECONDS),
                             stdout=output, stderr=output)
        printed[command] = path.read_text(encoding="utf-8", errors="replace")
        if code != 0:
            break
    exchange.reply(printed)


# The worker --------------------------------------------------------------------


def parse_arguments(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("mode", choices=("tries", "full"))
    parser.add_argument("--repo", required=True)
    parser.add_argument("--cargo", default="~/.cargo/bin/cargo")
    parser.add_argument("--pretend", metavar="FILE")
    parser.add_argument("--lease", type=float, default=LEASE_SECONDS)
    return parser.parse_args(argv)


def main(argv=None):
    arguments = parse_arguments(argv)
    with contextlib.suppress(OSError):  # Its own session: the SSH login ending is not its end.
        os.setsid()
    steps = loop01.Steps()
    for number in (signal.SIGINT, signal.SIGTERM):
        signal.signal(number, steps.stop)
    exchange = Exchange(steps)
    (exchange.folder / "pid").write_text(f"{os.getpid()}\n", encoding="utf-8")
    exchange.watch(arguments.lease)
    try:
        try:
            repo = Path(guard.git(arguments.repo, "rev-parse", "--show-toplevel").decode().strip())
            (serve_tries if arguments.mode == "tries" else serve_full)(repo, arguments, steps, exchange)
        except (loop01.CannotRun, loop01.NotScored, guard.Refused, OSError) as error:
            loop01.say(f"wording loop: {error}")
            exchange.reply({"error": str(error)})
        while True:  # The Mac reads the last reply, then says stop.
            steps.check()
            time.sleep(0.05)
    except loop01.Stopped:
        loop01.say("wording loop: worker ends")
    finally:
        # Only a kit the Mac made is removed, never a checkout this file is run from.
        if HERE.name.startswith(KIT_PREFIX):
            shutil.rmtree(HERE, ignore_errors=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
