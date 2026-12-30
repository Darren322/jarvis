#!/usr/bin/env python3
"""Tests for model_check.py. A fake model server and a tiny fake Jarvis, both on
this machine, stand in for the real ones.

    python3 -B scripts/model-check/test_model_check.py
"""

import http.server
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
from datetime import datetime, timedelta, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import model_check as check  # noqa: E402

SCRIPT = Path(__file__).resolve().parent / "model_check.py"
REPO = Path(__file__).resolve().parents[2]
SECRET = "fixture-secret-never-shown"

# Speaks the parts of the terminal protocol the runner relies on. What it does
# with a line is chosen by the line's first word.
FAKE_JARVIS = r'''
import json, os, socket, subprocess, sys, threading, time, urllib.request
base = os.environ["LOCAL_LLM_BASE_URL"]

def post(url, body):
    request = urllib.request.Request(url, json.dumps(body).encode(), {"Content-Type": "application/json"})
    return urllib.request.urlopen(request, timeout=30).read().decode()

def run(messages, max_tokens=64):
    reply = post(base + "/chat/completions",
                 {"messages": messages, "max_tokens": max_tokens, "tools": ["any"], "stream": True})
    text, name, arguments = "", "", ""
    for line in reply.splitlines():
        if not line.startswith("data: {"):
            continue
        delta = json.loads(line[6:])["choices"][0]["delta"]
        text += delta.get("content") or ""
        for call in delta.get("tool_calls") or []:
            name += call["function"].get("name") or ""
            arguments += call["function"].get("arguments") or ""
    return text, name, arguments

def say(text):
    print(text, flush=True)

screens = []

def open_the_door():
    door = socket.create_server(("127.0.0.1", int(os.environ["JARVIS_ORB_PORT"])))

    def answer():
        while True:
            screen = door.accept()[0]
            asked = screen.recv(4096)
            screens.append(screen)
            accepted = b"Upgrade: websocket" in asked and b"Origin: http://localhost:8766" in asked
            screen.sendall(b"HTTP/1.1 101 Switching Protocols\r\n\r\n" if accepted else b"HTTP/1.1 403 Forbidden\r\n\r\n")

    threading.Thread(target=answer, daemon=True).start()

open_the_door()
run([{"role": "user", "content": "warm up"}], 1)
history, facts = [], 0
print("You> ", end="", flush=True)
for line in sys.stdin:
    line = line.rstrip("\n")
    word = line.split(" ")[0]
    if word == "/exit":
        break
    elif word == "/stop":
        say("Stopped.")
    elif word == "/remember":
        with open(os.environ["JARVIS_ARCHIVE_PATH"], "a") as database:
            database.write("")
        say("Got it.")
    elif word.startswith("/") or word == "yes":
        say("done " + word)
    elif word == "crash":
        print("Error: " + os.environ["JARVIS_EMBEDDING_BASE_URL"] + " fell over", file=sys.stderr)
        sys.exit(3)
    elif word == "screens":
        say(f"Jarvis: {len(screens)} connected")
    elif word == "hang":
        child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
        with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "pids"), "w") as pids:
            pids.write(f"{os.getpid()} {child.pid}")
        time.sleep(60)
    elif word in ("rejected", "slow"):
        outcome = "PromptFailed" if word == "rejected" else "TimedOut"
        say("Jarvis: Half an answer [incomplete response]")
        print("Run diagnostics: outcome=" + outcome + " assistant_elapsed=1s", file=sys.stderr)
    elif word == "environment":
        seen = {"env": dict(os.environ), "cwd": os.getcwd(), "programs": os.listdir(os.environ["PATH"])}
        say("Jarvis: " + json.dumps(seen))
    elif word == "lookup":
        url = os.environ["JARVIS_SEARCH_URL"] + "/search?format=json&q=" if os.environ["JARVIS_SEARCH_URL"] else ""
        found = json.load(urllib.request.urlopen(url + "in%20KOREA", timeout=30))["results"] if url else []
        say("Jarvis: " + (", ".join(page["title"] for page in found) or "off"))
    elif word == "diary":
        login = os.environ["JARVIS_CALENDAR_TOKEN_FILE"]
        assert json.load(open(login))["refresh_token"] == "fake"
        google = "http://127.0.0.1:%d/" % 8790  # not spelled out: the build gate reads this file
        post(google + "token", {})
        url = google + "events?maxResults=9&timeMin=2000-01-01T00:00:00Z&timeMax=2999-01-01T00:00:00Z"
        events = json.load(urllib.request.urlopen(url, timeout=30))["items"]
        say("Jarvis: " + ", ".join(event["summary"] for event in events))
    else:
        history.append({"role": "user", "content": line})
        text, name, arguments = run(history)
        if name:
            history.append({"role": "assistant", "tool_calls": [{"function": {"name": name, "arguments": arguments}}]})
            history.append({"role": "tool", "content": "result"})
            text = run(history)[0]
        history.append({"role": "assistant", "content": text})
        print("Run diagnostics: ignored", file=sys.stderr)
        say("Jarvis: " + text)
        say("[idle]")
    print("You> ", end="", flush=True)
'''


