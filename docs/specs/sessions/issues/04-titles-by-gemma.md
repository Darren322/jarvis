# 04: Titles by Gemma

Status: in-progress
Assignee: Claude (Sonnet agent; the part without a screen, beside 02)
Stories: US2
Blocked by: 02 (not beside 05: both change the schema)
Traces to: C6

**What to build:** while idle, Gemma gives each ended conversation a title of at most six words.

## Rules
- One short run for each, after the noting of facts, dropped when he speaks. It reads his words and not the answers.
- The title is untrusted text: one line, at most 60 characters, or his first sentence stays.
- Kept in a new column of `sessions`. A run that fails is tried at most three times.
- The conversations there are when this goes live get one too, newest first, so it takes a few idle hours.

## Acceptance criteria
- [ ] Limits at their boundaries, a refused title, a dropped run, and the migration with realistic rows.
- [ ] Ten made-up conversations titled by the real Gemma, listed in this ticket.
- [ ] The database is backed up before it goes live.

## Comments
