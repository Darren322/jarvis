#!/usr/bin/env python3
"""Score what Jarvis brings up without being asked, on made-up conversations.

    python3 scripts/model-check/recall_check.py target/release/jarvis [--save FILE]

Run it from a checkout on the 8 GB Pi (standard library only). The program says the
conversations of recall.json to itself on a temporary database, embeds them on the
real embedding server, and is then asked each question in a fresh copy. A stand-in
on localhost answers for the model at once, so Gemma is not used; the request it is
sent shows what the program brought up. No real database is opened, and only the
model and embedding settings are read from .env; the model's addresses are
replaced with the stand-in's.

A question either has the things it should find or none. HIT and OK are right,
MISS is nothing found, WRONG is anything brought up that the question does not
have, FAIL is a clock or timer question that waited for a search, and NORUN is no
result, which never counts as right. Beside each question are the nearest memories
with their cosine, `w` for every subject word and `*` for strong.

The bar is chosen on the `choose` questions and checked on the `check` ones: the
last lines say which bars do best on the first, and what that bar does on the
second. `final` was written after both had been seen, for the bar as it now is; once a
bar has been changed because of it, it needs new questions too. The bar itself is `UNASKED_BAR` in src/features/memory/look_back.rs.
"""

import argparse
import contextlib
import http.server
import json
import os
import re
import sqlite3
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from pathlib import Path
from queue import Queue

from model_check import REPO, CheckError, read_settings
from note_check import stop, wait_until

DATA = Path(__file__).resolve().parent / "recall.json"
SETS = ("choose", "check", "final")
WORKERS = 4
SEED_PORT = 8770
READY_SECONDS = 30
ANSWER_SECONDS = 45
EMBED_SECONDS = 60
# Jarvis sends the model at most this many memories.
MOST_BROUGHT_UP = 2
DAY_MS = 24 * 60 * 60 * 1000

LINE = re.compile(r"Memory look back: (.*)")
SEARCHED = re.compile(r"elapsed=(\S+) brought_up=(\d+) bar_with_words=([\d.]+) bar_alone=(\S+)")
CANDIDATE = re.compile(r"\[source=(\d+) cosine=(-?[\d.]+) words=(yes|no) strong=(yes|no)\]")
MEMORY = re.compile(r"<file id: [^>\n]*>\n(.*?)\n</file>", re.DOTALL)


class Model(http.server.BaseHTTPRequestHandler):
    """Stands in for Gemma: answers "NONE" at once and keeps what it was sent."""

    def log_message(self, *args):
        pass

    def reply(self, content_type, body):
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.reply("application/json", b"{}")

    def do_POST(self):
        length = int(self.headers.get("Content-Length", 0))
        self.server.requests.append(json.loads(self.rfile.read(length)))
        deltas = (({"role": "assistant", "content": "NONE"}, None), ({}, "stop"))
        chunks = [{"id": "c", "object": "chat.completion.chunk", "created": 0, "model": "stand-in",
                   "choices": [{"index": 0, "delta": delta, "finish_reason": reason}]}
                  for delta, reason in deltas]
        body = "".join(f"data: {json.dumps(chunk)}\n\n" for chunk in chunks) + "data: [DONE]\n\n"
        self.reply("text/event-stream", body.encode())


@contextlib.contextmanager
def stand_in():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Model)
    server.requests = []
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        yield server
    finally:
        server.shutdown()
        server.server_close()


