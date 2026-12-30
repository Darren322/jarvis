#!/usr/bin/env python3
"""Ask the real Jarvis a fixed list of questions and say how many it got right.

    python3 scripts/model-check/model_check.py target/release/jarvis [--only C1,C2]
        [--save name] [--against name]

Run it from a checkout on the 8 GB Pi (standard library only). Each question gets
its own Jarvis, on its own temporary database, with speech and microphone off and a
pretend screen connected. A relay on localhost stands between Jarvis and the model server, to see which
tool the model asked for. Only the model and embedding settings are read from
.env: no login, no key and no real database. The questions are in questions.json
beside this file, and docs/agents/pi.md says how to build for the calendar ones.
"""

import argparse
import base64
import contextlib
import hashlib
import http.client
import http.server
import json
import os
import re
import shutil
import signal
import socket
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime, timedelta
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
QUESTIONS = HERE / "questions.json"
RESULTS = REPO / "data" / "model-check"  # git-ignored

SETTINGS = (
    "LOCAL_LLM_BASE_URL",
    "LOCAL_LLM_HEALTH_URL",
    "LOCAL_LLM_MODEL",
    "JARVIS_EMBEDDING_BASE_URL",
    "JARVIS_EMBEDDING_MODEL",
)
# The order they run in: one group's requests start alike, so they share the
# model server's prompt cache.
STATES = ("empty", "facts", "calendar", "search")
# These need the build that talks to the fake Google. `search` is Jarvis with all
# he can have: the made-up facts, the calendar and web search.
CALENDAR_STATES = ("calendar", "search")
FACTS_STATES = ("facts", "search")
MONTHS = ("january", "february", "march", "april", "may", "june", "july", "august", "september",
          "october", "november", "december")
FRIDAY = 4
# The most events the calendar tool writes as lines, so the ones an answer can name.
SPOKEN_EVENTS = 3
TEMP_PREFIX = "jarvis-model-check-"

READY_SECONDS = 30
# A cold read of the prompt takes 30 to 40 s on the 16 GB Pi.
WARMUP_SECONDS = 90
ANSWER_SECONDS = 90
EMBED_SECONDS = 10
UPSTREAM_SECONDS = 120
SCREEN_SECONDS = 5
# An origin Jarvis accepts by default (src/config/orb.rs).
SCREEN_ORIGIN = "http://localhost:8766"

# The calendar build is told apart by the addresses compiled into it.
FAKE_GOOGLE_PORT = 8790
FAKE_GOOGLE_URL = f"http://127.0.0.1:{FAKE_GOOGLE_PORT}/".encode()
REAL_GOOGLE = (b"oauth2.googleapis.com", b"www.googleapis.com/calendar")

# Jarvis prints one for every model run, also a failed one, on stderr.
RUN_OUTCOME = re.compile(r"^Run diagnostics: outcome=(\w+)", re.MULTILINE)
# Jarvis gives up on a run at 30 s, by its run deadline or its HTTP client. A run
# that failed that late was slow. An earlier failure is what the model sent.
GAVE_UP_SECONDS = 29
TOO_SLOW = "the model did not finish within Jarvis's 30 s"
STATE_LINE = re.compile(r"^\[(idle|thinking|speaking|listening|transcribing)\]")
PLACEHOLDER = re.compile(r"\{([a-z][a-z0-9_]*)\}")
PARTS = ("tool", "args", "answer")


class CheckError(Exception):
    """The check cannot start. One plain sentence, never holding a secret."""


class DidNotRun(Exception):
    """One question got no verdict: a timeout, a crash or a server that is down."""


# The questions -----------------------------------------------------------------


def load_questions(path):
    """The list as written, checked so that a typing mistake stops the run at once."""
    try:
        with open(path, encoding="utf-8") as source:
            suite = json.load(source)
    except (OSError, ValueError) as error:
        raise CheckError(f"Could not read the question list {path}: {error}") from None
    now = datetime.now().astimezone()
    values = placeholders(now, now, fake_events(suite.get("events", []), now))
    seen = set()
    for question in suite["questions"]:
        name = question.get("id", "?")
        known = {"id", "state", "setup", "reset", "ask", "tool", "args", "has", "lacks", "known_wrong",
                 "screen"}
        if set(question) - known or not {"id", "ask", "tool"} <= set(question):
            raise CheckError(f"Question {name} has a missing or unknown key.")
        if name in seen:
            raise CheckError(f"Two questions have the id {name}.")
        seen.add(name)
        if question.get("state", "empty") not in STATES:
            raise CheckError(f"Question {name} has an unknown state.")
        for pattern in question.get("has", []) + question.get("lacks", []):
            try:
                re.compile(fill(pattern, values))
            except (re.error, KeyError):
                raise CheckError(f"Question {name} has a bad pattern: {pattern}") from None
    return suite


def fingerprint(question, suite):
    """Changes when the question or the state it needs does, so that two results
    are compared only when they answered the same thing."""
    state = question.get("state", "empty")
    asked = {key: value for key, value in question.items() if key != "known_wrong"}
    held = [asked, suite.get("facts") if state in FACTS_STATES else None]
    held.append(suite.get("events") if state in CALENDAR_STATES else None)
    if state == "search":
        held.append(suite.get("pages"))
    text = json.dumps(held, sort_keys=True)
    return hashlib.sha256(text.encode()).hexdigest()[:16]


def next_date(today, day, month=None):
    """The first date from `today` on with this day of the month, and this month."""
    date = today
    while date.day != day or month not in (None, date.month):
        date += timedelta(days=1)
    return date


def next_month(today):
    """The first day of the month after `today`'s."""
    return next_date(today + timedelta(days=1), 1)


