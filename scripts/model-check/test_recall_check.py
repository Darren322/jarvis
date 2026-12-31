#!/usr/bin/env python3
"""Tests for recall_check.py's reading, scoring and its made-up data.

    python3 -B scripts/model-check/test_recall_check.py
"""

import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import recall_check as check  # noqa: E402

SOURCES = {3: "ramen", 7: "film"}
# As `format_look_back` in src/interfaces/cli/diagnostics.rs writes it.
SEARCHED = ("Run diagnostics: outcome=Success\n"
            "Memory look back: elapsed=48.5ms brought_up=1 bar_with_words=0.7500 bar_alone=none"
            " [source=3 cosine=0.8123 words=yes strong=yes]"
            " [source=7 cosine=0.6100 words=no strong=no]\n")


def result(finds, candidates, verdict="HIT", bar=(0.75, None), group="choose"):
    return {"question": {"id": "Q", "set": group, "finds": finds}, "verdict": verdict,
            "found": [], "look_back": {"bar": bar, "candidates": candidates}}


class Reading(unittest.TestCase):
    def test_the_diagnostics_line(self):
        line = check.parse_line(SEARCHED, SOURCES)
        self.assertEqual(line["bar"], (0.75, None))
        self.assertEqual(line["sent"], 1)
        self.assertEqual(line["candidates"],
                         [("ramen", 0.8123, True, True), ("film", 0.61, False, False)])
        self.assertIn("gave_up", check.parse_line("Memory look back: gave up (x) elapsed=1s", {}))
        self.assertEqual(check.parse_line("Memory look back: not searched", {}),
                         {"candidates": []})
        self.assertIsNone(check.parse_line("Run diagnostics: outcome=Success", {}))

    def test_the_memories_of_the_request_that_asked(self):
        document = '<file id: 3>\n<metadata when: "today" />\nI liked Kumo.\n</file>\n'
        requests = [
            {"messages": [{"role": "user", "content": "Hello."}]},
            {"messages": [
                {"role": "user", "content": [{"type": "text", "text": document}]},
                {"role": "user", "content": "Which one? (a note)"},
            ]},
        ]
        self.assertEqual(check.brought_up(requests, "Which one?"), ["I liked Kumo."])
        self.assertEqual(check.brought_up(requests, "Hello."), [])
        self.assertIsNone(check.brought_up(requests, "Where is it?"))

    def test_a_duration_as_rust_prints_it(self):
        for text, seconds in (("1.0s", 1.0), ("48ms", 0.048), ("950µs", 0.00095)):
            self.assertAlmostEqual(check.as_seconds(text), seconds)


class Scoring(unittest.TestCase):
    def test_each_verdict(self):
        find, nothing = {"finds": ["ramen"]}, {"finds": []}
        tool = {"finds": [], "tool": True}
        searched = {"candidates": []}
        cases = [
            (find, ["ramen"], searched, "HIT"),
            (find, [], searched, "MISS"),
            (find, ["ramen", "film"], searched, "WRONG"),
            (nothing, [], searched, "OK"),
            (nothing, ["film"], searched, "WRONG"),
            (tool, [], None, "OK"),
            (tool, [], searched, "FAIL"),
            # Nothing found proves nothing when the search did not run.
            (nothing, [], None, "NORUN"),
            (nothing, [], {"gave_up": "gave up"}, "NORUN"),
            (nothing, None, searched, "NORUN"),
        ]
        for question, found, look_back, expected in cases:
            self.assertEqual(check.verdict(question, found, look_back), expected,
                             (question, found, look_back))

    def test_a_bar_is_scored_from_the_candidates(self):
        results = [
            result(["ramen"], [("ramen", 0.80, True, True)]),
            result([], [("film", 0.76, True, True)], verdict="WRONG"),
        ]
        self.assertEqual(check.score_at(results, (0.75, None)), (1, 1, 1))
        self.assertEqual(check.score_at(results, (0.77, None)), (1, 1, 0))
        self.assertEqual(check.score_at(results, (0.81, None)), (0, 1, 0))
        self.assertEqual(check.score_at(results, (0.81, 0.79)), (1, 1, 0))

    def test_only_two_are_brought_up(self):
        three = [result(["c"], [("a", 0.9, True, True), ("b", 0.9, True, True),
                                ("c", 0.9, True, True)])]
        self.assertEqual(check.score_at(three, (0.75, None)), (0, 1, 1))

    def test_the_sweep_takes_the_strictest_of_the_best_on_the_choosing_set_only(self):
        results = [
            result(["ramen"], [("ramen", 0.80, True, True)]),
            result([], [("film", 0.70, True, False)], verdict="OK"),
            result([], [("film", 0.99, True, True)], verdict="WRONG", group="check"),
        ]
        best = check.sweep(results)
        self.assertEqual(best[0], (0.80, None))
        self.assertEqual(min(bar[0] for bar in best if bar[1] is None), 0.71)

    def test_a_sweep_rule_unlike_the_programs_is_reported(self):
        agreed = result(["ramen"], [("ramen", 0.80, True, True)])
        rounded = result(["ramen"], [("ramen", 0.75, True, False)])
        unlike = result(["ramen"], [("ramen", 0.90, False, True)])
        self.assertEqual(check.disagreements([agreed, rounded]), [])
        self.assertEqual(check.disagreements([unlike]), [("Q", "ramen")])


class Data(unittest.TestCase):
    def setUp(self):
        self.data = json.loads(check.DATA.read_text(encoding="utf-8"))

    def test_each_set_has_as_many_that_find_nothing_as_that_find(self):
        for name in check.SETS:
            finds = [q["finds"] for q in self.data["questions"] if q["set"] == name]
            to_find = sum(bool(one) for one in finds)
            self.assertGreaterEqual(to_find, 10, name)
            self.assertGreaterEqual(len(finds) - to_find, to_find, name)

    def test_the_sets_share_nothing_to_find(self):
        found = {name: {key for q in self.data["questions"] if q["set"] == name
                        for key in q["finds"]} for name in check.SETS}
        self.assertEqual(found["choose"] & found["check"], set())

    def test_every_key_exists_once_and_every_id_once(self):
        turns = check.turns_of(self.data)
        keys = [key for key, _, _ in turns]
        self.assertEqual(len(set(keys)), len(keys))
        self.assertEqual(len({said for _, said, _ in turns}), len(turns))
        ids = [q["id"] for q in self.data["questions"]]
        self.assertEqual(len(set(ids)), len(ids))
        for question in self.data["questions"]:
            self.assertLessEqual(set(question["finds"]), set(keys), question["id"])

    def test_nothing_said_or_asked_asks_him_to_remember(self):
        asking = ("remember", "recall", "last time", "did i tell you", "did i say", "did you")
        said = [said for _, said, _ in check.turns_of(self.data)]
        for text in said + [q["ask"] for q in self.data["questions"]]:
            self.assertFalse([phrase for phrase in asking if phrase in text.lower()], text)


if __name__ == "__main__":
    unittest.main()
