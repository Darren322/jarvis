#!/usr/bin/env python3
"""Stands in for model_check.py under `wording_loop.py --pretend FILE`.

FILE is JSON. Each wording's name (`baseline`, or a patch's file name without
`.patch`) maps question ids to the outcomes of its two runs: "right", "wrong",
"did_not_run" or "missing", one word for both runs or two words. Unlisted
questions are right. "hang" or "fail" may name a wording whose check never ends,
or cannot run.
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
    results = {}
    for question in questions:
        words = script.get(wording, {}).get(question["id"], "right").split()
        outcome = words[min(int(run), len(words)) - 1]
        if outcome == "missing":
            continue
        said = f"pretend answer {outcome} to {question['id']}"
        results[question["id"]] = {
            "outcome": outcome, "called": [], "said": said, "note": "pretend",
            "spec": hashlib.sha256(json.dumps(question, sort_keys=True).encode()).hexdigest()[:16],
        }
        print(f"{outcome} {question['id']} {said}")  # model_check.py prints these too.
    with open(os.path.join(arguments.results, f"{arguments.save}.json"), "w", encoding="utf-8") as target:
        json.dump({"model": "pretend", "questions": results}, target)
    return 0


if __name__ == "__main__":
    sys.exit(main())