def friday_date(today, day):
    """The next date numbered `day` if it is a Friday, else the coming Friday, as
    the calendar tool reads "Friday the 8th"."""
    numbered = next_date(today, day)
    if numbered.weekday() == FRIDAY:
        return numbered
    return today + timedelta(days=(FRIDAY - today.weekday()) % 7)


def dated_day(day, today):
    """The date a `day` of the list stands for: `next_month`, `march` (its 1st, or
    today while it is on), `january 5`, `the 20th` or `friday the 8th`. None for
    any other `day`."""
    words = str(day).split()
    number = int(re.sub(r"\D", "", words[-1]) or 0) if words else 0
    if words == ["next_month"]:
        return next_month(today)
    if len(words) == 1 and words[0] in MONTHS:
        month = MONTHS.index(words[0]) + 1
        return today if today.month == month else next_date(today, 1, month)
    if len(words) == 2 and words[0] in MONTHS:
        return next_date(today, number, MONTHS.index(words[0]) + 1)
    if len(words) == 2 and words[0] == "the":
        return next_date(today, number)
    if words[:2] == ["friday", "the"]:
        return friday_date(today, number)
    return None


def still_ahead(now, earliest):
    """Today, from `earliest` or a little after `now`, to the end of the day."""
    midnight = now.replace(hour=0, minute=0, second=0, microsecond=0)
    start = max(now + timedelta(minutes=20), earliest)
    start += timedelta(minutes=-start.minute % 5, seconds=-start.second,
                       microseconds=-start.microsecond)
    start = min(start, midnight.replace(hour=23, minute=55))
    return start, midnight.replace(hour=23, minute=59)


def fake_events(specs, now):
    """Made-up events placed around `now`, in order of start.

    `day` is `tonight`, `tomorrow`, `friday` (today included), `next_tuesday` (of
    next week), a number of days from today or a date (`dated_day`). A `tonight`
    event is after 18:00 and, like a dated one that falls today, still ahead of
    `now`, whatever the hour.
    """
    midnight = now.replace(hour=0, minute=0, second=0, microsecond=0)
    weekday = now.weekday()
    events = []
    for spec in specs:
        day = spec["day"]
        date = dated_day(day, now.date())
        if day == "tonight":
            start, end = still_ahead(now, midnight.replace(hour=18, minute=30))
        elif date == now.date():
            clock = spec["from"]
            start, end = still_ahead(now, midnight.replace(hour=int(clock[:2]), minute=int(clock[3:])))
        else:
            if date is not None:
                days = (date - now.date()).days
            elif day == "tomorrow":
                days = 1
            elif day == "friday":
                days = (4 - weekday) % 7
            elif day == "next_tuesday":
                days = 7 - weekday + 1
            else:
                days = int(day)
            start, end = (
                midnight + timedelta(days=days, hours=int(clock[:2]), minutes=int(clock[3:]))
                for clock in (spec["from"], spec["to"])
            )
        events.append((start, end, spec["title"], spec.get("place"), spec.get("declined", False)))
    return sorted(events, key=lambda event: event[0])


def clock_pattern(moment):
    """The ways a time of day is said: 7:05, 07:05, 19:05 and, on the hour, 7 pm."""
    hour, minute = moment.hour % 12 or 12, moment.minute
    half = "a" if moment.hour < 12 else "p"
    ways = [rf"(?<![\d:])0?{hour}:{minute:02}(?!\d)", rf"(?<!\d){moment.hour}:{minute:02}(?!\d)"]
    if minute == 0:
        ways.append(rf"(?<![\d:]){hour}\s*{half}\.?m")
    return "(?:" + "|".join(ways) + ")"


def date_pattern(moment):
    day, month = moment.day, moment.strftime("%B")
    nth = rf"{day}(?:st|nd|rd|th)?(?!\d)"
    return rf"(?:{month},? (?:the )?{nth}|(?<!\d){nth}(?: of)? {month}|(?<!\d){day}(?:st|nd|rd|th))"


def title_pattern(events, asked, in_range):
    """The first word of each event the tool would name for the dates `in_range`
    takes, asked at `asked`. None when there is none."""
    titles = [title for start, end, title, _, declined in events
              if not declined and end > asked and in_range(start.date())][:SPOKEN_EVENTS]
    if not titles:
        return None
    return "(?:" + "|".join(re.escape(title.split()[0]) for title in titles) + ")"


def dated_titles(asked, events):
    """The titles for the months and dates the questions ask about."""
    today = asked.date()
    following = next_month(today)
    march = dated_day("march", today)
    ranges = {
        "next_month_title": lambda date: (date.year, date.month) == (following.year, following.month),
        "march_title": lambda date: (date.year, date.month) == (march.year, march.month),
        "january_5_title": lambda date: date == dated_day("january 5", today),
        "the_20th_title": lambda date: date == dated_day("the 20th", today),
        "friday_8th_title": lambda date: date == dated_day("friday the 8th", today),
    }
    found = {name: title_pattern(events, asked, in_range) for name, in_range in ranges.items()}
    return {name: pattern for name, pattern in found.items() if pattern}


def placeholders(asked, answered, events):
    """What `{name}` in a pattern stands for, for a question asked at `asked`."""
    minute = asked.replace(second=0, microsecond=0) - timedelta(minutes=1)
    minutes = []
    while minute <= answered + timedelta(minutes=1) and len(minutes) < 10:
        minutes.append(clock_pattern(minute))
        minute += timedelta(minutes=1)
    tomorrow = asked + timedelta(days=1)
    values = {
        "now_time": "(?:" + "|".join(minutes) + ")",
        "today_weekday": asked.strftime("%A"),
        "today_date": date_pattern(asked),
        "tomorrow_weekday": tomorrow.strftime("%A"),
        "tomorrow_date": date_pattern(tomorrow),
    }
    values.update(dated_titles(asked, events))
    upcoming = [event for event in events if event[0] >= asked and not event[4]]
    if upcoming:
        values["next_event_time"] = clock_pattern(upcoming[0][0])
    return values


