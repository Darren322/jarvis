# 04: Drag, bin, tick, and open Done

Status: ready-for-human (live on the 8 GB Pi since 2026-12-29 19:39, `f0682ed`; Darren tries it with his finger)
Stories: US1, US3
Blocked by: None (built against the messages in 03, joined after it)
Assignee: Claude (Opus agent)
Owns: `ui/**` except `ui/src/orb/**` and `ui/tests/orb/**`
Traces to: W3, "After Darren used it on the Pi", D11 (resources)

Darren on the real screen, 2026-12-29: "cant drag the cards using the finger so means cant drag to trash bin or smth and the cant open the "done" section? trya to tap the checkbox doesnt work." It should feel like `notes/orb-face-prototype/index.html` (`src/board.js`, `src/fx.js`), which he likes.

**What to build:** the board under a finger: carry a card to another column, to Done or to the bin, tick checks, and look into Done and the bin.

- **Messages:** exactly those of [03](03-keep-moves-and-ticks.md). The UI holds no rules: it shows the move at once, and Jarvis's answer decides. `board_refused` sends the card back to its place and shows the reason for some seconds. No answer within 3 seconds also sends it back.
- **Drag against scroll:** a column still scrolls with one finger. On the Pi a finger arrives as a mouse (`finger.ts`, `ScrollArea.tsx`). A finger that rests a moment on a card, or goes sideways, picks the card up; one that goes up or down at once scrolls. The card shows that it is held. Near the top or bottom of a column it scrolls while the card is carried.
- **Places to drop:** the three columns, Done and the bin, each large enough for a finger, and each shows when the card is over it. Dropped anywhere else the card goes back.
- **The bin:** in the board's foot beside Done, with its count. A binned card can be undone for 9 seconds by a button of finger size. The bin opens as Done does, and a card can be carried out of both.
- **Done and the bin** open by a tap as a list over the columns, with a way back; their cards open too.
- **Ticking:** a tap on a check's whole row, at least 44 px high, ticks or unticks it.
- **An update keeps the place:** a new `show_board` while the board shows keeps the opened card, the opened list and how far each column was scrolled.
- **Keys:** everything also works with a keyboard, as in the prototype (Space picks up, arrows move, Space drops, Escape puts back).
- Reduced motion has no flying. Texts are React text, never markup. Use of the board keeps it open (`panel_touched`), also while a card is held.

## Acceptance criteria
- [x] The messages of 03 parse and are sent exactly, and every limit is tested at its edge.
- [x] Drag, tap and scroll are told apart by tests that use mouse events as the Pi sends them.
- [x] Refused, no answer, closed or updated while a card is held: the card is never lost or shown twice.
- [x] Undo puts a binned card back where it was.
- [x] Screenshots at 800 x 480 (and with timers beside it): a held card over a column, over Done and over the bin, Undo, a refusal, Done open, an opened card with ticks.
- [x] With 80 done cards the board stays light: nothing animates while nobody touches it.
- [ ] Darren has dragged, binned, ticked and opened Done on the real screen.

## Comments

2026-12-29, built by an Opus agent, reviewed and joined by the coordinator. `scripts/verify.sh` passes (1181 `jarvis` unit tests, 921 UI tests). The coordinator also ran the real program with the built UI in Chrome at 800 x 480, mouse events, a temporary database and the real tickets: two quick moves, bin and Undo (also for a done ticket with open checks), a refusal, a tick, and a restart after which the moves and the tick were still there. Live since the same evening; a picture of the real screen shows it.

- Times: 300 ms rest picks a card up, 3 s without an answer sends it back, 9 s for Undo, 6 s for a refusal's reason.
- Left out from the prototype: flicking a card, its tilt, and the crumpled paper.
- Known: a card moved back to its file's column jumps to its place in the file order once Jarvis answers; an answer that crosses a close could open the board again (rare); the refusal covers the lower cards for its 6 seconds.
