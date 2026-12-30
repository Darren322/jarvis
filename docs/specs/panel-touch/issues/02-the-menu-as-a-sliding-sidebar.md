# 02: The menu as a sliding sidebar

Status: ready-for-human (live since 2026-12-30, `6f28f89`; Darren tries it with a finger)
Assignee: Claude (an Opus agent for `ui/`)
Blocked by: 01

Owns: `ui/`

## What to build

Darren, 2026-12-30: "the tabs are not aligend at the bottom left of the ui home", then "how about u make it a sliding sidebar ?". With six Panels the block of buttons crowds the home screen, and each new page (Alerts and the code map come next) makes it worse.

- At rest only a slim handle shows at the left edge, half way down, with and without a Panel. The Orb has the home screen to itself.
- A tap on the handle, or a finger drawn right from the left edge, slides the sidebar in over what is there. It follows the finger, and on release goes on to the nearer end, or the way it was thrown.
- The sidebar is as high as the window: one column, Home first and then the Panels, the open one marked. Home shows always, and is the marked one with no Panel. More entries than fit scroll.
- A tap on an entry opens it (`open_panel`, or `panel_closed` for Home) and the sidebar slides out when Jarvis has answered. The wire does not change.
- A tap beside it, a finger drawn left, Escape, or 10 seconds without a touch closes it. That tap does nothing else: it neither starts the microphone nor closes the Panel.

Choices, easy to change:

- The Panel keeps its place and size. The column under the corner Orb stays empty.
- The wake word's button stays in its corner, above the sidebar, as it says whether the microphone listens.
- No dimming animation of the Orb behind it: one flat layer, as the Pi draws the Orb all the time.

## Acceptance criteria

- [x] The handle takes a finger of 48 px, and is clear of the wake word's button, the Panel and the face of the full-size Orb.
- [x] A tap and a draw from the edge both open it; a draw that goes back closes it. Only one finger counts.
- [x] No tap meant for the sidebar is also a Tap on the Orb or a tap outside the Panel, nor is the second of a quick double tap on an entry.
- [x] Two quick taps on different entries end on the last one.
- [x] While Jarvis is away the entries are off, and the sidebar still opens and closes.
- [x] Closed, its entries cannot be reached by key or by a screen reader; open, the focus goes in, and back to the handle after.
- [x] Only `transform` and `opacity` move, and nothing moves at rest. With reduced motion it appears at once.
- [x] Drawing the week ring, the month and a scrolling list works as before.
- [x] Beside running timers, with the longest names, and at 800 x 480 everything is readable.
- [x] `npm run typecheck`, `lint`, `test` and `build` pass.
- [ ] Darren uses it on the Pi.

## Comments

- 2026-12-30: built and reviewed. 1,549 UI tests pass, and 55 checks in a real Chrome compared the exact messages sent. The sidebar stays 0.4 s after a choice and takes taps for 0.4 s more while it leaves, so a double tap reaches nothing underneath. Home also drops a Panel that is still being read. While it is open, a tap on a timer only closes it. Eight entries fit without scrolling.
- Live 2026-12-30. Going back needs `~/jarvis-2a809de.bak` and `~/jarvis-ui-dist-2a809de.bak`; the schema did not change (13). Only the real screen can show that the slide is smooth and the edge is felt.