def fill(pattern, values):
    return PLACEHOLDER.sub(lambda found: values[found.group(1)], pattern)


# Scoring -----------------------------------------------------------------------


def argument_matches(wanted, given):
    """`null` means absent; a string is a pattern for the whole value; a list
    holds patterns that each have to be found in some item of the value."""
    if wanted is None:
        return given is None
    if isinstance(wanted, list):
        return isinstance(given, list) and all(
            any(isinstance(item, str) and re.search(pattern, item, re.IGNORECASE) for item in given)
            for pattern in wanted)
    if isinstance(wanted, str):
        return isinstance(given, str) and re.fullmatch(wanted, given, re.IGNORECASE) is not None
    return type(wanted) is type(given) and wanted == given


def arguments_match(wanted, given):
    """Only the named arguments matter. A list of objects means any one of them."""
    try:
        arguments = json.loads(given or "{}")
    except ValueError:
        return False
    if not isinstance(arguments, dict):
        return False
    choices = wanted if isinstance(wanted, list) else [wanted]
    return any(
        all(argument_matches(value, arguments.get(key)) for key, value in choice.items())
        for choice in choices
    )


def score(question, calls, answer, values):
    """Tool, arguments and answer, each on its own. `calls` is what the model asked
    for, as (name, arguments) pairs. `args` is None when none are expected."""
    wanted = question["tool"]
    tool = [name for name, _ in calls] == ([] if wanted is None else [wanted])
    args = None
    if "args" in question:
        args = tool and arguments_match(question["args"], calls[0][1])
    said = answer.replace("’", "'")

    def found(pattern):
        return re.search(fill(pattern, values), said, re.IGNORECASE) is not None

    right = (
        bool(said.strip())
        and all(found(pattern) for pattern in question.get("has", []))
        and not any(found(pattern) for pattern in question.get("lacks", []))
    )
    return {"tool": tool, "args": args, "answer": right}


def is_right(result):
    return result["outcome"] == "right"


def outcome_of(parts):
    return "right" if all(parts[part] is not False for part in PARTS) else "wrong"


# Comparing and reporting -------------------------------------------------------


def compare(old, new):
    """What got better and worse between two results' `questions`."""
    found = {"better": [], "worse": [], "not compared": [], "question changed": [], "new": []}
    for name, now in new.items():
        before = old.get(name)
        if before is None:
            found["new"].append(name)
        elif before["spec"] != now["spec"]:
            found["question changed"].append(name)
        elif "did_not_run" in (before["outcome"], now["outcome"]):
            if before["outcome"] != now["outcome"]:
                which = "before" if before["outcome"] == "did_not_run" else "now"
                found["not compared"].append(f"{name} (did not run {which})")
        else:
            gained = [part for part in PARTS if now[part] and before[part] is False]
            lost = [part for part in PARTS if before[part] and now[part] is False]
            if lost:
                found["worse"].append(f"{name} ({', '.join(lost)})")
            elif gained:
                found["better"].append(f"{name} ({', '.join(gained)})")
    missing = [name for name in old if name not in new]
    return found, missing


def comparison_lines(name, old, new):
    found, missing = compare(old, new)
    lines = [f"against {name}:"]
    for label, names in found.items():
        if names or label in ("better", "worse"):
            lines.append(f"  {label}: {', '.join(names) if names else 'nothing'}")
    if missing:
        lines.append(f"  not in this run: {len(missing)}")
    return lines


def question_lines(question, result):
    reason = question.get("known_wrong")
    word = {"right": "ok", "wrong": "FAIL", "did_not_run": "NORUN"}[result["outcome"]]
    if reason:
        word = "known-" + word
    marks = " ".join(
        f"{part}={'-' if result[part] is None else 'ok' if result[part] else 'NO'}" for part in PARTS
    )
    if result["outcome"] == "did_not_run":
        marks = result["note"]
    lines = [f"{word:10} {question['id']:4} {marks:32} {result['seconds']:5.1f}s  {question['ask']}"]
    if result["outcome"] == "wrong":
        calls = "; ".join(f"{name} {arguments}" for name, arguments in result["called"])
        lines.append(f"           called: {calls or 'nothing'}")
        lines.append(f"           said:   {' / '.join(result['said'].splitlines())[:200]}")
        if reason:
            lines.append(f"           known:  {reason}")
        elif result.get("note"):
            lines.append(f"           note:   {result['note']}")
    return lines


def summary(results, skipped, seconds):
    ran = [r for r in results.values() if r["outcome"] != "did_not_run"]
    counted = [r for r in ran if not r["known_wrong"]]
    known = [name for name, r in results.items() if r["known_wrong"]]
    parts = []
    for part in PARTS:
        judged = [r[part] for r in counted if r[part] is not None]
        parts.append(f"{part} {sum(judged)}/{len(judged)}")
    lines = [
        f"TOTAL {sum(map(is_right, counted))}/{len(counted)} right ({', '.join(parts)})"
        f" in {int(seconds // 60)}m{int(seconds % 60):02}s",
        f"did not run: {len(results) - len(ran)}; known wrong, counted apart: {len(known)}",
    ]
    fixed = [name for name in known if is_right(results[name])]
    if fixed:
        lines.append(f"known wrong but right this time (remove the mark?): {', '.join(fixed)}")
    if skipped:
        names, reason = skipped
        lines.append(f"skipped {len(names)} ({', '.join(names)}): {reason}")
    return lines


