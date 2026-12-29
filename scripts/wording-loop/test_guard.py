#!/usr/bin/env python3
"""Tests for guard.py. The patches are made from copies of the repository's own
files, in a temporary git repository.

    python3 -B scripts/wording-loop/test_guard.py
"""

import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import guard  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
COPIED = ("src/tools", "src/features/assistant", "src/clients/google_calendar.rs",
          "scripts/model-check", "scripts/wording-loop")
CURRENT_TIME = "src/tools/current_time.rs"
SHOW_PANEL = "src/tools/show_panel.rs"
SET_TIMER = "src/tools/timers/set_timer.rs"
TIMERS = "src/tools/timers/mod.rs"
ASSISTANT = "src/features/assistant/mod.rs"


def quiet_git(repo, *args):
    """git with no config of the user's, so a commit needs no one and signs nothing."""
    env = {name: value for name, value in os.environ.items() if not name.startswith("GIT_")}
    env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1")
    return subprocess.run(["git", "-C", str(repo), "-c", "user.name=t", "-c", "user.email=t@example.invalid",
                           *args], env=env, check=True, capture_output=True).stdout


def make_repo(folder, files):
    for name, text in files.items():
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    quiet_git(folder, "init", "--quiet")
    quiet_git(folder, "add", "-A")
    quiet_git(folder, "commit", "--quiet", "-m", "start")


def make_patch(repo, target, edit):
    """The patch `edit(repo)` amounts to, written to `target`; the repo stays as it was."""
    edit(repo)
    quiet_git(repo, "add", "-A")
    target.write_bytes(quiet_git(repo, "diff", "--cached", "--binary", "--no-renames"))
    quiet_git(repo, "reset", "--quiet", "--hard")
    quiet_git(repo, "clean", "--quiet", "-fd")
    return target


def replace(name, old, new):
    def edit(repo):
        path = repo / name
        text = path.read_text(encoding="utf-8")
        if text.count(old) < 1:
            raise AssertionError(f"{name} no longer holds {old!r}")
        path.write_text(text.replace(old, new, 1), encoding="utf-8")
    return edit


def write(name, content):
    def edit(repo):
        (repo / name).parent.mkdir(parents=True, exist_ok=True)
        (repo / name).write_bytes(content if isinstance(content, bytes) else content.encode())
    return edit


def write_ignored(name, content):
    """A file git would not notice by itself, staged all the same."""
    def edit(repo):
        write(name, content)(repo)
        quiet_git(repo, "add", "--force", name)
    return edit


def append(name, text):
    def edit(repo):
        with open(repo / name, "a", encoding="utf-8") as file:
            file.write(text)
    return edit


def several(*edits):
    def edit(repo):
        for each in edits:
            each(repo)
    return edit


def remove(name):
    return lambda repo: (repo / name).unlink()


def rename(name, to):
    return lambda repo: (repo / name).rename(repo / to)


def make_executable(name):
    return lambda repo: (repo / name).chmod(0o755)


def link(name, to):
    def edit(repo):
        (repo / name).unlink()
        (repo / name).symlink_to(to)
    return edit