class FakeModel(http.server.ThreadingHTTPServer):
    """Answers by the last user message. `replies` maps it to (text, call)."""

    def __init__(self, replies):
        super().__init__(("127.0.0.1", 0), FakeModelHandler)
        self.replies = replies
        self.asked = []
        # Seconds to hold each warm-up, in order of arrival, and what happened.
        self.warmup_delays = []
        self.log = []
        self.url = f"http://127.0.0.1:{self.server_address[1]}"


class FakeModelHandler(check.RelayHandler):
    def do_GET(self):
        self.reply(200, "application/json", b'{"status":"ok"}')

    def do_POST(self):
        data = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        messages = data["messages"]
        asked = next(check.message_text(m) for m in reversed(messages) if m["role"] == "user")
        text, call = self.server.replies.get(asked, ("I do not know.", None))
        if asked == "broken":
            self.reply(500, "text/plain", b"")
            return
        if data.get("max_tokens") != 1:
            self.server.log.append("question")
            self.server.asked.append(asked)
        else:
            delays = self.server.warmup_delays
            delay = delays.pop(0) if delays else 0
            self.server.log.append("warm-up starts")
            time.sleep(delay)
            self.server.log.append("warm-up ends")
        if messages[-1]["role"] == "tool":
            call = None
        self.reply(200, "text/event-stream", check.canned_stream(text, call))


def question(name, ask, tool=None, **rest):
    return {"id": name, "ask": ask, "tool": tool, **rest}


