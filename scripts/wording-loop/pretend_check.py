#!/usr/bin/env python3
"""Stands in for model_check.py under `--pretend FILE` of wording_loop.py and gepa_loop.py.

FILE is JSON. Each wording's name (`baseline`, or a patch's file name without
`.patch`) maps question ids to the outcomes of its two runs: "right", "wrong",
"did_not_run" or "missing", one word for both runs or two words. Unlisted
questions are right. "hang" or "fail" may name a wording whose check never ends,
or cannot run.

A "try" of gepa_loop.py has a made-up name, so two more keys go by content:
"always" maps ids to outcomes for every wording, and "when" maps a marker to the
outcomes of a program that holds it. A wording's own entry wins over a marker,
and a marker over "always". Each call adds a line to FILE.asked: the wording, the
ids and the markers found.
"""

import argparse
import hashlib
import json
import os
import sys
import time


def main(argv=None):
    parser = argparse.ArgumentParser()
    parser.add_argument("program")
    for name in ("--env", "--questions", "--results", "--save"):
        parser.add_argument(name, required=True)
    parser.add_argument("--only")
    arguments = parser.parse_args(argv)
    wording, run = arguments.save.rsplit("-", 1)
    with open(os.environ["WORDING_LOOP_PRETEND"], encoding="utf-8") as source:
        script = json.load(source)
    if script.get("hang") == wording:
        with open(os.environ["WORDING_LOOP_PRETEND"] + ".pid", "w", encoding="utf-8") as pid:
            pid.write(str(os.getpid()))
        time.sleep(600)
    if script.get("fail") == wording:
        print("model check: pretend failure", file=sys.stderr)
        return 2
    with open(arguments.questions, encoding="utf-8") as source:
        questions = json.load(source)["questions"]
    if arguments.only:
        questions = [q for q in questions if q["id"] in arguments.only.split(",")]
    with open(arguments.program, "rb") as source:
        program = source.read()
    markers = [marker for marker in script.get("when", {}) if marker.encode() in program]
    outcomes = dict(script.get("always", {}))
    for marker in markers:
        outcomes.update(script["when"][marker])
    outcomes.update(script.get(wording, {}))
    with open(os.environ["WORDING_LOOP_PRETEND"] + ".asked", "a", encoding="utf-8") as log:
        log.write(json.dumps([wording, [q["id"] for q in questions], markers]) + "\n")
    results = {}
    for question in questions:
        words = outcomes.get(question["id"], "right").split()
        outcome = words[min(int(run), len(words)) - 1]
        if outcome == "missing":
            continue
        said = f"pretend answer {outcome} to {question['id']}"
        results[question["id"]] = {
            "outcome": outcome, "called": [], "said": said, "note": "pretend",
            "tool": True, "args": None, "answer": outcome == "right",
            "spec": hashlib.sha256(json.dumps(question, sort_keys=True).encode()).hexdigest()[:16],
        }
        print(f"{outcome} {question['id']} {said}")  # model_check.py prints these too.
    with open(os.path.join(arguments.results, f"{arguments.save}.json"), "w", encoding="utf-8") as target:
        json.dump({"model": "pretend", "questions": results}, target)
    return 0


if __name__ == "__main__":
    sys.exit(main())
