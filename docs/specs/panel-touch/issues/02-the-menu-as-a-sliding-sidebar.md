# 02: The menu as a sliding sidebar

Status: ready-for-agent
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

- [ ] The handle takes a finger of 48 px, and is clear of the wake word's button, the Panel and the face of the full-size Orb.
- [ ] A tap and a draw from the edge both open it; a draw that goes back closes it. Only one finger counts.
- [ ] No tap meant for the sidebar is also a Tap on the Orb or a tap outside the Panel, nor is the second of a quick double tap on an entry.
- [ ] Two quick taps on different entries end on the last one.
- [ ] While Jarvis is away the entries are off, and the sidebar still opens and closes.
- [ ] Closed, its entries cannot be reached by key or by a screen reader; open, the focus goes in, and back to the handle after.
- [ ] Only `transform` and `opacity` move, and nothing moves at rest. With reduced motion it appears at once.
- [ ] Drawing the week ring, the month and a scrolling list works as before.
- [ ] Beside running timers, with the longest names, and at 800 x 480 everything is readable.
- [ ] `npm run typecheck`, `lint`, `test` and `build` pass.
- [ ] Darren uses it on the Pi.

## Comments