class Scoring(unittest.TestCase):
    def test_tool_arguments_and_answer_are_judged_apart(self):
        timer = question("T", "x", "set_timer", args={"minutes": 25, "at": None}, has=["say yes"])
        good = ("set_timer", '{"minutes": 25}')
        cases = [
            # calls, answer, tool, args, answer
            ([good], "Say yes or tap Set.", True, True, True),
            ([], "Say yes.", False, False, True),
            ([("list_timers", '{"minutes": 25}')], "Say yes.", False, False, True),
            ([good, good], "Say yes.", False, False, True),
            ([("set_timer", '{"minutes": 20}')], "Say yes.", True, False, True),
            ([("set_timer", '{"minutes": "25"}')], "Say yes.", True, False, True),
            ([("set_timer", '{"minutes": 25, "at": "23:00"}')], "Say yes.", True, False, True),
            ([("set_timer", '{"minutes": 25, "label": "work"}')], "Say yes.", True, True, True),
            ([("set_timer", "not json")], "Say yes.", True, False, True),
            ([good], "I have set a timer.", True, True, False),
        ]
        for calls, answer, tool, args, right in cases:
            with self.subTest(calls=calls, answer=answer):
                self.assertEqual(check.score(timer, calls, answer, {}),
                                 {"tool": tool, "args": args, "answer": right})

    def test_no_tool_means_no_call(self):
        chat = question("H", "x")
        self.assertEqual(check.score(chat, [], "Hello.", {}), {"tool": True, "args": None, "answer": True})
        self.assertFalse(check.score(chat, [("current_time", "{}")], "Hello.", {})["tool"])

    def test_a_list_argument_needs_each_pattern_in_some_item(self):
        wanted = {"gauges": ["^cpu$", "^temperature$"]}
        self.assertTrue(check.arguments_match(wanted, '{"gauges": ["temperature", "ram", "cpu"]}'))
        for given in ('{"gauges": ["cpu"]}', '{"gauges": []}', '{"gauges": "cpu temperature"}', "{}"):
            with self.subTest(given=given):
                self.assertFalse(check.arguments_match(wanted, given))

    def test_a_text_argument_is_a_pattern_for_the_whole_value_and_a_list_means_any(self):
        self.assertTrue(check.arguments_match({"label": ".*sleep.*"}, '{"label": "Time to Sleep"}'))
        self.assertFalse(check.arguments_match({"when": "today"}, '{"when": "today_and_more"}'))
        either = [{"minutes": 30}, {"seconds": 1800}]
        self.assertTrue(check.arguments_match(either, '{"seconds": 1800}'))
        self.assertFalse(check.arguments_match(either, '{"seconds": 30}'))

    def test_an_answer_needs_every_pattern_and_none_of_the_banned_ones(self):
        rule = question("M", "x", has=["Perth", "March"], lacks=["don't know"])
        for answer, right in [
            ("She moves to perth in March.", True),
            ("She moves to Perth.", False),
            ("Perth in March? I don’t know.", False),
            ("", False),
        ]:
            with self.subTest(answer=answer):
                self.assertEqual(check.score(rule, [], answer, {})["answer"], right)

    def test_an_empty_answer_fails_even_with_nothing_required(self):
        self.assertFalse(check.score(question("R", "x", lacks=["timer"]), [], " \n", {})["answer"])

    def test_the_answer_leaves_out_states_and_prompts(self):
        output = "[thinking]\nJarvis: It is noon.\n[idle]\nYou> You> Set 'Tea'? Say yes.\nYou> "
        self.assertEqual(check.answer_of(output), "It is noon.\nSet 'Tea'? Say yes.")

    def test_tool_calls_are_joined_from_the_streamed_pieces(self):
        calls = {}
        for delta in ({"tool_calls": [{"index": 0, "function": {"name": "set_timer", "arguments": '{"min'}}]},
                      {"tool_calls": [{"index": 0, "function": {"arguments": 'utes": 2}'}}]}):
            check.add_tool_call_delta(calls, check.chunk(delta))
        check.add_tool_call_delta(calls, b"data: [DONE]\n")
        self.assertEqual(calls, {0: ["set_timer", '{"minutes": 2}']})


class Times(unittest.TestCase):
    def test_a_clock_time_is_matched_as_it_may_be_said(self):
        evening = datetime(2026, 12, 29, 19, 0).astimezone()
        for said, right in [("7:00 PM", True), ("07:00", True), ("19:00", True), ("7 p.m.", True),
                            ("17:00", False), ("7:00:12", True), ("7 am", False), ("9:00", False)]:
            with self.subTest(said=said):
                found = re.search(check.clock_pattern(evening), said, re.IGNORECASE)
                self.assertEqual(found is not None, right)

    def test_the_time_may_move_on_while_jarvis_answers(self):
        asked = datetime(2026, 12, 29, 9, 59, 50).astimezone()
        pattern = check.placeholders(asked, asked + timedelta(seconds=20), [])["now_time"]
        for said, right in [("9:58", True), ("10:00", True), ("10:01", True), ("9:57", False), ("10:02", False)]:
            with self.subTest(said=said):
                self.assertEqual(re.search(pattern, said) is not None, right)

    def test_a_date_is_matched_both_ways_round_and_by_its_whole_number(self):
        day = datetime(2026, 12, 2).astimezone()
        for said, right in [("December 2", True), ("December the 2nd", True), ("2 December", True),
                            ("the 2nd of December", True), ("December 29", False), ("22 December", False)]:
            with self.subTest(said=said):
                self.assertEqual(re.search(check.date_pattern(day), said) is not None, right)

    def test_made_up_events_give_answers_at_any_hour(self):
        events = check.load_questions(check.QUESTIONS)["events"]
        zone = timezone(timedelta(hours=8))
        monday = datetime(2026, 12, 28, tzinfo=zone)
        nows = [monday + timedelta(days=day, hours=hour, minutes=minute)
                for day in range(7)
                for hour, minute in [(0, 5), (12, 0), (17, 50), (23, 30), (23, 52)]]
        for now in nows:
            with self.subTest(now=now):
                made = {title: (start, end) for start, end, title, *_ in check.fake_events(events, now)}
                today = now.date()
                start, end = made["Quiz night"]
                self.assertEqual((start.date(), end.date()), (today, today))
                self.assertGreaterEqual(start.hour, 18)
                self.assertGreater(end, now)
                self.assertGreaterEqual(start, now)
                self.assertEqual(made["Dentist"][0].date(), today + timedelta(days=1))
                friday = made["Car service"][0].date()
                self.assertEqual(friday.weekday(), 4)
                self.assertLess((friday - today).days, 7)
                self.assertEqual(made["Design review"][0].isocalendar().week,
                                 (now + timedelta(days=7)).isocalendar().week)
                self.assertIn("next_event_time", check.placeholders(now, now, list(
                    check.fake_events(events, now))))


