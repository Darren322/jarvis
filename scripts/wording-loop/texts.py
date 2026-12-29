"""The texts GEPA may change, and the patch a set of them makes.

A text is named `preamble`, or `FILE:START` for the one string literal in FILE
that 01's guard counts as wording and whose text starts with START. Everything
is read from, and written back to, a private clone at the commit the Pi holds, so
the working tree is neither read nor touched.
"""

import contextlib
import tempfile
from pathlib import Path

import guard

PREAMBLE_NAME = "preamble"
SIMPLE_ESCAPES = (("\\", "\\\\"), ('"', '\\"'), ("\n", "\\n"), ("\t", "\\t"), ("\r", "\\r"))


class Unknown(Exception):
    """A name that fits no text, or more than one."""


def wording_literals(source):
    """The file's tokens, and which of them are literals that may be rewritten."""
    found = guard.tokens(source)
    attributes = guard.attributes(found)
    return found, [at for at, token in enumerate(found) if guard.is_wording(token, attributes[at])]


def literal(old_source, value):
    """`value` as a Rust literal with the quotes of the one it replaces."""
    if old_source.startswith("r"):
        opening = old_source[:old_source.index('"') + 1]
        closing = '"' + opening[1:-1]
        if closing in value:
            raise guard.Refused("the text holds what closes its raw string")
        return opening + value + closing
    for plain, escaped in SIMPLE_ESCAPES:
        value = value.replace(plain, escaped)
    return f'"{value}"'


def tidy(old, written):
    """A writer's output as the new text: no code fence, and the ends of the old one."""
    text = written.strip()
    if text.startswith("```") and text.endswith("```") and "\n" in text:
        text = text.split("\n", 1)[1].rsplit("```", 1)[0].strip()
    return old[:len(old) - len(old.lstrip())] + text + old[len(old.rstrip()):]


class Texts:
    def __init__(self, repo, commit, names, folder):
        """`folder` is an empty scratch folder, the caller's to remove."""
        self.clone = Path(folder) / "clone"
        try:
            guard.git(repo, "clone", "--quiet", "--shared", "--no-checkout",
                      str(Path(repo).resolve()), str(self.clone))
            guard.git(self.clone, "checkout", "--quiet", "--detach", commit)
        except guard.Refused as error:
            raise Unknown(f"this checkout does not have the Pi's commit {commit[:12]} "
                          f"(fetch it first): {error}") from None
        self.seed, self.places = {}, {}
        for name in names:
            path, place, text = self.find(name)
            if (path, place) in self.places.values():
                raise Unknown(f"two names mean the same text: {name}")
            self.places[name], self.seed[name] = (path, place), text

    def read(self, path):
        try:
            return (self.clone / path).read_bytes().decode()
        except (OSError, UnicodeDecodeError):
            raise Unknown(f"{path}: could not read it") from None

    def find(self, name):
        """(file, which wording literal or None, text) for a name."""
        if name == PREAMBLE_NAME:
            return guard.PREAMBLE, None, self.read(guard.PREAMBLE)
        path, _, start = name.partition(":")
        if not start or not path.endswith(".rs") or not path.startswith(guard.RUST_FOLDERS):
            raise Unknown(f"a text is `{PREAMBLE_NAME}`, or FILE:START with a .rs file in "
                          f"{' or '.join(guard.RUST_FOLDERS)}, not: {name}")
        found, wording = wording_literals(self.read(path))
        hits = [number for number, at in enumerate(wording) if found[at].value.startswith(start)]
        if len(hits) != 1:
            raise Unknown(f"{len(hits)} texts of {path} start with {start!r}: name exactly one")
        return path, hits[0], found[wording[hits[0]]].value

    def rewritten(self, path, candidate):
        """The file with the candidate's changed texts in it, or None if none changed."""
        changed = {self.places[name][1]: text for name, text in candidate.items()
                   if self.places[name][0] == path and text != self.seed[name]}
        if not changed:
            return None
        if path == guard.PREAMBLE:
            return changed[None]
        found, wording = wording_literals(self.read(path))
        sources = [token.source for token in found]
        for number, text in changed.items():
            sources[wording[number]] = literal(sources[wording[number]], text)
        return "".join(sources)

    def patch(self, candidate):
        """The candidate as a git patch against the commit; "" for the seed."""
        written = []
        try:
            for path in dict.fromkeys(path for path, _ in self.places.values()):
                content = self.rewritten(path, candidate)
                if content is not None:
                    written.append(path)
                    (self.clone / path).write_bytes(content.encode())
            if not written:
                return ""
            return guard.git(self.clone, "diff", "--no-color", "--no-ext-diff", "--no-textconv",
                             "--src-prefix=a/", "--dst-prefix=b/").decode()
        finally:
            if written:
                guard.git(self.clone, "checkout", "--quiet", "--", *written)

    def check(self, patch):
        """01's guard, on the commit. Returns the characters of wording added."""
        with tempfile.NamedTemporaryFile("w", encoding="utf-8", suffix=".patch") as file:
            with contextlib.suppress(UnicodeEncodeError):
                file.write(patch)
                file.flush()
                return guard.check_patch(self.clone, file.name)[1]
        raise guard.Refused("the text holds a character that cannot be written")
