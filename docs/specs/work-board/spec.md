# The work board

Status: active
Resume here: Darren settled the first version on 2026-12-29 (see "Settled"). 01 and 02 are live since the same day (`bbcfcb1`). 03 and 04 (drag, bin, tick, open Done) are built and joined since the same day; they go to the Pi with the next deploy, then Darren tries them. Pull requests and Yes or No (D to F) still need a grilling. UI work goes to an Opus agent.

## Settled for the first version (Darren, 2026-12-29)

After trying the prototype he asked to "integrate the new UI with the calendar, and the board", and chose:

| ID | Decision |
| --- | --- |
| B1 | **To do holds tickets and planned specs.** A spec that is parked and has no ticket files is one card, so the board shows the planned work from the first day. |
| B2 | **Look and open only.** Columns scroll, a tap opens a card with its goal and its checks. Nothing is written. |
| B3 | **Three columns side by side:** To do, In progress, For you. Done is a count at the bottom. |

Claude's choices that follow from these, easy to change:

| ID | Choice |
| --- | --- |
| B4 | Columns by `Status:`: `needs-triage` and `ready-for-agent` are To do; `in-progress` and `claimed` are In progress; `ready-for-human`, `needs-info` and `in-review` are For you, because each waits for Darren; `done` and `resolved` are only counted; `wontfix` is left out. |
| B5 | It closes like the stats: by voice, by a tap outside, or 30 seconds after the last touch. |
| B6 | It opens with a phrase ("show the board"), without the model. No new tool, so what Gemma reads does not change. |
| B7 | It reads the ticket files on the Pi, and says of which day they are (W7). They change there only with a deploy. |

**Nothing in the rest of this file is settled:** every row is a recommendation.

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

## Tickets

- 01: [Read the ticket files and send the board](issues/01-read-and-send-the-board.md)
- 02: [The board on the screen](issues/02-the-board-on-the-screen.md)
- 03: [Keep moves, ticks and the bin](issues/03-keep-moves-and-ticks.md)
- 04: [Drag, bin, tick, and open Done](issues/04-drag-bin-tick-and-done.md)

## After Darren used it on the Pi (2026-12-29)

"cant drag the cards using the finger so means cant drag to trash bin or smth and the cant open the "done" section? trya to tap the checkbox doesnt work." So B2 (look and open only) was too little. He wants, as in `notes/orb-face-prototype/`:

- To drag a card with a finger to another column (C) and to the bin, with Undo.
- To open Done and see its cards. Today only a count is sent.
- To tick a check by tapping it.

Settled the same day: moves, ticks and binned cards are kept in Jarvis's database and shown at once, and are carried into the ticket files on the Mac later. The bin hides a card and never deletes a ticket file. Not in the ticket files on the Pi: they are a git checkout, and a change there blocks the next deploy.

Darren asked whether GitHub could carry them. It could, as a later step: the Pi holds no login that may write to GitHub, so it needs a key for this one repository, and the repository is public, so every move would be too.

## Proposed tickets

| | Ticket | Needs |
| --- | --- | --- |
| A | A clickable prototype with made-up cards | Done 2026-12-29 |
| B | Read the ticket files into a board, show it, open a card | Now 01 and 02 |
| C | Drag a card, checked and kept by Jarvis | Now 03 and 04 |
| D | Pull requests as cards, with their checks | B |
| E | Yes or no on a change | D, self-change |
| F | Two Panels side by side, and moving them | panel-touch |

## Needs from Darren

- What he wants to do with a card besides moving it.
- Three columns or one: settled (B3). In the prototype `#columns` shows three states at once and `#swipe` shows one large list under four tabs. The builder prefers one column: beside running timers the Panel is 432 px wide, and three columns then drop to 14 px titles that are cut.
- Whether 30 seconds after the last touch is long enough to read a card (B5).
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
