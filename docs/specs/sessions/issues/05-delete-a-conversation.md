# 05: Delete a conversation

Status: in-progress
Assignee: Claude (Sonnet agent; the part without a screen, beside 02)
Stories: US2
Blocked by: 02 (not beside 04: both change the schema)
Traces to: C8, C9

**What to build:** a bin on an open conversation, with an undo as on the Memory page. The facts learned from it stay.

## Rules
- At the tap the conversation leaves the list, and a memory search no longer finds it. The undo puts both back.
- The undo lasts as long as this opening of the page. When it has passed, and at the next start if Jarvis was stopped before that, its turns and their memories, sources and links are erased in one transaction.
- What else points at a turn (reports, code runs, links from other conversations) is worked out before any code; numbers without words may stay. A fact noted from it stays.
- Its turns are not examined for facts any more from the tap on.
- Deleting the one that is going on ends it, as "New conversation" does (Claude's choice).
- "Forget that" keeps the archived turns, as today: this is about whole conversations only.
- The database is backed up before it goes live.

## Acceptance criteria
- [ ] After the undo has passed, no table and no index holds a word of it, also after a stop in between; the facts are still there.
- [ ] After an undo everything is as before, and a memory search finds it again.
- [ ] A conversation that recalled the deleted one stays whole.
- [ ] The migration, with realistic rows.

## Comments
