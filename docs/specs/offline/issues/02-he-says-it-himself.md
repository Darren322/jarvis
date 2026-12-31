# 02: He says it when the internet goes and when it is back

Status: in-progress
Assignee: Claude (Sonnet agent; the voice part. The sign on the screen follows, by an Opus agent)
Stories: US1
Blocked by: 01, speaks-first 01 (both live)
Traces to: O2, N1, N2

**What to build:** one line by himself when the internet has been gone for a minute, and one when it is back.

## Rules
- It goes through `src/features/unasked/`, as an event warning does: never while someone speaks, and at night only on the screen (S4, S7). The Alerts page lists it.
- It goes by what `InternetHandle` proves, never by one failed check. The minute counts from the first failed check.
- N1 names only what is set up and needs the internet. With nothing set up that needs it, nothing is checked and nothing is said.
- "The internet is back, sir." is said only when he said, or showed, that it was gone. A break of under a minute says nothing.
- If it is back before the first line could be said, neither is said.
- A start without internet is told once too, after the same minute.
- A connection that comes and goes must not make him talk all day: at most one pair in ten minutes (Claude's choice, for Darren to confirm).
- No model is involved.

## Acceptance criteria
- [ ] Each rule above has a test at its boundary (59 s and 60 s; the ten minutes), with paused time.
- [ ] A test with nothing set up that needs the internet: no check, no line.
- [ ] The sign on the screen for as long as it lasts (after sessions 05).
- [ ] Tried on the Pi without cutting its real network: a test copy with a check that is made to fail.
- [ ] Darren hears both.

## Comments