@contextlib.contextmanager
def jarvis(program, folder, database, settings, model, port):
    """One running Jarvis and the file its output goes to."""
    url = f"http://127.0.0.1:{model.server_address[1]}"
    env = {
        **settings,
        "LOCAL_LLM_BASE_URL": f"{url}/v1",
        "LOCAL_LLM_HEALTH_URL": f"{url}/health",
        "PATH": "",
        "HOME": str(folder),
        "JARVIS_ARCHIVE_PATH": str(database),
        "JARVIS_ORB_PORT": str(port),
        # Empty values also stop Jarvis's own .env loading from setting them.
        **dict.fromkeys(("JARVIS_TTS_ENGINE", "JARVIS_STT_BASE_URL", "JARVIS_STT_MODEL",
                         "JARVIS_CAPTURE_DEVICE", "JARVIS_CALENDAR_TOKEN_FILE",
                         "JARVIS_SEARCH_URL"), ""),
    }
    log = database.with_suffix(".log")
    with open(log, "wb") as output:
        process = subprocess.Popen([program], cwd=folder, env=env, stdin=subprocess.PIPE,
                                   stdout=output, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            if not wait_until(lambda: b"You> " in log.read_bytes(), process, READY_SECONDS):
                raise CheckError("Jarvis did not become ready.")
            yield process, log
        finally:
            stop(process)


def say(process, line):
    process.stdin.write(f"{line}\n".encode())
    process.stdin.flush()


def query(database, sql):
    with closing(sqlite3.connect(database, timeout=10)) as connection, connection:
        return connection.execute(sql).fetchall()


def turns_of(data):
    """(key, what was said, how many days ago), oldest first."""
    conversations = sorted(data["conversations"], key=lambda one: -one["days_ago"])
    return [(key, said, one["days_ago"])
            for one in conversations for key, said in one["said"].items()]


def seed(program, folder, settings, model, turns):
    """A database in which Jarvis has heard every turn, each on its day."""
    database = folder / "seed.sqlite3"
    with jarvis(program, folder, database, settings, model, SEED_PORT) as (process, _):
        for number, (_, said, _) in enumerate(turns, 1):
            say(process, said)
            heard = lambda: query(database, "SELECT COUNT(*) FROM turns")[0][0] >= number
            if not wait_until(heard, process, ANSWER_SECONDS):
                raise CheckError(f"Jarvis did not take in: {said}")
        embedded = lambda: query(database, "SELECT COUNT(*) FROM memories"
                                 " WHERE embedding_model IS NULL")[0][0] == 0
        if not wait_until(embedded, process, EMBED_SECONDS):
            raise CheckError("The memories were not embedded. Is the embedding server up?")
    memories = query(database, "SELECT COUNT(*) FROM memories WHERE conversation_text = 'user'")
    if memories[0][0] != len(turns):
        raise CheckError(f"{memories[0][0]} memories for {len(turns)} turns.")
    now = int(time.time() * 1000)
    with closing(sqlite3.connect(database, timeout=10)) as connection, connection:
        for _, said, days_ago in turns:
            at = now - days_ago * DAY_MS
            turn = connection.execute("SELECT id FROM turns WHERE user_text = ?", (said,)).fetchone()[0]
            connection.execute("UPDATE turns SET created_at_unix_ms = ?, facts_examined = 1"
                               " WHERE id = ?", (at, turn))
            connection.execute("UPDATE sources SET created_at_unix_ms = ? WHERE turn_id = ?",
                               (at, turn))
    return database


def strings(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, list):
        for item in value:
            yield from strings(item)
    elif isinstance(value, dict):
        for item in value.values():
            yield from strings(item)


def brought_up(requests, asked):
    """The memory texts in the request that asked `asked`; None if none did."""
    for request in requests:
        messages = request.get("messages", [])
        if messages and any(text.startswith(asked) for text in strings(messages[-1].get("content"))):
            blocks = [block for message in messages
                      for text in strings(message.get("content")) for block in MEMORY.findall(text)]
            # A document's properties are its first line.
            return [block.split("\n", 1)[1] if block.startswith("<metadata ") else block
                    for block in blocks]
    return None


def parse_line(output, sources):
    """What the program's diagnostics say of its look back; None without the line."""
    found = LINE.search(output)
    if not found:
        return None
    line = found.group(1).strip()
    if line.startswith("gave up"):
        return {"gave_up": line}
    searched = SEARCHED.match(line)
    if not searched:
        return {"candidates": []}
    elapsed, sent, with_words, alone = searched.groups()
    return {
        "elapsed": elapsed,
        "sent": int(sent),
        "bar": (float(with_words), None if alone == "none" else float(alone)),
        "candidates": [(sources.get(int(source), f"source {source}"), float(cosine),
                        words == "yes", strong == "yes")
                       for source, cosine, words, strong in CANDIDATE.findall(line)],
    }


def verdict(question, found, look_back):
    """`found` is the keys brought up, None when the model was sent no request."""
    finds = set(question["finds"])
    if found is None or (look_back or {}).get("gave_up"):
        return "NORUN"
    if question.get("tool"):
        if look_back is not None:
            return "FAIL"
    elif look_back is None:
        return "NORUN"
    if set(found) - finds:
        return "WRONG"
    if not finds:
        return "OK"
    return "HIT" if set(found) & finds else "MISS"


def ask(program, folder, seeded, settings, models, question, keys_by_text, sources):
    model, port = models.get()
    try:
        database = folder / f"{question['id']}.sqlite3"
        with closing(sqlite3.connect(seeded)) as source, closing(sqlite3.connect(database)) as copy:
            source.backup(copy)
        model.requests.clear()
        with jarvis(program, folder, database, settings, model, port) as (process, log):
            say(process, question["ask"])
            answered = lambda: b"Model stage:" in log.read_bytes()
            done = wait_until(answered, process, ANSWER_SECONDS)
        output = log.read_text(encoding="utf-8", errors="replace")
        texts = brought_up(model.requests, question["ask"]) if done else None
    except CheckError as error:
        output, texts = str(error), None
    finally:
        models.put((model, port))
    found = None if texts is None else [keys_by_text.get(text, "?") for text in texts]
    look_back = parse_line(output, sources)
    return {"question": question, "found": found, "look_back": look_back,
            "verdict": verdict(question, found, look_back)}


def run(program, settings, data, folder):
    turns = turns_of(data)
    keys_by_text = {said: key for key, said, _ in turns}
    with contextlib.ExitStack() as servers:
        models = Queue()
        for worker in range(WORKERS):
            models.put((servers.enter_context(stand_in()), SEED_PORT + 1 + worker))
        model, port = models.get()
        seeded = seed(program, folder, settings, model, turns)
        models.put((model, port))
        sources = {source: keys_by_text[said] for source, said in query(
            seeded, "SELECT s.id, t.user_text FROM sources s JOIN turns t ON t.id = s.turn_id")}
        with ThreadPoolExecutor(WORKERS) as pool:
            return list(pool.map(
                lambda question: ask(program, folder, seeded, settings, models, question,
                                     keys_by_text, sources),
                data["questions"]))


def shown(result):
    look_back = result["look_back"]
    if look_back is None:
        nearest = "no search"
    elif "gave_up" in look_back:
        nearest = look_back["gave_up"]
    elif not look_back["candidates"]:
        nearest = "not searched" if "elapsed" not in look_back else "nothing near"
    else:
        nearest = "  ".join(f"{key} {cosine:.3f}{'w' if words else ''}{'*' if strong else ''}"
                            for key, cosine, words, strong in look_back["candidates"][:3])
    found = ",".join(result["found"] or []) or "-"
    question = result["question"]
    return (f"{result['verdict']:5} {question['id']:4} {question['ask'][:40]:40} "
            f"found {found:14} | {nearest}")


def is_strong(bar, cosine, words):
    with_words, alone = bar
    return words and cosine >= with_words or alone is not None and cosine >= alone


def score_at(results, bar):
    """(found, to find, wrong) as `bar` would have it, from the scores alone."""
    hits = wanted = wrong = 0
    for result in results:
        finds = set(result["question"]["finds"])
        candidates = (result["look_back"] or {}).get("candidates", [])
        found = [key for key, cosine, words, _ in candidates if is_strong(bar, cosine, words)]
        found = set(found[:MOST_BROUGHT_UP])
        wanted += bool(finds)
        wrong += bool(found - finds)
        hits += bool(found & finds) and not found - finds
    return hits, wanted, wrong


def disagreements(results):
    """Candidates the sweep's rule judges otherwise than the program did."""
    odd = []
    for result in results:
        look_back = result["look_back"] or {}
        for key, cosine, words, strong in look_back.get("candidates", []):
            limits = [limit for limit in look_back["bar"] if limit is not None]
            # The line rounds to four places.
            on_the_edge = any(abs(cosine - limit) < 0.0001 for limit in limits)
            if not on_the_edge and is_strong(look_back["bar"], cosine, words) != strong:
                odd.append((result["question"]["id"], key))
    return odd


def bar_words(bar):
    alone = "none" if bar[1] is None else f"{bar[1]:.2f}"
    return f"with_words {bar[0]:.2f}, alone {alone}"


def sweep(results):
    """The bars that bring up the fewest wrong memories and then find the most, on
    the choosing set; the strictest first: words required over a cosine alone, then
    the higher cosine."""
    choosing = [result for result in results
                if result["question"]["set"] == "choose" and result["verdict"] != "NORUN"]
    with_words = [step / 100 for step in range(95, 54, -1)]
    alone = [None] + [step / 100 for step in range(97, 59, -1)]
    scored = [((a, b), score_at(choosing, (a, b))) for b in alone for a in with_words]
    best = min((wrong, -hits) for _, (hits, _, wrong) in scored)
    return [bar for bar, (hits, _, wrong) in scored if (wrong, -hits) == best]


def summary(results):
    lines = []
    for name in SETS:
        mine = [result for result in results if result["question"]["set"] == name]
        count = lambda wanted: sum(result["verdict"] == wanted for result in mine)
        to_find = sum(bool(result["question"]["finds"]) for result in mine)
        lines.append(f"{name}: found {count('HIT')} of {to_find}, wrong on {count('WRONG')}"
                     f" of {len(mine)} questions, {count('FAIL')} waited that should not,"
                     f" {count('NORUN')} did not run")
    times = [result["look_back"]["elapsed"] for result in results
             if result["look_back"] and "elapsed" in result["look_back"]]
    if times:
        seconds = sorted(as_seconds(value) for value in times)
        lines.append(f"a look back took {statistics.median(seconds) * 1000:.0f} ms (median),"
                     f" {seconds[-1] * 1000:.0f} ms at most")
    best = sweep(results)
    if best:
        checking = [result for result in results
                    if result["question"]["set"] == "check" and result["verdict"] != "NORUN"]
        strictest = best[0]
        for name, mine in (("choose", [result for result in results
                                       if result["question"]["set"] == "choose"
                                       and result["verdict"] != "NORUN"]),
                           ("check", checking)):
            hits, wanted, wrong = score_at(mine, strictest)
            lines.append(f"strictest best bar ({bar_words(strictest)}) on {name}:"
                         f" found {hits} of {wanted}, wrong on {wrong}")
        lows = [bar[0] for bar in best]
        alones = [bar[1] for bar in best if bar[1] is not None]
        span = f"with_words {min(lows):.2f} to {max(lows):.2f}"
        span += f", alone {min(alones):.2f} to {max(alones):.2f}" if alones else ""
        span += " or none" if any(bar[1] is None for bar in best) else ""
        lines.append(f"bars that do as well on choose lie within: {span}")
    return lines


def as_seconds(duration):
    """A Rust `Duration` as it is printed: 48.1ms, 1.0s, 950µs."""
    number, unit = re.fullmatch(r"([\d.]+)(\D+)", duration).groups()
    return float(number) * {"s": 1, "ms": 1e-3, "µs": 1e-6, "ns": 1e-9}[unit]


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("program")
    parser.add_argument("--save", help="write every question's scores to this file")
    given = parser.parse_args()
    data = json.loads(DATA.read_text(encoding="utf-8"))
    began = time.monotonic()
    try:
        settings = read_settings(REPO / ".env", os.environ)
        with tempfile.TemporaryDirectory(prefix="jarvis-recall-check-") as folder:
            results = run(str(Path(given.program).resolve()), settings, data, Path(folder))
    except CheckError as error:
        sys.exit(str(error))
    for result in results:
        print(shown(result))
    bar = next((result["look_back"]["bar"] for result in results
                if result["look_back"] and "bar" in result["look_back"]), None)
    if bar:
        print(f"the program's bar: {bar_words(bar)}")
    print("\n".join(summary(results)))
    print(f"{time.monotonic() - began:.0f} s")
    if given.save:
        Path(given.save).write_text(json.dumps(results, indent=1) + "\n", encoding="utf-8")
    odd = disagreements(results)
    if odd:
        sys.exit(f"The sweep's rule differs from the program's for: {odd}")
    sys.exit(any(result["verdict"] == "NORUN" for result in results))


if __name__ == "__main__":
    main()