def result_path(folder, name):
    if not re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9._-]*", name):
        raise CheckError("A result name has only letters, digits, '.', '-' and '_'.")
    return Path(folder) / f"{name}.json"


def load_result(folder, name):
    try:
        with open(result_path(folder, name), encoding="utf-8") as source:
            return json.load(source)["questions"]
    except (OSError, ValueError, KeyError) as error:
        raise CheckError(f"Could not read the saved result {name!r}: {type(error).__name__}.") from None


# The relay to the model server, and the fake Google ----------------------------


def message_text(message):
    content = message.get("content")
    if isinstance(content, str):
        return content
    return "".join(part.get("text", "") for part in content or [] if isinstance(part, dict))


def chunk(delta, finish=None):
    body = {"id": "chatcmpl-check", "object": "chat.completion.chunk", "created": 0,
            "model": "model-check", "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]}
    return f"data: {json.dumps(body)}\n\n".encode()


def canned_stream(text=None, call=None):
    if call:
        function = {"name": call["name"], "arguments": json.dumps(call["arguments"])}
        delta = {"role": "assistant", "tool_calls": [
            {"index": 0, "id": "call_check", "type": "function", "function": function}]}
        parts = [chunk(delta), chunk({}, "tool_calls")]
    else:
        parts = [chunk({"role": "assistant", "content": text}), chunk({}, "stop")]
    return b"".join(parts) + b"data: [DONE]\n\n"


def add_tool_call_delta(calls, line):
    """Adds one server-sent line's pieces of tool calls to `calls`, by index."""
    if not line.startswith(b"data:"):
        return
    try:
        choices = json.loads(line[5:])["choices"]
        deltas = [call for choice in choices for call in choice["delta"].get("tool_calls") or []]
    except (ValueError, KeyError, TypeError, AttributeError):
        return
    for delta in deltas:
        call = calls.setdefault(delta.get("index", 0), ["", ""])
        function = delta.get("function") or {}
        call[0] += function.get("name") or ""
        call[1] += function.get("arguments") or ""


def serve(server):
    threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True).start()
    return server


@contextlib.contextmanager
def closing_server(server):
    serve(server)
    try:
        yield server
    finally:
        server.shutdown()
        server.server_close()


DIRECT = urllib.request.build_opener(urllib.request.ProxyHandler({}))


class Warmups:
    """How many warm-ups the model server is still reading, over the whole run."""

    def __init__(self):
        self.lock = threading.Lock()
        self.count = 0

    def __enter__(self):
        with self.lock:
            self.count += 1

    def __exit__(self, *exception):
        with self.lock:
            self.count -= 1


class Relay(http.server.ThreadingHTTPServer):
    """One Jarvis's way to the model server.

    Only the startup warm-up and the question itself reach the real server. Setup
    turns get the reply written in the question list, so they are the same every
    time and cost no model time. Anything else, such as the idle pass that notes
    facts, gets "NONE".
    """

    def __init__(self, settings, setup, ask, warmups):
        super().__init__(("127.0.0.1", 0), RelayHandler)
        self.warmups = warmups
        base = urlsplit(settings["LOCAL_LLM_BASE_URL"])
        health = urlsplit(settings["LOCAL_LLM_HEALTH_URL"])
        self.origin = f"{base.scheme}://{base.netloc}"
        self.health = settings["LOCAL_LLM_HEALTH_URL"]
        self.health_path = health.path
        self.setup = sorted((t for t in setup if isinstance(t, dict)), key=lambda t: -len(t["say"]))
        self.ask = ask
        self.asking = False
        self.warmed = threading.Event()
        self.calls = []
        self.errors = []
        address = f"http://127.0.0.1:{self.server_address[1]}"
        self.urls = {"LOCAL_LLM_BASE_URL": address + base.path,
                     "LOCAL_LLM_HEALTH_URL": address + health.path}

    def handle_error(self, request, client_address):
        pass  # Jarvis hanging up (a cancelled warm-up, a kill) is no news.


class RelayHandler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def reply(self, status, content_type, body):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        relay = self.server
        url = relay.health if self.path == relay.health_path else relay.origin + self.path
        try:
            with DIRECT.open(url, timeout=10) as upstream:
                self.reply(upstream.status, "application/json", upstream.read())
        except (OSError, urllib.error.URLError):
            self.reply(502, "text/plain", b"")

    def do_POST(self):
        relay = self.server
        body = self.rfile.read(int(self.headers.get("Content-Length", 0)))
        data = json.loads(body)
        messages = data.get("messages") or [{}]
        asked = next((message_text(m) for m in reversed(messages) if m.get("role") == "user"), "")
        warmup = 1 in (data.get("max_tokens"), data.get("max_completion_tokens"))
        if warmup and not relay.asking:
            try:
                with relay.warmups:
                    self.forward(body, question=False)
            finally:
                relay.warmed.set()
            return
        if not warmup and relay.asking and asked.startswith(relay.ask):
            self.forward(body, question=True)
            return
        text, call = "NONE", None
        turn = next((t for t in relay.setup if asked.startswith(t["say"])), None)
        if not relay.asking and turn and not warmup:
            text, call = turn.get("reply", "Done."), turn.get("call")
            if call and messages[-1].get("role") == "tool":
                call = None
        elif relay.asking and not warmup and data.get("tools"):
            # A conversation run that is not the question's: the score would be
            # of the canned reply.
            relay.errors.append("the relay did not recognise the question")
        self.reply(200, "text/event-stream", canned_stream(text, call))

    def forward(self, body, question):
        relay = self.server
        request = urllib.request.Request(
            relay.origin + self.path, body, {"Content-Type": "application/json"})
        calls, listening = {}, True
        try:
            with DIRECT.open(request, timeout=UPSTREAM_SECONDS) as upstream:
                try:
                    self.send_response(200)
                    self.send_header("Content-Type", "text/event-stream")
                    self.end_headers()
                except OSError:
                    listening = False
                for line in upstream:
                    if question and line.startswith((b'data: {"error"', b"error:")):
                        relay.errors.append("model server: error in the reply")
                    add_tool_call_delta(calls, line)
                    if listening:
                        try:
                            self.wfile.write(line)
                            self.wfile.flush()
                        except OSError:
                            listening = False  # Read on, so the server's cache fills.
        except (OSError, urllib.error.URLError, http.client.HTTPException) as error:
            if question:
                status = getattr(error, "code", None) or type(error).__name__
                relay.errors.append(f"model server: {status}")
                if listening:
                    with contextlib.suppress(OSError):
                        self.reply(502, "text/plain", b"")
        if question:
            relay.calls.extend((name, args) for name, args in (calls[i] for i in sorted(calls)))


