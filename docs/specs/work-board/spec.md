# The work board

Status: parked
Resume here: Darren asked for it on 2026-12-29. A clickable prototype comes first, then the grilling, then ticket files. UI work goes to an Opus agent.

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
| W2 | **The 5-inch screen gets the short view, the browser on the Mac the full one.** At 800 x 480 there is room for about three columns with large cards, or one column at a time. A ticket's text and a code change are for the big screen. Both are the same UI. |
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

- Whether the board is mostly for the small screen, for the browser, or for both.
- What he wants to do with a card besides moving it.