DATED = ("Boiler inspection", "Marathon", "Visa renewal", "Book club", "Choir practice")


class Dates(unittest.TestCase):
    """The made-up events behind the questions about a month or a date."""

    ZONE = timezone(timedelta(hours=8))

    def days(self, now):
        events = check.fake_events(check.load_questions(check.QUESTIONS)["events"], now)
        return {title: start.date().isoformat() for start, _, title, *_ in events if title in DATED}

    def test_each_is_on_the_date_the_tool_would_read(self):
        cases = [
            # today: next month, March, 5 January, the 20th, Friday the 8th
            ("2026-12-31", "2027-01-01", "2027-03-01", "2027-01-05", "2027-01-20", "2027-01-08"),
            # Today counts, and the month that is on is this one.
            ("2027-01-05", "2027-02-01", "2027-03-01", "2027-01-05", "2027-01-20", "2027-01-08"),
            ("2027-01-31", "2027-02-01", "2027-03-01", "2028-01-05", "2027-02-20", "2027-02-05"),
            ("2027-03-20", "2027-04-01", "2027-03-20", "2028-01-05", "2027-03-20", "2027-03-26"),
            # The next 8th is a Monday, so the day is left out: the coming Friday.
            ("2027-01-09", "2027-02-01", "2027-03-01", "2028-01-05", "2027-01-20", "2027-01-15"),
            ("2028-02-29", "2028-03-01", "2028-03-01", "2029-01-05", "2028-03-20", "2028-03-03"),
        ]
        for today, *dates in cases:
            with self.subTest(today=today):
                now = datetime.fromisoformat(f"{today}T10:00").replace(tzinfo=self.ZONE)
                self.assertEqual(self.days(now), dict(zip(DATED, dates)))

    def test_every_question_has_its_event_on_any_date_and_at_any_hour(self):
        suite = check.load_questions(check.QUESTIONS)
        asked = {q["id"]: q for q in suite["questions"]}
        # What each question needs has to be among the first three of its range.
        needed = ("C9", "C11", "C14", "C15", "C16", "C17", "C18", "C19")
        first = datetime(2026, 12, 1, tzinfo=self.ZONE)
        for day in range(800):
            for hour, minute in [(0, 5), (12, 0), (23, 57)]:
                now = first + timedelta(days=day, hours=hour, minutes=minute)
                events = check.fake_events(suite["events"], now)
                values = check.placeholders(now, now, events)
                today = now.date()
                monday = today + timedelta(days=7 - today.weekday())
                friday = today + timedelta(days=(4 - today.weekday()) % 7)
                ranges = {
                    "C9": lambda date: 0 <= (date - monday).days < 7,
                    "C11": lambda date: date == friday,
                    "C14": lambda date: date == today + timedelta(days=1),
                }
                for name in needed:
                    with self.subTest(now=now, question=name):
                        if name not in ranges:
                            self.assertTrue(check.fill(asked[name]["has"][0], values))
                            continue
                        said = [title for start, _, title, _, declined in events
                                if ranges[name](start.date()) and not declined][:3]
                        # Later in the day the older questions' events may be over.
                        if hour == 0:
                            for pattern in asked[name]["has"]:
                                self.assertRegex(" ".join(said), re.compile(pattern, re.IGNORECASE))

    def test_a_date_that_is_today_is_still_ahead(self):
        now = datetime(2027, 1, 5, 22, 0, tzinfo=self.ZONE)
        events = check.fake_events([{"day": "january 5", "from": "20:00", "to": "21:00",
                                     "title": "Visa renewal"}], now)
        start, end, *_ = events[0]
        self.assertEqual((start.date(), end.date()), (now.date(), now.date()))
        self.assertGreater(start, now)

    def test_a_title_placeholder_names_the_first_three_of_its_range(self):
        now = datetime(2026, 12, 29, 9, 0, tzinfo=self.ZONE)
        events = check.fake_events(
            [{"day": day, "from": "10:00", "to": "11:00", "title": title}
             for day, title in [(3, "Alpha one"), (4, "Bravo"), (5, "Charlie"), (6, "Delta")]], now)
        pattern = check.placeholders(now, now, events)["next_month_title"]
        for said, right in [("alpha", True), ("Charlie", True), ("Delta", False)]:
            with self.subTest(said=said):
                self.assertEqual(re.search(pattern, said, re.IGNORECASE) is not None, right)


