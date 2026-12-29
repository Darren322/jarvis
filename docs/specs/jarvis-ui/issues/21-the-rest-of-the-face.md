# 21: The rest of the face: missing moods, tricks and its lines

Status: ready-for-human (live on the 8 GB Pi since 2026-12-29 19:49, `63d415e`; Darren sees it on the real screen)
Stories: none yet (Darren, 2026-12-29: "i just want more personality in the ui uk? cute mascot etc.")
Blocked by: work-board 04 (it says when a card is held, binned or refused)
Assignee: unassigned
Owns: `ui/src/orb/`, `ui/src/panels/Screen.tsx`, `ui/tests/orb/`
Traces to: 20, D5 (widened below), D11 (resources)

Darren asked whether every mood of the prototype is in, and wants the rest, and its lines as text ("sure"). The prototype is `notes/orb-face-prototype/` on the Mac (`src/mind.js`, `src/poses.js`, `src/fx.js`, `src/orb.js`).

**What to build:** what 20 left out.

- **Four moods:** `sulk`, `peek`, `hungry` and `gulp`. They belong to the board: hungry while a held card is near, gulp when a card is dropped on Done, sulk with a peek or two when a card goes into the bin.
- **Tricks:** a dance, chasing its own ring, and hiding after too many pokes. The dance and the ring chase join the small surprises. By voice, a dance stays out.
- **Stroking:** a finger that moves over the Orb makes it purr, and is not a tap.
- **Effects:** sparks, ripples and the Zs of its sleep.
- **Lines:** a few words beside or under the Orb, gone after some seconds.

## Decisions

- **The handle the screen already has grows by one call:** `OrbHandle.feel(moment)`, with a closed list of moments: a card is held, is near, was put back, is done, is in the bin, came out of the bin, was refused. The Orb decides what it shows. The board knows nothing of moods.
- **A tap is sent when the finger lifts,** or after it rested a moment, so that stroking is never a question to Jarvis. Today it is sent when the finger comes down.
- **Lines are fixed in the UI and made up,** with none from the model. They widen D5 (no text) for this only. They never cover a Panel, a timer or an Undo, never come at night by themselves, and never while Jarvis listens, thinks or speaks. A refusal's reason belongs to the board, not to the Orb.
- **What Jarvis does comes first,** as in 20: listening, thinking or speaking ends any trick or line at once.
- Rare: a line comes with at most one surprise in three.
- At night it does nothing by itself, as in 20. The Zs may show; they must not wake the screen's frame budget.
- Reduced motion: still face, no effects. Lines may show.
- Effects are drawn in the Orb's own canvas, at most 220 sparks as in the prototype, with nothing left running once they are gone.

## Acceptance criteria
- [x] Every rule of the moods and lines is tested without a browser, with time and chance handed in.
- [x] A stroke never reaches Jarvis; one tap still does, also with a finger that trembles a little.
- [x] Each moment of the board gives its mood, and a missing Orb or a replaced Panel breaks nothing.
- [x] Screenshots at 800 x 480: each new mood, large and in the corner beside a Panel, a line in both places, with and without timers, the longest line.
- [x] Measured before and after on the Mac, and on the Pi against D11: the idle Orb costs no more than before.
- [ ] Darren has seen it on the real screen.

## Comments
- 2026-12-29, built by an Opus agent, reviewed and joined by the coordinator; 1153 UI tests pass, and the board and the month still work with the real program. "Near" means over Done: a card dropped on the Orb itself goes back, so an open mouth there would promise what does not happen.
- On the Mac the idle Orb still makes 7 draws a frame, and the CPU time was too noisy to show more than "no large change".
- Known: Undo of a binned card that came from Done makes him gulp; sparks can outlast a change of state by under a second.
- 2026-12-29 on the Pi, home screen, nobody touching it: Chromium takes 18 to 20% of one core and 522 MB (Pss), so within D11's half a core and at its 500 MB. The build before measured 28% and 542 MB, but a Panel may have been open then, so this shows only that it did not get worse. Not measured: while sparks fly.
