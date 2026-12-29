"""The Mac's way to the Pi, for gepa_loop.py.

`Ssh` logs in as the improve-wordings skill does. `Local` stands for the Pi on
this machine, in a pretend run. Both run the same shell commands, so a pretend
run goes through everything but the connection. A `Session` is one pi_worker.py:
started, asked, and gone again with everything it made.
"""

import json
import secrets
import shlex
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from datetime import datetime
from pathlib import Path

HERE = Path(__file__).resolve().parent
WORKER_FILES = ("pi_worker.py", "wording_loop.py", "guard.py", "pretend_check.py")
KIT_PREFIX = "wording-gepa-"
MARK = "@@@"
COMMAND_SECONDS = 60
COPY_SECONDS = 300
START_SECONDS = 60
# The worker gives a full score's run 75 s to end and remove its scratch copy.
CLOSE_SECONDS = 120


class LinkError(Exception):
    """The Pi could not be reached, or its worker is gone."""


class PasswordRefused(LinkError):
    """Never tried again, to avoid a lockout."""


def finished(args, seconds, **options):
    """Its own session, so that Ctrl-C in the terminal does not cut a command off."""
    try:
        return subprocess.run(args, stdin=subprocess.DEVNULL, capture_output=True, timeout=seconds,
                              start_new_session=True, **options)
    except subprocess.TimeoutExpired:
        raise LinkError(f"no answer within {seconds} s") from None
    except OSError as error:
        raise LinkError(f"{args[0]} did not start: {error.strerror}") from None


class Local:
    """A folder of this machine as the Pi's home."""

    python = shlex.quote(sys.executable)

    def __init__(self, home):
        self.home = Path(home)

    def run(self, command):
        done = finished(["sh", "-c", command], COMMAND_SECONDS, cwd=self.home)
        if done.returncode:
            raise LinkError(f"a command failed: {done.stderr.decode(errors='replace').strip()[-200:]}")
        return done.stdout.decode(errors="replace")

    def copy(self, source, target):
        try:
            shutil.copyfile(source, self.home / target)
        except OSError as error:
            raise LinkError(f"could not copy to {target}: {error.strerror}") from None


class Ssh:
    python = "python3"

    def __init__(self, wrapper, host, options, env):
        self.wrapper, self.host, self.env = str(wrapper), host, env
        self.options = ["-o", "NumberOfPasswordPrompts=1"]
        for option in options:
            self.options += ["-o", option]

    def call(self, args, seconds):
        done = finished([self.wrapper, *args], seconds, env=self.env)
        output = done.stdout.decode(errors="replace").replace("\r", "")
        # Only of a failed login: a reply may hold those words for a file on the Pi.
        if done.returncode and "Permission denied" in output:
            raise PasswordRefused("the Pi refused the password (JARVIS_PASS)")
        if done.returncode:
            lines = output.strip().splitlines()
            raise LinkError(lines[-1][-200:] if lines else f"ssh ended with {done.returncode}")
        return output

    def run(self, command):
        # The wrapper prints the first line of output after its password prompt.
        output = self.call(["ssh", *self.options, self.host, f"echo {MARK}; {command}"], COMMAND_SECONDS)
        _prompt, found, rest = output.partition(f"{MARK}\n")
        if not found:
            raise LinkError("the Pi's answer could not be read")
        return rest

    def copy(self, source, target):
        self.call(["scp", *self.options, str(source), f"{self.host}:{target}"], COPY_SECONDS)


def remote_path(path):
    """A path on the Pi for a shell there: absolute, or from the home folder."""
    return shlex.quote(path) if path.startswith("/") else '"$HOME"/' + shlex.quote(path)


