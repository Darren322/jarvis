# 03: Keep moves, ticks and the bin

Status: in-review (built and joined 2026-12-29; it reaches Jarvis with the next deploy)
Stories: US1, US3
Blocked by: None (01 and 02 are live)
Assignee: Claude (Sonnet agent)
Owns: `crates/orb-protocol/**`, `src/**`, `tests/**`, `docs/specs/work-board/issues/03-*` excepted (coordinator)
Traces to: W1, W3, "After Darren used it on the Pi"

**What to build:** Jarvis answers a card that is moved, binned or ticked on the screen: it checks the request, keeps it in SQLite, and sends the new board. The ticket files are never written.

## The messages (04 builds the other side from the same text)

Every card gets an `id`, and `done` becomes a column like the others, beside a new `bin`:

```text
{"type":"show_board","as_of":"Files of 29 December","todo":{"total":1,"cards":[{"id":"panel-touch","area":"Planned","title":"Touching the Panels","note":"Not planned in detail yet","checks":[],"met":0,"total":0}]},"doing":{"total":0,"cards":[]},"waiting":{"total":0,"cards":[]},"done":{"total":1,"cards":[{"id":"work-board/01-read-and-send-the-board","area":"The work board 01","title":"Read the ticket files and send the board","goal":"a board.","checks":[{"number":2,"text":"It opens","met":true}],"met":1,"total":1}]},"bin":{"total":0,"cards":[]}}
{"type":"board_refused","card":"work-board/02-the-board-on-the-screen","reason":"Not done yet. 2 checks are still open."}
{"type":"move_card","card":"work-board/02-the-board-on-the-screen","to":"doing"}
{"type":"tick_check","card":"work-board/02-the-board-on-the-screen","number":3,"met":true}
```

- `id`: `<epic>/<file name without .md>`, or `<epic>` for a planned spec. 1 to 120 characters, only ASCII letters, digits, `-`, `_`, `.` and at most one `/`. A file whose id does not fit is left out with the one warning files get today.
- `number`: the check's place in its file, from 1. The checks are sent sorted, open ones first, so the place in the list is not it.
- `to`: `todo`, `doing`, `waiting`, `done` or `bin`. `met` in `tick_check` is what Darren wants it to be, so sending it twice does no harm.
- `todo`, `doing`, `waiting` and `bin` hold at most 12 cards, `done` at most 100. `total` counts all.
- A `show_board` while the board shows is an update of it. Every accepted change is answered with one, every refused one with `board_refused` (`reason` at most 120 characters, a whole sentence).
- Undo is a `move_card` back to where the card was. There is no message of its own.

## Rules

- **A move holds only as long as the ticket file still says what it said when the card was moved.** When its status changes (a deploy brings a new one), the file wins and the row goes. The same for a tick: it is kept by the check's text, and goes when the file has caught up or no longer has that check. So the tables hold only what the Mac has not taken over yet.
- A move back to where the file puts the card deletes the row.
- To Done is refused while checks are open, counting Darren's own ticks: "Not done yet. 1 check is still open."
- A card or a check that is not there: "That card is no longer there." Without the archive or when saving fails: "I cannot save that right now." and one warning with the cause.
- A binned card is only in `bin`, and can be moved back out.
- `wontfix` tickets stay off the board, as before.
- An answer never opens the board again: when it was closed or another Panel shows by then, the change is kept and nothing is sent.
- Changes are handled one after the other and none replaces another (unlike menu taps). A full queue drops the newest, and the UI puts that card back by itself.
- Everything from the screen is untrusted: it can only name a card and a place.

## Hints

- Schema version 10, following "Changing the schema" in `AGENTS.md`; its own `src/storage/board/` with its own types.
- `show_board` is called from the REPL and from the menu with a directory. Both need the kept changes too.
- `BoardPanel` holds all columns; the widest-line constants and their tests change with it.
- `FromOrb` is `Copy` today and cannot stay so with a card's id in it.

## Acceptance criteria
- [x] The four examples above decode and encode exactly; every limit is tested at its edge.
- [x] A database of version 9 with real-looking rows opens as version 10 with all of them.
- [x] Moves, ticks and binned cards are on the board again after a restart.
- [x] A changed ticket file wins over an older move and an older tick, and their rows are gone.
- [x] To Done with an open check, an unknown card, an unknown check and a missing archive are each refused in words, and nothing is stored.
- [x] A change that comes after the board was closed is stored and opens nothing.
- [x] No ticket file is ever written.

## Comments