class Comparison(unittest.TestCase):
    def result(self, outcome="right", spec="s", **parts):
        return {"outcome": outcome, "spec": spec, "tool": True, "args": None, "answer": True, **parts}

    def test_removing_a_known_wrong_mark_does_not_make_it_another_question(self):
        marked = question("S1", "x", known_wrong="not built")
        self.assertEqual(check.fingerprint(marked, {}), check.fingerprint(question("S1", "x"), {}))
        self.assertNotEqual(check.fingerprint(marked, {}), check.fingerprint(question("S1", "y"), {}))

    def test_it_lists_what_got_better_and_worse_and_what_cannot_be_compared(self):
        old = {
            "same": self.result(), "up": self.result("wrong", answer=False), "down": self.result(),
            "mixed": self.result("wrong", answer=False), "stopped": self.result(),
            "back": self.result("did_not_run", tool=None, answer=None),
            "edited": self.result(), "gone": self.result(),
        }
        new = {
            "same": self.result(), "up": self.result(), "down": self.result("wrong", tool=False),
            "mixed": self.result("wrong", tool=False), "stopped": self.result("did_not_run", tool=None, answer=None),
            "back": self.result("wrong", answer=False), "edited": self.result("wrong", spec="t", tool=False),
            "added": self.result(),
        }
        found, missing = check.compare(old, new)
        self.assertEqual(found["better"], ["up (answer)"])
        self.assertEqual(found["worse"], ["down (tool)", "mixed (tool)"])
        self.assertEqual(found["not compared"], ["stopped (did not run now)", "back (did not run before)"])
        self.assertEqual(found["question changed"], ["edited"])
        self.assertEqual(found["new"], ["added"])
        self.assertEqual(missing, ["gone"])


class TheList(unittest.TestCase):
    def test_every_tool_it_names_exists(self):
        names = set()
        for source in (REPO / "src" / "tools").rglob("*.rs"):
            names.update(re.findall(r'const NAME: &\'static str = "(\w+)"', source.read_text()))
        for item in check.load_questions(check.QUESTIONS)["questions"]:
            if item["tool"] is not None:
                self.assertIn(item["tool"], names, item["id"])

    def test_every_setup_line_that_reaches_the_model_has_its_reply(self):
        # A plain string is a command or a fixed phrase, which never reaches it.
        fixed = {"yes", "show the stats"}
        for item in check.load_questions(check.QUESTIONS)["questions"]:
            for turn in item.get("setup", []):
                if isinstance(turn, str):
                    self.assertTrue(turn in fixed or turn.startswith("Remember that "), item["id"])
                else:
                    self.assertTrue(turn.get("reply") or turn.get("call"), item["id"])


