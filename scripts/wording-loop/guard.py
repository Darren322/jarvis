"""Whether a patch changes only what Jarvis tells its model.

A patch is judged by the files it produces, never by its own text: it is applied
to a throwaway git index, and every changed file is compared with the one at HEAD.
Only `preamble.txt`, and the texts inside some string literals of the Rust files
in `src/tools/` and `src/features/assistant/`, may differ. Anything this file
cannot read for certain is refused.
"""

import os
import re
import subprocess
import tempfile
import unicodedata
from itertools import zip_longest
from pathlib import Path
from typing import NamedTuple

PREAMBLE = "src/features/assistant/preamble.txt"
RUST_FOLDERS = ("src/tools/", "src/features/assistant/")
PLAIN_FILE = "100644"
# A shorter literal, or one without a space, may be a name or a value the program
# compares, so it stays as it is.
MIN_TEXT_CHARS = 20
# The one attribute whose text the model reads: a tool error is sent to it.
TEXT_ATTRIBUTE = "error"

SPACE = re.compile(r"[ \t\n]+")
LINE_COMMENT = re.compile(r"//[^\n]*")
WORD = re.compile(r"[A-Za-z0-9_]+")
STRING = re.compile(r'"(?:[^"\\]|\\.)*"', re.DOTALL)
RAW_OPEN = re.compile(r'(#*)"')
RAW_NAME = re.compile(r"#[A-Za-z_][A-Za-z0-9_]*")
CHAR = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|[^\n])|[^'\\\n])'")
LIFETIME = re.compile(r"'[A-Za-z_][A-Za-z0-9_]*(?![A-Za-z0-9_'])")
ESCAPE = re.compile(
    r"""\\(?:(?P<more>\n[ \t\n\r]*)|(?P<simple>[nrt\\0'"])"""
    r"""|x(?P<byte>[0-7][0-9a-fA-F])|u\{(?P<code>[0-9a-fA-F][0-9a-fA-F_]*)\})""")
SIMPLE_ESCAPES = {"n": "\n", "r": "\r", "t": "\t", "\\": "\\", "0": "\0", "'": "'", '"': '"'}
# Every brace of a text, so that no placeholder and no `{{` can come, go or move.
BRACES = re.compile(r"\{\{|\}\}|\{[^{}]*\}|\{|\}")


class Refused(Exception):
    """Why a patch is not accepted, in one sentence."""


class Token(NamedTuple):
    kind: str  # space, comment, text, bytes, char, lifetime, word or punct
    source: str
    line: int
    value: str = None  # what a `text` literal holds, escapes resolved


class Change(NamedTuple):
    """One file a patch changes, as git sees it."""

    path: str
    old_mode: str
    new_mode: str
    old_blob: str
    new_blob: str


# Reading Rust ------------------------------------------------------------------


def unescape(body, line):
    """What the body of a `"..."` literal holds."""
    pieces, at = [], 0
    while (slash := body.find("\\", at)) >= 0:
        found = ESCAPE.match(body, slash)
        if not found:
            raise Refused(f"line {line}: a string has an escape that cannot be read")
        pieces.append(body[at:slash])
        if found["simple"]:
            pieces.append(SIMPLE_ESCAPES[found["simple"]])
        elif found["byte"]:
            pieces.append(chr(int(found["byte"], 16)))
        elif found["code"]:
            number = int(found["code"].replace("_", ""), 16)
            if number > 0x10FFFF or 0xD800 <= number <= 0xDFFF:
                raise Refused(f"line {line}: a string has an escape that cannot be read")
            pieces.append(chr(number))
        at = found.end()
    pieces.append(body[at:])
    return "".join(pieces)


def block_comment_end(source, start, line):
    """Block comments nest."""
    depth, at = 0, start
    while at < len(source):
        if source.startswith("/*", at):
            depth, at = depth + 1, at + 2
        elif source.startswith("*/", at):
            depth, at = depth - 1, at + 2
            if not depth:
                return at
        else:
            at += 1
    raise Refused(f"line {line}: a comment is never closed")


def next_token(source, at, line):
    """The token that starts at `at`, as (kind, end, value)."""
    here = source[at]
    if found := SPACE.match(source, at):
        return "space", found.end(), None
    if found := LINE_COMMENT.match(source, at):
        return "comment", found.end(), None
    if source.startswith("/*", at):
        return "comment", block_comment_end(source, at, line), None
    if here == '"':
        found = STRING.match(source, at)
        if not found:
            raise Refused(f"line {line}: a string is never closed")
        return "text", found.end(), unescape(found[0][1:-1], line)
    if here == "'":
        if found := CHAR.match(source, at):
            return "char", found.end(), None
        if found := LIFETIME.match(source, at):
            return "lifetime", found.end(), None
        raise Refused(f"line {line}: a quote that is neither a character nor a lifetime")
    if found := WORD.match(source, at):
        return prefixed_token(source, found[0], found.end(), line)
    if here == "#" and source[at + 1:at + 2] in ('"', "#"):
        raise Refused(f"line {line}: a form of string that cannot be read")
    if "!" <= here <= "~" and here != "`":
        return "punct", at + 1, None
    raise Refused(f"line {line}: a character that cannot be read outside a text")


def prefixed_token(source, word, end, line):
    """A word, or the literal it is the prefix of (`r#"`, `b'`, `br"`)."""
    after = source[end:end + 1]
    if word in ("r", "br", "cr") and after in ('"', "#"):
        if opened := RAW_OPEN.match(source, end):
            close = '"' + opened[1]
            stop = source.find(close, opened.end())
            if stop < 0:
                raise Refused(f"line {line}: a raw string is never closed")
            kind = "text" if word == "r" else "bytes"
            value = source[opened.end():stop] if word == "r" else None
            return kind, stop + len(close), value
        if word == "r" and (name := RAW_NAME.match(source, end)):
            return "word", name.end(), None
        raise Refused(f"line {line}: a raw string that cannot be read")
    if word in ("b", "c") and after == '"':
        if found := STRING.match(source, end):
            return "bytes", found.end(), None
        raise Refused(f"line {line}: a string is never closed")
    if word == "b" and after == "'":
        if found := CHAR.match(source, end):
            return "char", found.end(), None
        raise Refused(f"line {line}: a byte that cannot be read")
    if after in ('"', "'"):
        raise Refused(f"line {line}: a literal prefix that cannot be read")
    return "word", end, None


def tokens(source):
    """The whole file as tokens: joined, their sources give the file back."""
    found, at, line = [], 0, 1
    while at < len(source):
        kind, end, value = next_token(source, at, line)
        if kind in ("text", "bytes", "char") and WORD.match(source, end):
            raise Refused(f"line {line}: a literal with a suffix")
        found.append(Token(kind, source[at:end], line, value))
        line += source.count("\n", at, end)
        at = end
    return found


def attributes(found):
    """For each token, the name of the `#[...]` it stands in, else None."""
    inside = [None] * len(found)
    code = [at for at, token in enumerate(found) if token.kind not in ("space", "comment")]
    position = 0
    while position < len(code):
        start = position
        position += 1
        if found[code[start]].source != "#":
            continue
        opening = position
        if opening < len(code) and found[code[opening]].source == "!":
            opening += 1
        if opening >= len(code) or found[code[opening]].source != "[":
            continue
        name = found[code[opening + 1]].source if opening + 1 < len(code) else ""
        depth, position = 0, opening
        while position < len(code):
            depth += {"[": 1, "]": -1}.get(found[code[position]].source, 0)
            position += 1
            if not depth:
                break
        for at in range(code[start], code[position - 1] + 1):
            inside[at] = name
    return inside


def is_wording(token, attribute):
    """Whether a literal's text may be rewritten."""
    return (token.kind == "text" and attribute in (None, TEXT_ATTRIBUTE)
            and len(token.value) >= MIN_TEXT_CHARS and " " in token.value)


# Comparing two files -----------------------------------------------------------


def check_text(old, new, line):
    """One rewritten text: the same placeholders, and nothing that cannot be seen."""
    if BRACES.findall(old) != BRACES.findall(new):
        raise Refused(f"line {line}: the placeholders of a text changed")
    if any(c not in "\n\t" and unicodedata.category(c).startswith("C") and c not in old for c in new):
        raise Refused(f"line {line}: a text got a character that cannot be seen")


def compare_rust(old, new):
    """Refuses unless the two differ only inside wording. Returns the characters added."""
    old_tokens, new_tokens = tokens(old), tokens(new)
    pairs = zip_longest(zip(old_tokens, attributes(old_tokens)),
                        zip(new_tokens, attributes(new_tokens)))
    added = 0
    for before, after in pairs:
        if before is None or after is None:
            raise Refused(f"line {(before or after)[0].line}: code changed")
        (a, a_attribute), (b, b_attribute) = before, after
        if is_wording(a, a_attribute) and is_wording(b, b_attribute):
            # The same quotes, so that a raw string stays one.
            if a.source[:a.source.index('"') + 1] != b.source[:b.source.index('"') + 1]:
                raise Refused(f"line {a.line}: the quotes of a text changed")
            check_text(a.value, b.value, a.line)
            added += len(b.value) - len(a.value)
        elif (a.kind, a.source) != (b.kind, b.source):
            if "comment" in (a.kind, b.kind):
                raise Refused(f"line {a.line}: a comment changed")
            if {a.kind, b.kind} & {"text", "bytes", "char"}:
                raise Refused(
                    f"line {a.line}: a literal that is not wording changed (wording is a text of "
                    f"{MIN_TEXT_CHARS} characters or more with a space, and in an attribute only "
                    f"in #[{TEXT_ATTRIBUTE}])")
            raise Refused(f"line {a.line}: code changed")
    return added


def compare_preamble(old, new):
    if not new.strip():
        raise Refused("the preamble is empty")
    check_text(old, new, 1)
    return len(new) - len(old)


def may_change(path):
    return path == PREAMBLE or (path.endswith(".rs") and path.startswith(RUST_FOLDERS))


# The patch ---------------------------------------------------------------------


def git(repo, *args, env=None):
    """git's output as bytes. The caller's GIT_ variables never reach it, so that
    it works on `repo` and on nothing else."""
    clean = {name: value for name, value in os.environ.items() if not name.startswith("GIT_")}
    done = subprocess.run(["git", "-C", str(repo), *args], env={**clean, **(env or {})},
                          stdin=subprocess.DEVNULL, capture_output=True)
    if done.returncode:
        lines = done.stderr.decode(errors="replace").strip().splitlines()
        raise Refused(f"git {args[0]} failed: {lines[0] if lines else done.returncode}")
    return done.stdout


def changes(repo, env=None):
    """What the index holds that HEAD does not."""
    raw = git(repo, "diff", "--cached", "--raw", "--no-renames", "--no-abbrev", "-z", "HEAD", env=env)
    fields = raw.decode(errors="surrogateescape").split("\0")[:-1]
    found = []
    for header, path in zip(fields[::2], fields[1::2]):
        old_mode, new_mode, old_blob, new_blob, _status = header.lstrip(":").split()
        found.append(Change(path, old_mode, new_mode, old_blob, new_blob))
    return found


def check_change(repo, change):
    if not may_change(change.path):
        raise Refused(f"{change.path}: only wording may change, not this file")
    # An added or a removed file has no mode on one side, so this refuses it too.
    if (change.old_mode, change.new_mode) != (PLAIN_FILE, PLAIN_FILE):
        raise Refused(f"{change.path}: a file may only be rewritten, not added, removed or retyped")
    try:
        old, new = (git(repo, "cat-file", "blob", blob).decode()
                    for blob in (change.old_blob, change.new_blob))
    except UnicodeDecodeError:
        raise Refused(f"{change.path}: not text") from None
    try:
        return (compare_preamble if change.path == PREAMBLE else compare_rust)(old, new)
    except Refused as error:
        raise Refused(f"{change.path}: {error}") from None


def check_patch(repo, patch):
    """Refuses a patch that changes more than wording at `repo`'s HEAD. Returns the
    changes and the characters of wording it adds (less than zero when it removes)."""
    with tempfile.TemporaryDirectory(prefix="wording-guard-") as scratch:
        env = {"GIT_INDEX_FILE": str(Path(scratch) / "index")}
        git(repo, "read-tree", "HEAD", env=env)
        try:
            git(repo, "apply", "--cached", "--whitespace=nowarn", str(Path(patch).resolve()), env=env)
        except Refused as error:
            raise Refused(f"the patch does not apply to HEAD ({error})") from None
        found = changes(repo, env=env)
    if not found:
        raise Refused("the patch changes nothing")
    return found, sum(check_change(repo, change) for change in found)
