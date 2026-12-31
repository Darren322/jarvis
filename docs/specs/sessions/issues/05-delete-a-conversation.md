# 05: Delete a conversation

Status: ready-for-human (live since 2026-12-31 16:34, `01f6793`, schema 15; Darren tries it)
Assignee: Claude (the part without a screen beside 02, then the bin)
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

- 2026-12-31: the storage side is joined (`bffb5b9`).
- On the Pi, on a copy of the live database (2.4 MB, 521 turns): the migration to schema 15 kept every row and the program was ready after 0.12 s. A start that erased a conversation of 52 turns was ready after 0.18 s, against 0.16 s for a plain start. `integrity_check` was ok and nothing of it was left in `turns` or `sessions`. One run each.
- The words stay in the nightly backups, in hand-made `.bak` files, and in a timer label or an alert that repeats them.
- 2026-12-31: the bin and the undo are built, not yet tried on the Pi. One task marks, restores and erases, one tap at a time. The undo ends when the page closes, when something else takes its place on the screen, or at the next delete.
- 2026-12-31: at a second delete the first is erased before the second is marked, since the erase takes every marked one. When that erase fails, the first stays hidden and goes with the next erase or start.
- 2026-12-31: when the page has closed, the taps that wait are handled before the erase, so an "Undo" tapped just before still counts.
- 2026-12-31: for the one going on, the next conversation is opened first. When that fails he stays in the old one, and the page says that it could not be saved.
- 2026-12-31: "forget that" looks up again what the last listing named, so it no longer points at a memory of a deleted conversation.
- To measure on the Pi: how long the erase takes on a copy of the real database. A second delete waits for it, and so does the first sentence after "delete one, then Continue another": the page closes, the erase starts, and recall and archiving wait behind it.
- 2026-12-31, on the Pi with real taps: the undo put it back; a second delete erased the first; closing the page erased the last, and its words were gone from the file after 0.05 s (a small made-up database). Deleting the present one started a new conversation, and the next turn landed there.
- "Close the screen" went to Gemma, who said that it was closed and did not close it. "Close it" works.
