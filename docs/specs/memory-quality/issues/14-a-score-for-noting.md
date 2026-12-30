# 14: A score for what he notes

Status: ready-for-agent
Blocked by: 12
Traces to: D20, D23; R1 to R4

**What to build:** a command that runs the noting on made-up conversations and counts the facts that should have been noted and were, and those that were noted and should not have been.

## Rules
- Made-up names and lives only: the repo is public. At least 40 conversations, half with nothing to note.
- The production path: the same prompt, checks and limits as `FactNoter`. It opens no real database.
- The model is an address and a name, so another model can be scored with the same list. Sending the made-up list to OpenRouter needs no new yes; anything of his does.

## Acceptance criteria
- [ ] Gemma's score on the 16 GB Pi, before and after 12, is in this ticket.
- [ ] The same list gives the same score twice.

## Comments
