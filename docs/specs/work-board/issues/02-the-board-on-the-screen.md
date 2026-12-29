# 02: The board on the screen

Status: done, but for one measurement: CPU and memory with the board open (Darren, 2026-12-29: "the ui works well")
Stories: US1
Blocked by: calendar 07 (same `ui/` files)
Assignee: Claude (Opus agent)
Owns: `ui/`
Traces to: B2, B3, B5, B7, jarvis-ui D2, D5, D8, D11

**What to build:** the board of the Orb prototype (`notes/orb-face-prototype/` on the Mac) as a Panel, fed by the message of 01. Three columns with cards, Done as a count, and a card that opens.

## Decisions
- The look is the prototype's: a card has its area, its title and a bar with "2 of 4". Cards in For you stand out.
- A tap on a card opens it over the columns, inside the Panel: area, title, note, goal, and the checks with the open ones first. A button of at least 44 px goes back to the same place in the columns. Escape does the same.
- Each column scrolls by itself. When there are more cards than were sent, the end of the column says how many.
- An empty column says so. `as_of` stands small at the bottom, beside Done.
- Left out until there is something behind them: moving cards, pulling a card apart, Yes and No, and the tabs of the other prototype.
- The Orb looks at the touch, as everywhere.

## Acceptance criteria
- [x] The UI refuses a message over any limit of 01, and its fixture agrees with the Rust one.
- [x] Readable at 800 x 480, with and without timers, also in a wider font: today's real board, empty columns, 12 cards in each, the longest texts, an opened card with 12 checks (screenshots). No text under 14 px.
- [x] A scroll never opens a card, and a finger that starts inside the Panel and ends outside does not close it.
- [x] A touch restarts the 30 seconds.
- [x] `scripts/verify.sh` passes.
- [ ] On the Pi: CPU and memory with the board open, against D11.
- [x] Darren has seen it on the real screen.

## Comments

- 2026-12-29: built, reviewed and joined to `dev`, uncommitted. 750 UI tests pass in the main checkout; the agent's `scripts/verify.sh` passed with the Rust half in place. The ring and the columns now share one finger, one glide and one frame loop (`panels/finger.ts`, `glide.ts`, `loop.ts`), and `sources.test.ts` allows display frames only in `loop.ts`. Card texts are never cut on the board, and a card without checks has no bar. Left: the Pi (a real finger, processor and memory) and Darren.
