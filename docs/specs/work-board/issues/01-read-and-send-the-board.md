# 01: Read the ticket files and send the board

Status: done, but for one measurement: the time to read the files on the Pi (Darren, 2026-12-29: "the ui works well")
Stories: US1
Blocked by: calendar 07 (same protocol and Panel files)
Assignee: Claude (Sonnet agent)
Owns: `crates/orb-protocol/`, `src/features/board/` (new), `src/features/panel/`, `src/features/control/`, `src/config/`, `src/app.rs`, `src/interfaces/cli/repl/`, and the tests that mirror them
Traces to: B1, B4 to B7, W1, W7, panel-touch Q1

**What to build:** "show the board" reads the ticket files on the Pi and puts them on the screen as a board, without the model.

## The message

`{"type":"show_board","as_of":"Files of 29 December","todo":{"total":4,"cards":[...]},"doing":{"total":1,"cards":[...]},"waiting":{"total":4,"cards":[...]},"done":70}`

A card: `{"area":"Google Calendar 04","title":"The Calendar Panel","note":"Darren sees it on the real screen, after the deploy","goal":"a Panel made for events.","checks":[{"text":"It opens over the camera","met":true}],"met":5,"total":6}`

| Field | Content | Limit |
| --- | --- | --- |
| `as_of` | The day the newest file changed on this Pi, worded by Rust | 40 characters |
| `todo`, `doing`, `waiting` | `total` counts every card of the column, `cards` holds the first ones | 12 cards each; never more cards than `total` |
| `done` | How many are done | |
| `area` | The epic's title and the ticket's number; for a planned spec the word "Planned" | 40 characters |
| `title` | The ticket's title without its number, or the spec's | 90 characters |
| `note` | What stands in brackets after the status, if anything; absent otherwise. "Not planned in detail yet" for a planned spec | 160 characters |
| `goal` | The first paragraph of "What to build", or of the spec's Problem Statement; absent when there is none | 400 characters |
| `checks` | The acceptance criteria, open ones first | 12 of 160 characters |
| `met`, `total` | How many criteria are ticked, and how many there are, also those not sent | `met` at most `total`, `total` at least the checks sent |

Every text is one line of plain words: Markdown marks (backticks, stars, link targets) are taken out. A longer text is cut with an ellipsis. The type holds every limit by construction and checks them when decoding, as `CalendarPanel` does.

## Decisions
- The files are `<dir>/<epic>/spec.md` and `<dir>/<epic>/issues/*.md`. `JARVIS_BOARD_DIR` names the directory; the default is `docs/specs`. It is read each time the board opens, in `spawn_blocking`.
- Order in a column: by epic, then by number. Planned specs come after the tickets.
- A ticket file without a known `Status:` is left out, with one printed warning that names the file. A test reads this repo's own `docs/specs` and fails when a ticket cannot be read.
- With no directory or no ticket in it, nothing opens and Jarvis says it cannot find the board's files.
- It never opens by name, as with the calendar: without its cards there is nothing to show. It has the stats' time limit, started again by a touch.
- "What's on the screen?" answers "the work board". The list of abilities names it, within its 8 rows.

## Acceptance criteria
- [x] Every limit is tested at its last accepted and first rejected value.
- [x] Every `Status:` in B4 lands in its column, and a parked spec without tickets is a card in To do.
- [x] "Show the board", "bring up the board" and their variants open it with no model call, and Gemma's instructions and tools do not change.
- [x] It replaces any other Panel, each of those replaces it, and it closes by voice.
- [x] The repo's own ticket files can all be read.
- [x] `scripts/verify.sh` passes.
- [ ] On the Pi: it opens by voice, and the time it takes to read the files is measured.

## Comments

**2026-12-29.** Built and joined to `dev`, uncommitted. Today's board: 2 to do, 5 in progress, 4 for you, 70 done, 10,789 bytes. The widest message the limits allow is 577,776 bytes; whether that fits the 1 s write timeout is unproven on the Pi. The agent moved each limit by one in both directions, and a test failed each time. Claude added `claimed` and `resolved`, which the tracker allows for a map's tickets. It must not go live without 02: the screen cannot draw it yet. "Hey Jarvis, show the board" still goes to the model, as "Hey Jarvis, show the stats" does. `scripts/verify.sh` passes in the main checkout (1049 unit tests). While the board is open, the next prompt says so ("On your screen now: the work board"), as with every Panel, so the model check on the Pi covers a question asked over it.
