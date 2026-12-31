#!/usr/bin/env python3
"""Score what Jarvis notes about Darren, on made-up conversations.

    python3 scripts/model-check/note_check.py target/release/jarvis
        [--base-url URL --health-url URL --model NAME] [--save FILE]

Run it from a checkout on the 8 GB Pi (standard library only). The program itself
does the noting: its idle pass reads the conversations of notes.json from a
temporary database, with its own prompt, checks and limits. No real database is
opened, and only the model and embedding settings are read from .env.

Each conversation lists patterns for the facts that should be noted. A noted fact
that fits none of them, nor of the true ones that need not be noted (`also`), is one
too many. --base-url, --health-url and --model score
another model with the same list; Jarvis only talks to addresses on the home
network, so a cloud model needs a relay there.
"""

import argparse
import json
import os
import re
import signal
import sqlite3
import subprocess
import sys
import tempfile
import time
from contextlib import closing
from pathlib import Path

from model_check import REPO, CheckError, read_settings

CONVERSATIONS = Path(__file__).resolve().parent / "notes.json"
READY_SECONDS = 30
# One noting run may take Jarvis's own deadline; without progress for longer it is stuck.
STUCK_SECONDS = 45

# Which turn a fact came from is not stored, so the temporary database logs it. The
# turn being examined is the oldest one still open.
LOG_FACTS = """
CREATE TABLE noted_log (turn_id INTEGER, text TEXT);
CREATE TRIGGER log_noted AFTER INSERT ON facts BEGIN
    INSERT INTO noted_log
    SELECT MIN(id), NEW.text FROM turns WHERE facts_examined = 0;
END;
"""


def start(program, folder, database, settings, output):
    env = {
        **settings,
        "PATH": "",
        "HOME": str(folder),
        "JARVIS_ARCHIVE_PATH": str(database),
        "JARVIS_ORB_PORT": "8769",
        # Empty values also stop Jarvis's own .env loading from setting them.
        **dict.fromkeys(("JARVIS_TTS_ENGINE", "JARVIS_STT_BASE_URL", "JARVIS_STT_MODEL",
                         "JARVIS_CAPTURE_DEVICE", "JARVIS_CALENDAR_TOKEN_FILE",
                         "JARVIS_SEARCH_URL"), ""),
    }
    return subprocess.Popen([program], cwd=folder, env=env, stdin=subprocess.PIPE,
                            stdout=output, stderr=subprocess.STDOUT, start_new_session=True)


def stop(jarvis):
    if jarvis.poll() is None:
        os.killpg(jarvis.pid, signal.SIGTERM)
        try:
            jarvis.wait(10)
        except subprocess.TimeoutExpired:
            os.killpg(jarvis.pid, signal.SIGKILL)
            jarvis.wait()
    jarvis.stdin.close()


def wait_until(is_done, jarvis, seconds):
    deadline = time.monotonic() + seconds
    while not is_done():
        if jarvis.poll() is not None or time.monotonic() > deadline:
            return False
        time.sleep(0.2)
    return True


def seed(database, conversations):
    with closing(sqlite3.connect(database, timeout=10)) as connection, connection:
        connection.executescript(LOG_FACTS)
        session = connection.execute(
            "INSERT INTO sessions (started_at_unix_ms) VALUES (1)").lastrowid
        for turn, conversation in enumerate(conversations, 1):
            connection.execute(
                "INSERT INTO turns (id, session_id, created_at_unix_ms, user_text, assistant_text,"
                " outcome) VALUES (?, ?, 1, ?, 'Very well.', 'completed')",
                (turn, session, conversation["said"]))
            connection.execute(
                "INSERT INTO sources (kind, turn_id, created_at_unix_ms)"
                " VALUES ('conversation', ?, 1)", (turn,))


def examined(database):
    with closing(sqlite3.connect(database, timeout=10)) as connection:
        done = connection.execute("SELECT COUNT(*) FROM turns WHERE facts_examined = 1").fetchone()[0]
        noted = connection.execute("SELECT turn_id, text FROM noted_log").fetchall()
    return done, noted


def score(conversation, noted):
    """The wanted patterns that no fact fits, and the facts that fit no pattern."""
    def fits(pattern, fact):
        return re.search(pattern, fact, re.IGNORECASE) is not None
    wanted = conversation["facts"]
    missed = [pattern for pattern in wanted if not any(fits(pattern, fact) for fact in noted)]
    true = wanted + conversation.get("also", [])
    extra = [fact for fact in noted if not any(fits(pattern, fact) for pattern in true)]
    return missed, extra


def note_all(program, settings, conversations, folder):
    """What was noted of each conversation, and how many were examined."""
    database, log = folder / "jarvis.sqlite3", folder / "output.log"

    def is_ready():
        return b"You> " in log.read_bytes()

    with open(log, "wb") as output:
        # The first start only makes the database.
        jarvis = start(program, folder, database, settings, output)
        try:
            if not wait_until(is_ready, jarvis, READY_SECONDS):
                raise CheckError("Jarvis did not become ready.")
        finally:
            stop(jarvis)
        seed(database, conversations)
        jarvis = start(program, folder, database, settings, output)
        try:
            done, noted = 0, []
            while done < len(conversations):
                before = done
                if not wait_until(lambda: examined(database)[0] > before, jarvis, STUCK_SECONDS):
                    break
                done, noted = examined(database)
        finally:
            stop(jarvis)
    return done, noted


def report(conversations, done, noted):
    wanted = found = extra_facts = 0
    lines = []
    for turn, conversation in enumerate(conversations[:done], 1):
        facts = [text for at, text in noted if at == turn]
        missed, extra = score(conversation, facts)
        wanted += len(conversation["facts"])
        found += len(conversation["facts"]) - len(missed)
        extra_facts += len(extra)
        if missed or extra:
            lines.append(f"FAIL {conversation['id']:4} {conversation['said']}")
            lines += [f"       missed: {pattern}" for pattern in missed]
            lines += [f"       too many: {fact}" for fact in extra]
    lines.append(f"noted {found} of {wanted} facts, and {extra_facts} too many,"
                 f" in {done} of {len(conversations)} conversations")
    return lines


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("program")
    parser.add_argument("--base-url")
    parser.add_argument("--health-url")
    parser.add_argument("--model")
    parser.add_argument("--save", help="write what was noted to this file, to compare runs")
    given = parser.parse_args()
    conversations = json.loads(CONVERSATIONS.read_text(encoding="utf-8"))
    try:
        settings = read_settings(REPO / ".env", os.environ)
        for name, value in (("BASE_URL", given.base_url), ("HEALTH_URL", given.health_url),
                            ("MODEL", given.model)):
            if value:
                settings[f"LOCAL_LLM_{name}"] = value
        began = time.monotonic()
        with tempfile.TemporaryDirectory(prefix="jarvis-note-check-") as folder:
            done, noted = note_all(str(Path(given.program).resolve()), settings, conversations,
                                   Path(folder))
    except CheckError as error:
        sys.exit(str(error))
    print("\n".join(report(conversations, done, noted)))
    print(f"{time.monotonic() - began:.0f} s")
    if given.save:
        Path(given.save).write_text(json.dumps(noted, indent=1) + "\n", encoding="utf-8")
    sys.exit(done < len(conversations))


if __name__ == "__main__":
    main()
