#!/usr/bin/env python3
"""Tests for note_check.py's scoring and its list.

    python3 -B scripts/model-check/test_note_check.py
"""

import json
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import note_check as check  # noqa: E402


class Scoring(unittest.TestCase):
    def test_a_fact_is_found_missed_or_too_many(self):
        cat = {"id": "F1", "said": "My cat is Miso.", "facts": ["cat.*miso"]}
        question = {"id": "N1", "said": "Where is Miso?", "facts": []}
        self.assertEqual(check.score(cat, ["The user's cat is called Miso."]), ([], []))
        self.assertEqual(check.score(cat, []), (["cat.*miso"], []))
        self.assertEqual(check.score(cat, ["The user likes tea."]),
                         (["cat.*miso"], ["The user likes tea."]))
        self.assertEqual(check.score(question, ["The user has Miso."]), ([], ["The user has Miso."]))

    def test_a_true_fact_that_need_not_be_noted_is_neither(self):
        talk = {"id": "F1", "said": "", "facts": ["nurse"], "also": ["harbour"]}
        self.assertEqual(check.score(talk, ["The user works at the harbour."]), (["nurse"], []))

    def test_the_report_counts_only_what_was_examined(self):
        talks = [{"id": f"F{n}", "said": "I like tea.", "facts": ["tea"]} for n in (1, 2, 3)]
        lines = check.report(talks, 2, [(1, "The user likes tea."), (2, "The user is Bo.")])
        self.assertEqual(lines[-1], "noted 1 of 2 facts, and 1 too many, in 2 of 3 conversations")

    def test_the_list_has_40_conversations_and_half_state_nothing(self):
        talks = json.loads(check.CONVERSATIONS.read_text(encoding="utf-8"))
        self.assertGreaterEqual(len(talks), 40)
        self.assertEqual(sum(not talk["facts"] for talk in talks) * 2, len(talks))
        self.assertEqual(len({talk["id"] for talk in talks}), len(talks))
        for talk in talks:
            for pattern in talk["facts"] + talk.get("also", []):
                re.compile(pattern)


if __name__ == "__main__":
    unittest.main()