class Command(unittest.TestCase):
    """The whole command, as a process, with the fakes."""

    def setUp(self):
        self.folder = Path(tempfile.mkdtemp(prefix="model-check-test-"))
        self.addCleanup(shutil.rmtree, self.folder, ignore_errors=True)
        self.temp = self.folder / "tmp"
        self.temp.mkdir()
        self.jarvis = self.program("jarvis", FAKE_JARVIS)
        self.model = FakeModel({
            "What time is it?": ("It is noon.", {"name": "current_time", "arguments": {"part": "time"}}),
            "Tell me a joke": ("A short one, master.", None),
        })
        check.serve(self.model)
        self.addCleanup(self.model.server_close)
        self.addCleanup(self.model.shutdown)
        self.env_file = self.folder / "env"
        self.env_file.write_text(
            f"# comment\nJARVIS_PASS={SECRET}\nexport LOCAL_LLM_BASE_URL={self.model.url}/v1\n"
            f'LOCAL_LLM_HEALTH_URL="{self.model.url}/health"\nLOCAL_LLM_MODEL=fake-model\n'
            f"JARVIS_EMBEDDING_BASE_URL={self.model.url}/v1\nJARVIS_EMBEDDING_MODEL=fake-bge\n"
            f"JARVIS_CALENDAR_TOKEN_FILE=/real/{SECRET}\n")

    def program(self, name, body):
        path = self.folder / name
        path.write_text(f"#!{sys.executable}\n{body}")
        path.chmod(0o755)
        return path

    def questions(self, *items, facts=(), events=(), pages=None):
        path = self.folder / "questions.json"
        path.write_text(json.dumps({"facts": list(facts), "events": list(events), "pages": pages or {},
                                    "questions": list(items)}))
        return path

    def arguments(self, program, questions, *more):
        return [sys.executable, "-B", str(SCRIPT), str(program), "--questions", str(questions),
                "--env", str(self.env_file), "--results", str(self.folder / "results"), *more]

    def environment(self):
        kept = {k: v for k, v in os.environ.items() if k not in check.SETTINGS}
        return {**kept, "TMPDIR": str(self.temp), "SOME_API_KEY": SECRET}

    def run_check(self, program, questions, *more):
        return subprocess.run(self.arguments(program, questions, *more), capture_output=True,
                              text=True, env=self.environment(), timeout=60)

    def saved(self, name):
        return json.loads((self.folder / "results" / f"{name}.json").read_text())["questions"]

    def assert_nothing_left(self):
        self.assertEqual(list(self.temp.iterdir()), [])

    def test_it_scores_each_question_saves_and_compares(self):
        questions = self.questions(
            question("K1", "What time is it?", "current_time", args={"part": "time"}, has=["noon"]),
            question("H1", "Tell me a joke", has=["short"]),
            question("H2", "Name a colour", has=["blue"]),
            question("S1", "What are you running on?", has=["Gemma"], known_wrong="not built"),
        )
        first = self.run_check(self.jarvis, questions, "--save", "one")
        self.assertEqual(first.returncode, 0, first.stderr)
        self.assertRegex(first.stdout, r"ok\s+K1\s+tool=ok args=ok answer=ok\s+[\d.]+s")
        self.assertRegex(first.stdout, r"FAIL\s+H2\s+tool=ok args=- answer=NO")
        self.assertRegex(first.stdout, r"known-FAIL\s+S1")
        self.assertIn("TOTAL 2/3 right (tool 3/3, args 1/1, answer 2/3)", first.stdout)
        self.assertIn("known wrong, counted apart: 1", first.stdout)

        self.model.replies["Name a colour"] = ("Blue.", None)
        self.model.replies["Tell me a joke"] = ("No.", None)
        second = self.run_check(self.jarvis, questions, "--against", "one", "--only", "H1,H2")
        self.assertIn("better: H2 (answer)", second.stdout)
        self.assertIn("worse: H1 (answer)", second.stdout)
        self.assertIn("not in this run: 2", second.stdout)
        self.assertIn("TOTAL 1/2 right", second.stdout)
        self.assert_nothing_left()

    def test_setup_turns_never_reach_the_model_server(self):
        questions = self.questions(
            question("M1", "Where did I park?", has=["not know"], setup=[
                {"say": "I parked on level 4", "reply": "Noted."},
                {"say": "Set a timer", "call": {"name": "set_timer", "arguments": {"minutes": 1}}},
                "yes",
            ], reset=True),
            question("F1", "Tell me a joke", state="facts", has=["short"]),
            facts=["My cat is called Biscuit"],
        )
        run = self.run_check(self.jarvis, questions)
        self.assertIn("TOTAL 2/2 right", run.stdout, run.stdout + run.stderr)
        self.assertEqual(sorted(self.model.asked), ["Tell me a joke", "Where did I park?"])
        self.assert_nothing_left()

    def test_jarvis_gets_its_own_folder_and_nothing_private(self):
        questions = self.questions(question("H1", "environment"))
        run = self.run_check(self.jarvis, questions, "--save", "env")
        self.assertEqual(run.returncode, 0, run.stderr)
        saved = self.saved("env")["H1"]["said"]
        seen = json.loads(saved)
        env = seen["env"]
        self.assertNotIn(SECRET, run.stdout + run.stderr + saved)
        self.assertEqual(env["JARVIS_CALENDAR_TOKEN_FILE"], "")
        self.assertEqual(env["JARVIS_TTS_ENGINE"], "")
        self.assertEqual(env["JARVIS_CAPTURE_DEVICE"], "")
        self.assertNotIn(env["JARVIS_ORB_PORT"], ("8765", "8766"))
        self.assertEqual(seen["programs"], [])  # no rpicam-vid or arecord to be found
        temp = str(self.temp.resolve())
        for path in (seen["cwd"], env["JARVIS_ARCHIVE_PATH"], env["HOME"], env["PATH"]):
            self.assertTrue(os.path.realpath(path).startswith(temp), path)

    def test_a_pretend_screen_is_connected_unless_the_question_says_none(self):
        questions = self.questions(question("ON", "screens", has=["^1 connected"]),
                                   question("OFF", "screens", screen=False, has=["^0 connected"]))
        run = self.run_check(self.jarvis, questions)
        self.assertIn("TOTAL 2/2 right", run.stdout, run.stdout + run.stderr)
        self.assert_nothing_left()

    def test_a_failed_run_is_wrong_unless_the_model_server_or_time_failed(self):
        questions = self.questions(
            question("H1", "rejected", lacks=["timer"]), question("H2", "slow"),
            question("H3", "broken"))
        run = self.run_check(self.jarvis, questions)
        self.assertRegex(run.stdout, r"FAIL\s+H1\s+tool=ok args=- answer=NO")
        self.assertIn("Jarvis's run failed (PromptFailed)", run.stdout)
        self.assertRegex(run.stdout, r"NORUN\s+H2\s+asked twice, .* the model did not finish")
        self.assertEqual(run.stdout.count("asked twice"), 1)
        self.assertRegex(run.stdout, r"NORUN\s+H3\s+model server: 500")
        self.assertIn("TOTAL 0/1 right", run.stdout)

    def test_no_question_is_sent_while_any_warm_up_is_being_read(self):
        self.model.warmup_delays = [0, 0.2, 1.5]
        questions = self.questions(*(question(f"H{n}", "Tell me a joke") for n in (1, 2, 3)))
        run = self.run_check(self.jarvis, questions)
        self.assertEqual(run.returncode, 0, run.stderr)
        log = self.model.log
        reading = 0
        for event in log:
            reading += {"warm-up starts": 1, "warm-up ends": -1}.get(event, 0)
            if event == "question":
                self.assertEqual(reading, 0, log)
        self.assertEqual(log.count("question"), 3)

    def test_a_wrong_program_path_stops_before_anything_starts(self):
        run = self.run_check(self.folder / "no-such-jarvis", self.questions(question("H1", "Hello")))
        self.assertEqual(run.returncode, 2)
        self.assertIn("No Jarvis program", run.stderr)
        self.assertEqual(self.model.asked, [])
        self.assert_nothing_left()

    def test_a_model_server_that_is_down_stops_before_anything_starts(self):
        self.model.shutdown()
        self.model.server_close()
        run = self.run_check(self.jarvis, self.questions(question("H1", "Hello")))
        self.assertEqual(run.returncode, 2)
        self.assertIn("health address does not answer", run.stderr)
        self.assert_nothing_left()

    def test_a_crash_is_not_a_wrong_answer_and_leaves_nothing_behind(self):
        questions = self.questions(question("H1", "crash"), question("H2", "Tell me a joke"))
        run = self.run_check(self.jarvis, questions)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertRegex(run.stdout, r"NORUN\s+H1\s+Jarvis exited with code 3")
        self.assertRegex(run.stdout, r"Error: <[A-Z_]+> fell over")
        self.assertNotIn(self.model.url, run.stdout)
        self.assertIn("TOTAL 1/1 right", run.stdout)
        self.assertIn("did not run: 1", run.stdout)
        self.assert_nothing_left()

    def test_stopping_the_run_kills_jarvis_and_what_it_started(self):
        questions = self.questions(question("H1", "hang"), question("H2", "Tell me a joke"))
        for number in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
            with self.subTest(signal=number.name):
                pids = self.folder / "pids"
                pids.unlink(missing_ok=True)
                run = subprocess.Popen(self.arguments(self.jarvis, questions), env=self.environment(),
                                       stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
                self.addCleanup(run.kill)
                deadline = time.monotonic() + 30
                while not (pids.exists() and len(pids.read_text().split()) == 2):
                    self.assertLess(time.monotonic(), deadline)
                    time.sleep(0.05)
                run.send_signal(number)
                _, errors = run.communicate(timeout=20)
                self.assertEqual(run.returncode, 130, errors)
                self.assertIn("stopped", errors)
                for pid in map(int, pids.read_text().split()):
                    self.assert_gone(pid)
                self.assert_nothing_left()

    def assert_gone(self, pid):
        deadline = time.monotonic() + 10
        while time.monotonic() < deadline:
            state = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True)
            if not state.stdout.strip() or state.stdout.strip().startswith("Z"):
                return
            time.sleep(0.05)
        self.fail(f"process {pid} is still running")

    def test_what_a_killed_run_left_behind_is_removed_by_the_next(self):
        dead = subprocess.Popen([sys.executable, "-c", ""])
        dead.wait()
        stale = self.temp / f"{check.TEMP_PREFIX}{dead.pid}-old"
        stale.mkdir()
        alive = self.temp / f"{check.TEMP_PREFIX}{os.getpid()}-going"
        alive.mkdir()
        self.run_check(self.jarvis, self.questions(question("H1", "Tell me a joke")))
        self.assertFalse(stale.exists())
        self.assertTrue(alive.exists())

    def calendar_questions(self):
        return self.questions(
            question("C1", "diary", state="calendar", has=["Quiz night"]),
            question("H1", "Tell me a joke"),
            events=[{"day": "tonight", "title": "Quiz night"}])

    def test_calendar_questions_are_skipped_for_a_program_that_could_reach_google(self):
        for name, mark in [("real", "https://oauth2.googleapis.com/token " + check.FAKE_GOOGLE_URL.decode()),
                           ("events", "https://www.googleapis.com/calendar/v3"),
                           ("neither", "nothing here")]:
            with self.subTest(build=name):
                program = self.program(name, f"# {mark}\n{FAKE_JARVIS}")
                run = self.run_check(program, self.calendar_questions())
                self.assertEqual(run.returncode, 0, run.stderr)
                self.assertIn("skipped 1 (C1): the program has", run.stdout)
                self.assertIn("TOTAL 1/1 right", run.stdout)

    def test_calendar_questions_run_against_the_fake_google(self):
        program = self.program("calendar", f"# {check.FAKE_GOOGLE_URL.decode()}token\n{FAKE_JARVIS}")
        run = self.run_check(program, self.calendar_questions())
        self.assertIn("TOTAL 2/2 right", run.stdout, run.stdout + run.stderr)
        self.assert_nothing_left()

    def test_search_is_on_only_where_it_is_asked_for_and_finds_made_up_pages(self):
        program = self.program("search", f"# {check.FAKE_GOOGLE_URL.decode()}token\n{FAKE_JARVIS}")
        pages = {"korea": [{"title": "Palaces", "url": "https://a.example", "content": "x"}]}
        for more, elsewhere in [((), "off"), (("--with-search",), "Palaces")]:
            with self.subTest(more=more):
                questions = self.questions(
                    question("X1", "lookup", state="search", has=["Palaces"]),
                    question("H1", "lookup", has=[elsewhere]), facts=["My cat is Miso"], pages=pages)
                run = self.run_check(program, questions, *more)
                self.assertIn("TOTAL 2/2 right", run.stdout, run.stdout + run.stderr)
        self.assert_nothing_left()


if __name__ == "__main__":
    unittest.main()
