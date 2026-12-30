# 01: A menu on the screen

Status: done (live since 2026-12-29, `bbcfcb1`; the sidebar of 02 replaced this menu, and is what Darren tries)
Assignee: Claude (the coordinator for Rust, an Opus agent for `ui/`)
Blocked by: work-board 02, calendar 07

Owns: `crates/orb-protocol/`, `src/features/`, `src/interfaces/`, `src/tools/calendar/`, `src/app.rs` and their tests (Rust half); `ui/` (screen half)

## What to build

Darren, 2026-12-29: "i want to see [the prototype] version on jarvis? where i can navigate to calendar, kanban board, cpu stats and many ohter things". Until now a Panel opens only by voice.

- With no Panel, the screen has four buttons: Board, Calendar, Stats, Camera. They look like the two in the bottom corners of `notes/orb-face-prototype/`.
- While a Panel shows, a menu stands under the small Orb: Home and the same four, with the open one marked.
- A tap opens the Panel at once, without the model and without a word said.

The wire, from the screen to Jarvis: `{"type":"open_panel","panel":"board"}`, where `panel` is `stats`, `camera`, `calendar` or `board`. Home sends the `panel_closed` there is. Jarvis answers with the messages there are (`show_panel`, `show_calendar`, `show_board`).

Choices, easy to change:

- Calendar opens on the coming seven days, as the ring.
- When a Panel cannot open (no internet for the calendar, no ticket files), Jarvis says so through the lines it already says by itself while idle.
- Stats, the camera and the others close by themselves as before.
- Moving, throwing and pulling cards apart, as in the prototype, is not in this ticket: work-board B2 is look and open only.

## Acceptance criteria

- [x] A tap on each of the four opens its Panel, from the home screen and from another Panel. No model call, no speech.
- [x] Home closes the Panel, and the Orb is full size again.
- [x] A tap on a button is never also a Tap on the Orb (which starts listening) or a tap outside the Panel (which closes it).
- [x] The two halves agree on the message, and both refuse any other panel name or an extra field.
- [x] Two quick taps on different buttons end on the last one.
- [x] A Panel that cannot open is said, once, and the screen stays usable.
- [x] Every button is at least 48 px high, reachable by key, and readable at 800 x 480, also beside running timers.
- [x] `scripts/verify.sh` passes.
- [ ] Darren moves between all four on the Pi.

## Comments

- 2026-12-29: the Rust half is in the working tree: `open_panel`, `features/control/menu.rs`, and the calendar's seven days from the menu. 1,145 unit tests pass and clippy is clean. A later tap, or Home, drops a calendar that is still being read.
- 2026-12-29: the screen half is built and reviewed (`ui/src/panels/Menu.tsx`, `menu.css`). 774 UI tests pass, and a run in a real Chrome with mouse, touch and keys sent exactly one message per tap. On Home, the empty column above Stats no longer starts the microphone, so that the second tap of a double tap on Home does nothing.
