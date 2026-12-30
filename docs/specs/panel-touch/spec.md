# Touching the Panels

Status: active
Resume here: 01 (a menu on the screen, asked for by Darren on 2026-12-29) is live (`bbcfcb1`). [02](issues/02-the-menu-as-a-sliding-sidebar.md) (the menu as a sliding sidebar, asked for on 2026-12-30) is live (`6f28f89`). The rest still needs a grilling. UI work goes to an Opus agent.

Draft written 2026-12-28 at Darren's request to plan the whole roadmap. **Nothing below is settled,** apart from ticket [01](issues/01-a-menu-on-the-screen.md): every row is a recommendation for the grilling, and the ticket table is only a proposed split.

## Problem Statement

Roadmap step 10. Darren (2026-11-21): "able to interact with panels, cameras etc? in the future adding calendar and many more". Today a tap can wake the Orb, close a Panel, and set, reject or cancel a timer. The stats, camera and built Panels only display.

## User Stories

1. As Darren, I want to tap a part of a Panel and have Jarvis act on that part.
2. As Darren, I want to ask about what I just tapped, such as "what's this?".

## Proposed decisions

| ID | Recommendation |
| --- | --- |
| Q1 | **A tap names a part, never an action.** The UI sends which part was tapped and Jarvis decides what it means (jarvis-ui D2, visual-jarvis D7). |
| Q2 | **No model run for a plain tap.** Ticking a list item or opening an event is handled in code, so it is instant. |
| Q3 | **Anything that writes or acts outside Jarvis asks first,** as timers do. |
| Q4 | **"What's this?"** uses the last tapped part, sent as a note with the prompt (self-knowledge Q2). |

## Proposed tickets

| | Ticket | Needs |
| --- | --- | --- |
| A | Part ids in the protocol and one typed tap event | Grilling |
| B | Built Panels: tick a list item | A |
| C | Calendar Panel: tap an event for its details | A, calendar D |
| D | "What's this?" | A, self-knowledge C |

## Needs from Darren

Five taps he would make: which Panel, which part, what happens.