class Patches(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = Path(tempfile.mkdtemp(prefix="guard-test-"))
        cls.addClassCleanup(shutil.rmtree, cls.root)
        cls.repo = cls.root / "repo"
        for name in COPIED:
            source, copy = REPO / name, cls.repo / name
            copy.parent.mkdir(parents=True, exist_ok=True)
            if source.is_dir():
                shutil.copytree(source, copy, ignore=shutil.ignore_patterns("__pycache__"))
            else:
                shutil.copy(source, copy)
        (cls.repo / ".gitignore").write_text("/data/\n*.log\n")
        make_repo(cls.repo, {})

    def judge(self, edit):
        return guard.check_patch(self.repo, make_patch(self.repo, self.root / "p.patch", edit))

    def test_new_wording_is_accepted(self):
        preamble = guard.PREAMBLE
        cases = {
            "preamble": replace(preamble, "a cheeky voice assistant", "a polite voice assistant"),
            "preamble rewritten": write(preamble, "You are Jarvis. Be brief.\n"),
            "tool description": replace(CURRENT_TIME, "Reads this Pi's clock.", "Tells the time."),
            "argument description": replace(CURRENT_TIME, "What the question asks for.",
                                            "Which part of the clock is asked."),
            "tool result": replace(SHOW_PANEL, "Failed: no screen is connected.", "Failed: there is no screen."),
            "note after a prompt": replace(ASSISTANT, "reply with one short, playful sentence",
                                           "answer in one short sentence"),
            "error the model is told": replace(TIMERS, "the timer service could not do it",
                                               "the timers did not answer"),
            "placeholders kept": replace(SET_TIMER, "a whole number from {MIN_TIMER_MINUTES} to "
                                         "{MAX_TIMER_MINUTES}", "{MIN_TIMER_MINUTES} up to {MAX_TIMER_MINUTES}"),
            "lines wrapped anew": replace(CURRENT_TIME, "Reads this Pi's clock. Use it ",
                                          "Reads this Pi's clock. \\\n         Use it "),
            "two files": several(replace(preamble, "cheeky", "dry"),
                                 replace(CURRENT_TIME, "never guess them", "never make one up")),
        }
        for name, edit in cases.items():
            with self.subTest(name):
                found, added = self.judge(edit)
                self.assertTrue(found)
                self.assertIsInstance(added, int)

    def test_the_characters_added_are_counted(self):
        self.assertEqual(self.judge(replace(guard.PREAMBLE, "cheeky", "very cheeky"))[1], 5)
        self.assertEqual(self.judge(replace(CURRENT_TIME, "never guess them", "never guess"))[1], -5)

    def test_anything_but_wording_is_refused(self):
        preamble = guard.PREAMBLE
        cases = [
            # what is changed, the reason given, the edit
            ("code", "code changed", replace(CURRENT_TIME, "args.part))", "TimePart::All))")),
            ("added code", "code changed", replace(CURRENT_TIME, "Ok(answer(", "panic!();\n        Ok(answer(")),
            ("code at the end", "code changed", append(CURRENT_TIME, "pub fn extra() {}\n")),
            ("layout", "code changed", replace(CURRENT_TIME, "    fn description", "  fn description")),
            ("enum value", "not wording", replace(CURRENT_TIME, '["time", "date", "all"]',
                                                  '["clock", "date", "all"]')),
            ("argument name", "not wording", replace(CURRENT_TIME, '"part": {', '"which": {')),
            ("argument field", "code changed", replace(CURRENT_TIME, "pub part: TimePart", "pub which: TimePart")),
            ("tool name", "not wording", replace(CURRENT_TIME, '"current_time";', '"the clock reader for you";')),
            ("short format", "not wording", replace(CURRENT_TIME, '"%-I:%M %p"', '"%H:%M"')),
            ("text made short", "not wording", replace(CURRENT_TIME, '"What the question asks for."',
                                                       '"The part."')),
            ("text split in two", "not wording", replace(
                CURRENT_TIME, '"What the question asks for."',
                'concat!("What the question ", "asks for, in full.")')),
            ("placeholder renamed", "placeholders", replace(SET_TIMER, "to {MAX_TIMER_MINUTES}),",
                                                            "to {MIN_TIMER_MINUTES}),")),
            ("placeholder dropped", "placeholders", replace(SET_TIMER, "to {MAX_TIMER_MINUTES}),", "to a day),")),
            ("placeholder added", "placeholders", replace(SET_TIMER, "Puts a timer", "Puts {a} timer")),
            ("placeholder by escape", "placeholders", replace(SET_TIMER, "Puts a timer",
                                                              "Puts \\x7ba\\x7d timer")),
            ("placeholder by code point", "placeholders", replace(SET_TIMER, "Puts a timer",
                                                                  "Puts \\u{7b}a\\u{7D} timer")),
            ("doubled brace", "placeholders", replace(SET_TIMER, "Puts a timer", "Puts {{a}} timer")),
            ("hidden character", "cannot be seen", replace(CURRENT_TIME, "Reads this", "Reads \\u{202e}this")),
            ("hidden in preamble", "cannot be seen", replace(preamble, "cheeky", "che\u200beky")),
            ("comment changed", "comment changed", replace(CURRENT_TIME, "/// Tells the model the real time",
                                                           "/// Tells the model a time")),
            ("comment added", "comment changed", replace(CURRENT_TIME, "use jiff", "// new\nuse jiff")),
            ("new file", "not added", write("src/tools/extra.rs", "pub fn extra() {}\n")),
            ("new ignored file", "only wording may change", write_ignored("data/extra.log", "x\n")),
            ("new ignored file beside sources", "only wording may change", write_ignored("src/tools/extra.log", "pub fn extra() {}\n")),
            ("removed file", "not added", remove("src/tools/close_panel.rs")),
            ("renamed file", "not added", rename(CURRENT_TIME, "src/tools/clock.rs")),
            ("made executable", "not added", make_executable(CURRENT_TIME)),
            ("preamble as a link", "not added", link(preamble, "note_facts.txt")),
            ("questions", "only wording may change", replace("scripts/model-check/questions.json",
                                                             "What time is it?", "Tell me the time please")),
            ("scorer", "only wording may change", replace("scripts/model-check/model_check.py",
                                                          "def score(", "def scored(")),
            ("this guard", "only wording may change", replace("scripts/wording-loop/guard.py",
                                                              "MIN_TEXT_CHARS = 20", "MIN_TEXT_CHARS = 1")),
            ("this command", "only wording may change", replace("scripts/wording-loop/wording_loop.py",
                                                                "MAX_UNDECIDED = 3", "MAX_UNDECIDED = 90")),
            ("fact prompt", "only wording may change", replace("src/features/assistant/note_facts.txt",
                                                               "a", "the")),
            ("tool guidance", "only wording may change", replace("src/tools/CLAUDE.md", "Adding", "Removing")),
            ("another source", "only wording may change", replace(
                "src/clients/google_calendar.rs", "https://oauth2.googleapis.com/token", "http://example.invalid/t")),
            ("empty preamble", "empty", write(preamble, "\n")),
            ("not text", "not text", write(preamble, b"You are \xff Jarvis, a voice assistant.\n")),
            ("wording and code", "code changed", several(
                replace(preamble, "cheeky", "dry"), replace(CURRENT_TIME, "args.part))", "TimePart::All))"))),
        ]
        for name, reason, edit in cases:
            with self.subTest(name):
                with self.assertRaises(guard.Refused) as refused:
                    self.judge(edit)
                self.assertIn(reason, str(refused.exception))

    def test_a_patch_that_does_not_fit_or_holds_nothing_is_refused(self):
        patch = self.root / "p.patch"
        for text in ("", "not a patch\n",
                     "--- a/src/tools/mod.rs\n+++ b/src/tools/mod.rs\n@@ -1 +1 @@\n-nothing here\n+x\n",
                     "--- /dev/null\n+++ b/../outside\n@@ -0,0 +1 @@\n+x\n"):
            with self.subTest(text=text):
                patch.write_text(text)
                with self.assertRaisesRegex(guard.Refused, "does not apply"):
                    guard.check_patch(self.repo, patch)

    def test_a_patch_that_applies_and_changes_nothing_is_refused(self):
        first, second = (self.repo / guard.PREAMBLE).read_text().splitlines()[:2]
        patch = self.root / "p.patch"
        patch.write_text(f"--- a/{guard.PREAMBLE}\n+++ b/{guard.PREAMBLE}\n"
                         f"@@ -1,2 +1,2 @@\n-{first}\n+{first}\n {second}\n")
        with self.assertRaisesRegex(guard.Refused, "changes nothing"):
            guard.check_patch(self.repo, patch)

    def test_checking_leaves_the_checkout_as_it_was(self):
        self.judge(replace(guard.PREAMBLE, "cheeky", "dry"))
        self.assertEqual(quiet_git(self.repo, "status", "--porcelain"), b"")


class Reading(unittest.TestCase):
    def test_every_real_file_is_read_whole(self):
        paths = [p for folder in guard.RUST_FOLDERS for p in sorted((REPO / folder).rglob("*.rs"))]
        self.assertGreater(len(paths), 15)
        for path in paths:
            with self.subTest(path.name):
                source = path.read_text(encoding="utf-8")
                self.assertEqual("".join(t.source for t in guard.tokens(source)), source)
                self.assertEqual(guard.compare_rust(source, source), 0)

    def test_each_kind_of_token_is_told_apart(self):
        cases = {
            "'a'": ["char"], "'\\''": ["char"], "'\"'": ["char"], "b'\"'": ["char"], "'\\u{7b}'": ["char"],
            "<'a, 'static>": ["punct", "lifetime", "punct", "space", "lifetime", "punct"],
            '"a // b"': ["text"], 'r"a\\"': ["text"], 'r#"say "hi" now"#': ["text"],
            'b"x y"': ["bytes"], 'br#"x y"#': ["bytes"], 'c"x y"': ["bytes"],
            "r#type": ["word"], "/* a /* \" */ b */": ["comment"], "// it's\n": ["comment", "space"],
        }
        for source, kinds in cases.items():
            with self.subTest(source=source):
                self.assertEqual([t.kind for t in guard.tokens(source)], kinds)

    def test_what_cannot_be_read_for_certain_is_refused(self):
        for source in ['"open', "r#\"open\"", "/* open", "'ab'", "' ", 'f"text"', '#"text"#', "##",
                       '"a"suffix', "'a'b", '"\\q"', '"\\xff"', '"\\u{d800}"', "let café = 1;", "a\r\nb",
                       "`", 'br"open']:
            with self.subTest(source=source):
                with self.assertRaises(guard.Refused):
                    guard.tokens(source)

    def test_a_text_holds_what_rust_would_give_it(self):
        source = '"a\\tb\\n\\x41\\u{42}\\\\ \\\n     c\\""'
        self.assertEqual(guard.tokens(source)[0].value, 'a\tb\nAB\\ c"')

    def test_only_long_texts_with_a_space_outside_attributes_are_wording(self):
        def const(value):
            return f"const A: &str = {value};"

        nineteen, twenty = "a text of 19 chars!", "a text of 20 chars!!"
        self.assertEqual((len(nineteen), len(twenty)), (19, 20))
        other = "another text of its own"
        cases = [
            # old, new, accepted
            (const(f'"{twenty}"'), const(f'"{other}"'), True),
            (const(f'"{nineteen}"'), const(f'"{other}"'), False),
            (const(f'"{twenty}"'), const(f'"{nineteen}"'), False),
            (const('"nospaceatallinthislongvalue"'), const(f'"{other}"'), False),
            # Indentation a line continuation drops does not make a text long.
            (const('"ab \\\n                    c"'), const(f'"{other}"'), False),
            (const(f'r#"{twenty}"#'), const(f'r#"{other}"#'), True),
            (const(f'r#"{twenty}"#'), const(f'"{other}"'), False),
            (const(f'r"{twenty}"'), const(f'r#"{other}"#'), False),
            (const(f'b"{twenty}"'), const(f'b"{other}"'), False),
            (const("'a'"), const("'b'"), False),
            (f'#[error("{twenty}")] struct A;', f'#[error("{other}")] struct A;', True),
            (f'# [ error ("{twenty}")] struct A;', f'# [ error ("{other}")] struct A;', True),
            (f'#[serde(rename = "{twenty}")] struct A;', f'#[serde(rename = "{other}")] struct A;', False),
            (f'#[cfg_attr(x, error("{twenty}"))] struct A;', f'#[cfg_attr(x, error("{other}"))] struct A;',
             False),
            (f'#![doc = "{twenty}"]', f'#![doc = "{other}"]', False),
            (f'#[a[0]] const A: &str = "{twenty}";', f'#[a[0]] const A: &str = "{other}";', True),
            (f'/* "{twenty}" */', f'/* "{other}" */', False),
        ]
        for old, new, accepted in cases:
            with self.subTest(old=old, new=new):
                if accepted:
                    guard.compare_rust(old, new)
                else:
                    with self.assertRaises(guard.Refused):
                        guard.compare_rust(old, new)


if __name__ == "__main__":
    unittest.main()