class Session:
    """One worker. `check` is called while waiting, and raises to stop waiting."""

    def __init__(self, link, mode, repo, arguments, *, lease, poll, check):
        self.link, self.mode, self.repo, self.arguments = link, mode, remote_path(repo), arguments
        self.lease, self.poll, self.check = lease, poll, check
        self.kit = f"{KIT_PREFIX}{datetime.now():%Y%m%d-%H%M%S}-{secrets.token_hex(3)}"
        self.sent = self.read = 0
        self.quiet = threading.Event()

    def start(self, patches=()):
        data = f"{self.repo}/data/wording-loop"
        # Also removes a kit whose copying was cut off, and so never had a worker.
        self.link.run(
            f'for old in {KIT_PREFIX}*; do [ -d "$old" ] && [ ! -f "$old/exchange/pid" ] && '
            f'[ -n "$(find "$old" -maxdepth 0 -mmin +60)" ] && rm -rf "$old"; done; '
            f"mkdir -p {self.kit}/exchange {self.kit}/patches {data} && touch {self.kit}/exchange/alive")
        for name in WORKER_FILES:
            self.link.copy(HERE / name, f"{self.kit}/{name}")
        for path in patches:
            self.link.copy(path, f"{self.kit}/patches/{Path(path).name}")
        passed = " ".join(map(shlex.quote, self.arguments))
        self.link.run(
            f"cd {self.kit} || exit 1; touch exchange/alive; "
            f"nohup {self.link.python} -B pi_worker.py {self.mode} --repo {self.repo} --lease {self.lease} "
            f"{passed} >> {data}/gepa-worker.log 2>&1 < /dev/null &")
        threading.Thread(target=self.beat, daemon=True).start()

    def beat(self):
        """Tells the worker that the Mac is there, also while nothing is asked of it:
        a writer may think for longer than the lease."""
        while not self.quiet.wait(self.lease / 4):
            try:
                self.link.run(f"touch {self.kit}/exchange/alive 2>/dev/null; true")
            except PasswordRefused:
                return  # No second login, to avoid a lockout.
            except LinkError:
                pass

    def ask(self, request, seconds):
        self.sent += 1
        with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".json") as local:
            json.dump(request, local)
            local.flush()
            self.send(local.name)
        return self.reply(seconds)

    def send(self, request):
        """Tried again for as long as the worker waits: one blip must not end a
        search. Sending the same number twice does no harm."""
        partial = f"{self.kit}/exchange/req.partial"
        started = time.monotonic()
        while True:
            self.check()
            try:
                self.link.copy(request, partial)
                self.link.run(f"mv {partial} {self.kit}/exchange/req-{self.sent}.json")
                return
            except PasswordRefused:
                raise
            except LinkError as error:
                if time.monotonic() - started > self.lease:
                    raise LinkError(f"the Pi was not reached for {self.lease:.0f} s: {error}") from None
                self.pause()

    def reply(self, seconds):
        """The next reply. Each look also tells the worker that the Mac is there."""
        reply = f"exchange/rep-{self.read}.json"
        look = (f"cd {self.kit} 2>/dev/null || {{ echo GONE; exit 0; }}; touch exchange/alive; "
                f"if [ -f {reply} ]; then echo REPLY; cat {reply}; "
                f"elif [ ! -f exchange/pid ]; then echo STARTING; "
                f'elif kill -0 "$(cat exchange/pid)" 2>/dev/null; then echo WAIT; else echo DEAD; fi')
        started = reached = time.monotonic()
        while True:
            self.check()
            try:
                state, _, body = self.link.run(look).partition("\n")
                reached = time.monotonic()
            except PasswordRefused:
                raise
            except LinkError as error:
                if time.monotonic() - reached > self.lease:
                    raise LinkError(f"the Pi was not reached for {self.lease:.0f} s: {error}") from None
                state, body = "WAIT", ""
            now = time.monotonic()
            if state == "REPLY":
                self.read += 1
                try:
                    return json.loads(body)
                except ValueError:
                    raise LinkError("the Pi's reply could not be read") from None
            if state in ("GONE", "DEAD") or (state == "STARTING" and now - started > START_SECONDS):
                raise LinkError("the worker on the Pi is not running (see data/wording-loop/gepa-worker.log there)")
            if now - started > seconds:
                raise LinkError(f"no reply within {seconds:.0f} s")
            self.pause()

    def pause(self):
        until = time.monotonic() + self.poll
        while time.monotonic() < until:
            self.check()
            time.sleep(min(0.05, self.poll))

    def close(self):
        """Stops the worker and waits until its scratch copy and kit are gone.
        False when that could not be seen; the lease then ends it."""
        self.quiet.set()
        deadline = time.monotonic() + CLOSE_SECONDS
        try:
            state = self.link.run(
                f"if [ -f {self.kit}/exchange/pid ]; then touch {self.kit}/exchange/stop; echo ASKED; "
                f"else rm -rf {self.kit}; echo GONE; fi").strip()
            while state != "GONE":
                if time.monotonic() > deadline:
                    return False
                time.sleep(min(self.poll, 2))
                state = self.link.run(
                    f"if [ ! -d {self.kit} ]; then echo GONE; "
                    f'elif kill -0 "$(cat {self.kit}/exchange/pid)" 2>/dev/null; then echo ASKED; '
                    f"else rm -rf {self.kit}; echo GONE; fi").strip()
        except LinkError:
            return False
        return True
