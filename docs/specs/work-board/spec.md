# The work board

Status: parked
Resume here: the clickable prototype is done (2026-12-29, `notes/work-board-prototype/index.html` on the Mac, made-up cards). Next: Darren tries it, then the grilling, then ticket files. UI work goes to an Opus agent.

**Nothing below is settled:** every row is a recommendation.

## Problem Statement

Darren (2026-12-29): "it will be nice for ui features as well [...] Like i cld see PRs from jarvis to improve itself etc, tickets/tasks (jira like kanban style), being able to interact and drag components".

Two other specs hold a part of it: tapping Panels (panel-touch) and changes that Jarvis proposes to itself (self-change). A board, pull requests and dragging were in none.

## User Stories

1. As Darren, I want to see all tasks on a board, by state, so I know what is going on without opening files.
2. As Darren, I want to see the changes Jarvis proposes to itself, with what changed and whether the checks passed, and say yes or no.
3. As Darren, I want to drag things on the screen: a task to another column, and the Panels to where I like them.

## Proposed decisions

| ID | Recommendation |
| --- | --- |
| W1 | **The board shows what is already written down.** Every ticket file has a `Status:` line, so the columns fill themselves: To do, In progress, Waiting for you, Done. No second list that can disagree with it. |
| W2 | **Settled (Darren, 2026-12-29): it is for Jarvis's small screen.** The browser on the Mac can show the full one later. At 800 x 480 there is room for about three columns with large cards, or one column at a time. A ticket's text and a code change are for the big screen. Both are the same UI. |
| W3 | **Dragging a card is a request, not the change itself.** The UI says which card went where, Jarvis checks it and answers with the new board (panel-touch Q1). To Done is refused while acceptance criteria are open. |
| W4 | **A proposed change is a card in "Waiting for you":** what it does in one sentence, the files, the checks, the scores before and after (self-change L1). Yes asks for one more step, such as a PIN, because the screen stands in a room where others can tap it. |
| W5 | **Where the changes come from:** GitHub pull requests, read without a login, because the repo is public. Merging needs a token that can write to the repo: that is a separate decision, and the first version only opens the pull request on the Mac. |
| W6 | **Moving Panels around** comes last. One Panel shows at a time today, so there is nothing to arrange until two can show side by side. |
| W7 | **The Pi has no copy of `docs/` that is up to date** unless it is deployed. The board reads the checkout on the Pi first, and says how old it is. |

## Proposed tickets

| | Ticket | Needs |
| --- | --- | --- |
| A | A clickable prototype with made-up cards | Nothing |
| B | Read the ticket files into a board, show it, open a card | The grilling |
| C | Drag a card, checked and written by Jarvis | B, panel-touch A |
| D | Pull requests as cards, with their checks | B |
| E | Yes or no on a change | D, self-change |
| F | Two Panels side by side, and moving them | panel-touch |

## Needs from Darren

- What he wants to do with a card besides moving it.
- **Three columns or one?** In the prototype `#columns` shows three states at once and `#swipe` shows one large list under four tabs. The builder prefers one column: beside running timers the Panel is 432 px wide, and three columns then drop to 14 px titles that are cut.
- Does the board close by itself after 30 seconds and on a tap outside, as the stats do? A drag that misses ends outside.
- Does Done belong on the small screen?
- Does the order inside a column mean anything? The ticket files hold none.
- Where does a proposed change go after No?

## The character

- Darren, 2026-12-29, after the first prototype: "i just want more personality in the ui uk? cute mascot etc. throw in some creative interactions like in the iron man movie". Two were built to compare: the Orb with a face, and a small helper robot.
- **Chosen (Darren, 2026-12-29: "i think A looks cute haha"): the Orb is the mascot.** Eyes and a mouth of light, moods, and it looks at what is touched. An early copy is in `notes/orb-face-prototype/` on the Mac; the robot is kept in `notes/robot-prototype/`.
- The Orb is on the screen all the time, so its face does not have to wait for the board. It gets its own tickets, after the prototype is finished and measured on the Pi.

## What the prototype showed

- Rules made up for it, to confirm: Yes is off while a check fails. A proposed change leaves its column only with an answer. Darren can tick only his own checks. No can be undone, Yes cannot.
- On a proposed change the wording and the files start below the fold at 800 x 480. Beside timers the checks do too, so Yes can be tapped without seeing them.
- Two Panels side by side are readable: a small one under the Orb and a large one beside it.
- Checked in headless Chrome with mouse, touch and keys (123 checks). Not on the real screen, with a real finger, or for speed on the Pi.