class FakeGoogle(http.server.ThreadingHTTPServer):
    """Google's two addresses, with made-up events. Nothing contacts Google."""

    def __init__(self, events):
        super().__init__(("127.0.0.1", FAKE_GOOGLE_PORT), FakeGoogleHandler)
        self.events = events


class FakeGoogleHandler(RelayHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
        token = {"access_token": "fake", "expires_in": 3600, "token_type": "Bearer"}
        self.reply(200, "application/json", json.dumps(token).encode())

    def do_GET(self):
        query = {k: v[0] for k, v in parse_qs(urlsplit(self.path).query).items()}
        low, high = (datetime.fromisoformat(query[k].replace("Z", "+00:00"))
                     for k in ("timeMin", "timeMax"))
        hits = [e for e in self.server.events if e[0] < high and e[1] > low]
        items = []
        for start, end, title, place, declined in hits[: int(query["maxResults"])]:
            item = {"summary": title, "start": {"dateTime": start.isoformat()},
                    "end": {"dateTime": end.isoformat()}}
            if place:
                item["location"] = place
            if declined:
                item["attendees"] = [{"self": True, "responseStatus": "declined"}]
            items.append(item)
        self.reply(200, "application/json", json.dumps({"items": items}).encode())


class FakeSearch(http.server.ThreadingHTTPServer):
    """SearXNG, with the made-up pages of the first word that is searched for.
    Nothing is sent to a search engine."""

    def __init__(self, pages):
        super().__init__(("127.0.0.1", 0), FakeSearchHandler)
        self.pages = pages
        self.url = f"http://127.0.0.1:{self.server_port}"


class FakeSearchHandler(RelayHandler):
    def do_GET(self):
        asked = parse_qs(urlsplit(self.path).query).get("q", [""])[0].lower()
        found = next((pages for word, pages in self.server.pages.items() if word in asked), [])
        reply = {"results": found, "unresponsive_engines": []}
        self.reply(200, "application/json", json.dumps(reply).encode())


# Running Jarvis ----------------------------------------------------------------


class Children:
    """Every Jarvis started and not yet gone, so that stopping the run stops them."""

    def __init__(self):
        self.lock = threading.RLock()
        self.running = set()
        self.stopped = threading.Event()

    def start(self, *args, **kwargs):
        with self.lock:
            if self.stopped.is_set():
                raise DidNotRun("stopped")
            child = subprocess.Popen(*args, start_new_session=True, **kwargs)
            self.running.add(child)
            return child

    def end(self, child):
        """Kills the whole process group, so a program Jarvis started goes too."""
        with contextlib.suppress(ProcessLookupError, PermissionError):
            os.killpg(child.pid, signal.SIGKILL)
        child.wait()
        with self.lock:
            self.running.discard(child)

    def stop(self):
        self.stopped.set()
        with self.lock:
            for child in list(self.running):
                with contextlib.suppress(ProcessLookupError, PermissionError):
                    os.killpg(child.pid, signal.SIGKILL)


class PretendScreen:
    """A connected screen that ignores what it is sent, as the browser on the Pi
    would be. Without one, Jarvis says that no screen is connected."""

    def __init__(self, port):
        key = base64.b64encode(os.urandom(16)).decode()
        request = "\r\n".join((
            "GET / HTTP/1.1", f"Host: 127.0.0.1:{port}", f"Origin: {SCREEN_ORIGIN}",
            "Upgrade: websocket", "Connection: Upgrade", f"Sec-WebSocket-Key: {key}",
            "Sec-WebSocket-Version: 13", "", ""))
        try:
            self.socket = socket.create_connection(("127.0.0.1", port), SCREEN_SECONDS)
            self.socket.sendall(request.encode())
            status = self.socket.recv(64)
        except OSError as error:
            raise DidNotRun(f"no pretend screen: {type(error).__name__}") from None
        if b" 101 " not in status:
            self.socket.close()
            raise DidNotRun("Jarvis refused the pretend screen")
        self.socket.settimeout(None)
        threading.Thread(target=self.ignore, daemon=True).start()

    def ignore(self):
        with contextlib.suppress(OSError):
            while self.socket.recv(65536):
                pass

    def close(self):
        with contextlib.suppress(OSError):
            self.socket.shutdown(socket.SHUT_RDWR)
        self.socket.close()


class Jarvis:
    """One run of the program in `folder`, driven by typed lines."""

    def __init__(self, run, folder, relay, database, login="", search=""):
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            self.orb_port = probe.getsockname()[1]
        self.screen = None
        # Built from nothing: whatever the shell or a .env holds stays out. An
        # empty value also stops Jarvis's own .env loading from setting one.
        env = {
            **run.settings,
            **relay.urls,
            "PATH": str(run.root / "bin"),  # empty: no camera, recorder or player
            "HOME": str(folder),
            "JARVIS_ARCHIVE_PATH": str(database),
            "JARVIS_ORB_PORT": str(self.orb_port),
            "JARVIS_TTS_ENGINE": "",
            "JARVIS_STT_BASE_URL": "",
            "JARVIS_STT_MODEL": "",
            "JARVIS_CAPTURE_DEVICE": "",
            "JARVIS_CALENDAR_TOKEN_FILE": str(login),
            "JARVIS_SEARCH_URL": search,
        }
        env.update((k, os.environ[k]) for k in ("TZ", "LANG") if k in os.environ)
        self.children = run.children
        self.output = bytearray()
        self.changed = threading.Condition()
        self.closed = False
        self.errors = folder / "stderr.log"
        with open(self.errors, "wb") as errors:
            try:
                self.process = self.children.start(
                    [run.program], cwd=folder, env=env, stdin=subprocess.PIPE,
                    stdout=subprocess.PIPE, stderr=errors)
            except OSError as error:
                raise DidNotRun(f"Jarvis did not start: {error.strerror}") from None
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def read(self):
        while data := self.process.stdout.read1(65536):
            with self.changed:
                self.output += data
                self.changed.notify_all()
        with self.changed:
            self.closed = True
            self.changed.notify_all()

    def wait_for(self, seen, seconds):
        """Whether `seen(output)` became true before the time or the program ended."""
        with self.changed:
            self.changed.wait_for(lambda: seen(self.output) or self.closed, seconds)
            return seen(self.output)

    def send(self, lines):
        try:
            self.process.stdin.write("".join(line + "\n" for line in lines).encode())
            self.process.stdin.flush()
        except OSError:
            raise DidNotRun("Jarvis closed its input") from None

    def connect_screen(self):
        self.screen = PretendScreen(self.orb_port)

    def ready(self, relay):
        """Waits for the prompt, for the startup warm-up and for every other
        Jarvis's: a cold read beside the question could make it time out. This
        also leaves both of the model server's slots holding the prompt."""
        if not self.wait_for(lambda out: b"You> " in out, READY_SECONDS):
            raise DidNotRun("Jarvis did not become ready")
        deadline = time.monotonic() + WARMUP_SECONDS
        while not (relay.warmed.wait(0.1) and not relay.warmups.count):
            if (self.process.poll() is not None or time.monotonic() > deadline
                    or self.children.stopped.is_set()):
                return
            time.sleep(0.05)

    def finish(self, seconds):
        try:
            code = self.process.wait(seconds)
        except subprocess.TimeoutExpired:
            raise DidNotRun(f"no answer in {seconds} s") from None
        self.reader.join(5)
        return code

    def close(self):
        if self.screen:
            self.screen.close()
        self.children.end(self.process)
        self.reader.join(5)
        with contextlib.suppress(OSError):
            self.process.stdin.close()
        self.process.stdout.close()

    def last_errors(self, settings):
        lines = self.errors.read_text(errors="replace").strip().splitlines()[-3:]
        text = " | ".join(lines)
        for name, value in settings.items():
            text = text.replace(value, f"<{name}>")
        return text[:300]


class Run:
    def __init__(self, program, settings, suite, root, children):
        self.program = program
        self.settings = settings
        self.suite = suite
        self.root = root
        self.children = children
        self.warmups = Warmups()
        self.facts_database = root / "facts.sqlite3"
        self.login = root / "login.json"
        self.events = []
        self.search = ""  # the fake search server's address
        self.search_for_all = False
        (root / "bin").mkdir()


def answer_of(output):
    """What Jarvis said or showed, without its state lines and prompts."""
    lines = []
    for line in output.splitlines():
        while line.startswith("You> "):
            line = line[5:]
        line = line.removeprefix("Jarvis: ").strip()
        if line and not STATE_LINE.match(line):
            lines.append(line)
    return "\n".join(lines)


def build_facts_database(run):
    """A database holding the made-up facts, saved by Jarvis itself."""
    facts = run.suite["facts"]
    folder = Path(tempfile.mkdtemp(dir=run.root))
    with closing_server(Relay(run.settings, [], "", run.warmups)) as relay:
        jarvis = Jarvis(run, folder, relay, run.facts_database)
        try:
            jarvis.ready(relay)
            jarvis.send([f"/remember {fact}" for fact in facts] + ["/exit"])
            jarvis.finish(ANSWER_SECONDS)
            if jarvis.output.count(b"Got it.") != len(facts):
                raise DidNotRun("not every fact was saved")
        except DidNotRun as error:
            raise CheckError(f"Could not save the made-up facts: {error}. "
                             f"{jarvis.last_errors(run.settings)}") from None
        finally:
            jarvis.close()
            shutil.rmtree(folder, ignore_errors=True)


def copy_database(source, target):
    with contextlib.closing(sqlite3.connect(f"file:{source}?mode=ro", uri=True)) as old:
        with contextlib.closing(sqlite3.connect(target)) as new:
            old.backup(new)


def wait_for_embedding(database):
    """Whether every memory got its vector, so a search also goes by meaning."""
    deadline = time.monotonic() + EMBED_SECONDS
    while time.monotonic() < deadline:
        try:
            with contextlib.closing(sqlite3.connect(f"file:{database}?mode=ro", uri=True)) as db:
                pending = db.execute(
                    "SELECT COUNT(*) FROM memories WHERE embedding_model IS NULL").fetchone()[0]
        except sqlite3.Error:
            return True
        if not pending:
            return True
        time.sleep(0.2)
    return False


def do_setup(jarvis, question, database):
    """Types the lines that come before the question. Returns a note, if any."""
    lines = [t if isinstance(t, str) else t["say"] for t in question.get("setup", [])]
    if not lines:
        return None
    if question.get("reset"):
        lines.append("/reset")
    # `/stop` only marks the place. `/memory status` also lets idle work run,
    # which embeds what was said.
    jarvis.send(lines + ["/stop", "/memory status"])

    def done(out):
        mark = out.find(b"Stopped.\n")
        return mark >= 0 and out.count(b"You> ", mark) >= 2

    if not jarvis.wait_for(done, ANSWER_SECONDS):
        raise DidNotRun("the setup lines did not finish")
    if not wait_for_embedding(database):
        return "no vectors yet, so memory search used keywords only"
    return None


def ask_one(question, run):
    started = time.monotonic()
    result = {"tool": None, "args": None, "answer": None, "called": [], "said": "", "note": "",
              "known_wrong": bool(question.get("known_wrong")),
              "spec": fingerprint(question, run.suite)}
    folder = Path(tempfile.mkdtemp(dir=run.root))
    state = question.get("state", "empty")
    database = folder / "db.sqlite3"
    jarvis = None
    try:
        if state in FACTS_STATES:
            copy_database(run.facts_database, database)
        relay = Relay(run.settings, question.get("setup", []), question["ask"], run.warmups)
        with closing_server(relay):
            try:
                jarvis = Jarvis(run, folder, relay, database,
                                run.login if state in CALENDAR_STATES else "",
                                run.search if state == "search" or run.search_for_all else "")
                jarvis.ready(relay)
                if question.get("screen", True):
                    jarvis.connect_screen()
                result["note"] = do_setup(jarvis, question, database) or ""
                relay.asking = True
                mark = len(jarvis.output)
                errors_mark = jarvis.errors.stat().st_size
                asked, sent = datetime.now().astimezone(), time.monotonic()
                jarvis.send([question["ask"], "/exit"])
                code = jarvis.finish(ANSWER_SECONDS)
                answered = datetime.now().astimezone()
                if relay.errors:
                    raise DidNotRun(relay.errors[0])
                if code != 0:
                    raise DidNotRun(f"Jarvis exited with code {code}")
                said = answer_of(jarvis.output[mark:].decode(errors="replace"))
                log = jarvis.errors.read_bytes()[errors_mark:].decode(errors="replace")
                failed = [end for end in RUN_OUTCOME.findall(log) if end != "Success"]
                if failed and ("TimedOut" in failed or time.monotonic() - sent >= GAVE_UP_SECONDS):
                    raise DidNotRun(TOO_SLOW)
                values = placeholders(asked, answered, run.events)
                result.update(score(question, relay.calls, said, values))
                if failed:
                    result["answer"] = False
                    result["note"] = f"Jarvis's run failed ({failed[0]}). {result['note']}".strip()
                result.update(outcome=outcome_of(result), said=said, called=relay.calls)
            finally:
                if jarvis:
                    jarvis.close()
    except DidNotRun as error:
        detail = jarvis.last_errors(run.settings) if jarvis and str(error).startswith("Jarvis ") else ""
        result.update(outcome="did_not_run", note=f"{error} {detail}".strip())
    finally:
        shutil.rmtree(folder, ignore_errors=True)
    result["seconds"] = round(time.monotonic() - started, 1)
    return result


def ask(question, run):
    """Asks again, once, when the model was too slow: it may have been reading the
    whole prompt afresh, and no verdict says nothing about the answer."""
    result = ask_one(question, run)
    if result["note"].startswith(TOO_SLOW):
        result = ask_one(question, run)
        result["note"] = f"asked twice, too slow at first. {result['note']}".strip()
    return result


def ask_all(questions, run, jobs):
    """Yields (question, result) in list order, `jobs` at a time. The first of
    each state group runs alone and fills the model server's prompt cache."""
    pool = ThreadPoolExecutor(jobs)
    try:
        for state in STATES:
            group = [q for q in questions if q.get("state", "empty") == state]
            if group:
                yield group[0], pool.submit(ask, group[0], run).result()
                rest = [pool.submit(ask, q, run) for q in group[1:]]
                for question, future in zip(group[1:], rest):
                    yield question, future.result()
    finally:
        # After `Children.stop` this is quick: every Jarvis is already dead.
        pool.shutdown(wait=True, cancel_futures=True)


# The command -------------------------------------------------------------------


def read_settings(env_file, environ):
    """Only the model and embedding settings; the environment wins over the file."""
    values = {}
    try:
        with open(env_file, encoding="utf-8") as source:
            for line in source:
                name, found, value = line.strip().removeprefix("export ").partition("=")
                if found and name.strip() in SETTINGS:
                    value = value.strip()
                    if len(value) > 1 and value[0] in "\"'" and value[-1] == value[0]:
                        value = value[1:-1]
                    values[name.strip()] = value
    except OSError:
        pass
    values.update((name, environ[name]) for name in SETTINGS if environ.get(name))
    missing = [name for name in SETTINGS if not values.get(name)]
    if missing:
        raise CheckError(f"Not set in {env_file} or the environment: {', '.join(missing)}.")
    return values


def calendar_build(program):
    """None for a build that talks to the fake Google, else why not."""
    data = Path(program).read_bytes()
    if any(address in data for address in REAL_GOOGLE):
        return "the program has Google's real address (docs/agents/pi.md, the calendar build)"
    if FAKE_GOOGLE_URL not in data:
        return "the program has no fake Google address (docs/agents/pi.md, the calendar build)"
    return None


def check_model_server(settings):
    try:
        with DIRECT.open(settings["LOCAL_LLM_HEALTH_URL"], timeout=10):
            pass
    except (OSError, ValueError, urllib.error.URLError) as error:
        status = getattr(error, "code", None) or type(error).__name__
        raise CheckError(f"The model server's health address does not answer ({status}).") from None


def remove_dead_runs():
    """Removes what a run that was killed outright left behind."""
    for folder in Path(tempfile.gettempdir()).glob(TEMP_PREFIX + "*"):
        owner = folder.name[len(TEMP_PREFIX):].split("-")[0]
        if not owner.isdigit():
            continue
        try:
            os.kill(int(owner), 0)
        except ProcessLookupError:
            shutil.rmtree(folder, ignore_errors=True)
        except PermissionError:
            pass


def parse_arguments(argv):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("program", help="the Jarvis program to ask")
    parser.add_argument("--only", help="ids to ask, such as C1,C2")
    parser.add_argument("--save", metavar="NAME", help="keep the result under this name")
    parser.add_argument("--against", metavar="NAME", help="list what changed since that result")
    parser.add_argument("--with-search", action="store_true",
                        help="switch web search on for every question, as a tool can draw others to it")
    parser.add_argument("--jobs", type=int, default=2, help="questions at a time (default 2)")
    parser.add_argument("--env", default=str(REPO / ".env"), help="where the settings are")
    parser.add_argument("--questions", default=str(QUESTIONS), help=argparse.SUPPRESS)
    parser.add_argument("--results", default=str(RESULTS), help=argparse.SUPPRESS)
    return parser.parse_args(argv)


def check(arguments, children):
    program = os.path.abspath(arguments.program)
    if not os.path.isfile(program) or not os.access(program, os.X_OK):
        raise CheckError(f"No Jarvis program at {arguments.program}.")
    suite = load_questions(arguments.questions)
    questions = suite["questions"]
    if arguments.only:
        wanted = [name.strip() for name in arguments.only.split(",") if name.strip()]
        unknown = set(wanted) - {q["id"] for q in questions}
        if unknown:
            raise CheckError(f"No question with the id: {', '.join(sorted(unknown))}.")
        questions = [q for q in questions if q["id"] in wanted]
    if arguments.jobs < 1:
        raise CheckError("--jobs must be at least 1.")
    before = load_result(arguments.results, arguments.against) if arguments.against else None
    target = result_path(arguments.results, arguments.save) if arguments.save else None
    settings = read_settings(arguments.env, os.environ)

    skipped = None
    calendar = [q for q in questions if q.get("state") in CALENDAR_STATES]
    reason = calendar_build(program) if calendar else None
    if reason:
        skipped = ([q["id"] for q in calendar], reason)
        questions = [q for q in questions if q.get("state") not in CALENDAR_STATES]
        calendar = []
    check_model_server(settings)
    remove_dead_runs()

    started = time.monotonic()
    results = {}
    root = Path(tempfile.mkdtemp(prefix=f"{TEMP_PREFIX}{os.getpid()}-"))
    try:
        run = Run(program, settings, suite, root, children)
        fake_google = contextlib.nullcontext()
        if calendar:
            run.events = fake_events(suite["events"], datetime.now().astimezone())
            login = {"client_id": "fake", "client_secret": "fake", "refresh_token": "fake"}
            run.login.touch(mode=0o600)
            run.login.write_text(json.dumps(login))
            try:
                fake_google = closing_server(FakeGoogle(run.events))
            except OSError:
                raise CheckError(f"Port {FAKE_GOOGLE_PORT} is in use; is another run going?") from None
        run.search_for_all = arguments.with_search
        with fake_google, closing_server(FakeSearch(suite.get("pages", {}))) as search:
            run.search = search.url
            if any(q.get("state") in FACTS_STATES for q in questions):
                build_facts_database(run)
            for question, result in ask_all(questions, run, arguments.jobs):
                results[question["id"]] = result
                print("\n".join(question_lines(question, result)), flush=True)
    finally:
        shutil.rmtree(root, ignore_errors=True)

    seconds = time.monotonic() - started
    print("\n".join(summary(results, skipped, seconds)))
    if before is not None:
        print("\n".join(comparison_lines(arguments.against, before, results)))
    if target:
        target.parent.mkdir(parents=True, exist_ok=True)
        saved = {"when": datetime.now().astimezone().isoformat(timespec="seconds"),
                 "model": settings["LOCAL_LLM_MODEL"], "seconds": round(seconds, 1),
                 "questions": results}
        partial = target.with_suffix(".partial")
        partial.write_text(json.dumps(saved, indent=1) + "\n")
        partial.replace(target)
        print(f"saved as {arguments.save} ({target})")


def main(argv=None):
    arguments = parse_arguments(argv)
    children = Children()
    signals = (signal.SIGINT, signal.SIGTERM, signal.SIGHUP)

    def stop(number, _frame):
        for each in signals:
            signal.signal(each, signal.SIG_IGN)  # Let the clean-up finish.
        children.stop()
        raise KeyboardInterrupt

    for each in signals:
        signal.signal(each, stop)
    try:
        check(arguments, children)
    except CheckError as error:
        print(f"model check: {error}", file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        with contextlib.suppress(OSError):  # A dropped SSH session has no terminal.
            print("model check: stopped", file=sys.stderr)
        return 130
    return 0


if __name__ == "__main__":
    sys.exit(main())
