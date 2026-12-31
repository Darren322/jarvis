# 14: A score for what he notes

Status: done (2026-12-31; a tool, nothing to install)
Blocked by: 12
Traces to: D20, D23; R1 to R4

**What to build:** a command that runs the noting on made-up conversations and counts the facts that should have been noted and were, and those that were noted and should not have been.

## Rules
- Made-up names and lives only: the repo is public. At least 40 conversations, half with nothing to note.
- The production path: the same prompt, checks and limits as `FactNoter`. It opens no real database.
- The model is an address and a name, so another model can be scored with the same list. Sending the made-up list to OpenRouter needs no new yes; anything of his does.

## Acceptance criteria
- [x] Gemma's score on the 16 GB Pi, before and after 12, is in this ticket.
- [x] The same list gives the same score twice.

## Comments

- 2026-12-31: `scripts/model-check/note_check.py` with `notes.json`: 44 made-up conversations, 22 with a fact. The program itself does the noting, in its idle time, on a temporary database. A run takes about half a minute.

| Gemma on the 16 GB Pi | Facts noted, of 22 | Too many |
| --- | --- | --- |
| Before 12 (`a1cc55a`) | 20 | 4 |
| After 12 (`8a33302`), twice, the same facts both times | 20 | 1 |

- Missed both before and after: "Anything spicy makes me ill", and that Noor lives in Oslo ("My best friend Noor lives in Oslo." gives only that the friend is called Noor). Too many: "The user might take up climbing." (R4).
- The list and the filter of 12 have the same author, so the score flatters 12. Sentences Darren heard go wrong are what it needs next.
- For 15: Jarvis talks only to addresses on the home network, so a cloud model needs a relay there or the client of 15.
