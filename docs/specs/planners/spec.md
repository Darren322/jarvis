# Planners: bigger tasks that end in something written

Status: active
Resume here: written on 2026-12-30. Darren left the details to Claude ("just do whichever fits and more conveient"). 01 can start once web-search 01 and speaks-first 07 are joined, as they change the same files. Before it is switched on he has to agree to the opt-in (P1).

## Problem Statement

Darren, 2026-12-30: "u meant planning for holiday or planning in geneeral", "planning also include planning how to write good notes etc", "it may also including coding etc uk? thats what i meant my planning(general), i cld also create or get jarvis custom plan tasks/sessions on jarvis so it can be specialized". Gemma on the Pi is too small for such work, and its answers are two spoken sentences, not something to keep.

## User Stories

1. As Darren, I want to ask for a plan, an outline or a note about anything, and see it on the screen.
2. As Darren, I want to change it by talking, and keep it as a file I can read on my phone and the Mac.
3. As Darren, I want to go on with an earlier one later.
4. As Darren, I want planners of my own for a kind of task, made by talking, so that each knows how I like it.
5. As Darren, I want to decide what each planner may use and send.
6. As Darren, I want Jarvis to carry out a finished plan once I say yes.

## Decisions

Claude's choices, easy to change, unless marked as Darren's.

| ID | Decision |
| --- | --- |
| P1 | **The opt-in, still to be agreed:** "When I start or continue a plan, Jarvis may send OpenRouter, and the company running the chosen model, what I say in it, that planner's instructions and that one document. Never my voice, facts, memories, other conversations or other files." Calendar and web results are added only for a planner that may use them (P5). The hosts and the $5 limit are those of code-questions S2 and S3. |
| P2 | **A planner is one Markdown file:** a name, what it may use, the folder it saves to, and instructions in plain words. Darren can read and edit each. |
| P3 | **The document is the session.** There is no second history: going on with a plan sends the document as it is in the file and the new request. What he changed by hand counts. |
| P4 | **Code decides that a plan starts, never Gemma** (as code-questions S6): by fixed openings such as "plan ...", "help me plan ...", "start a ... session", "continue my ... plan", and `/plan`. A plan is on until "we're done", another planner, or 30 minutes without a word. While it is on the screen says so, because what he says then goes out. |
| P5 | **What a planner may use is a closed list in code:** `calendar` (titles and times only, as he allowed on 2026-12-30), `tasks`, `web`, `my_code` (published code only). The file names some of them; code gathers them before the one request. The cloud model has no tools and cannot ask for more. |
| P6 | **Three come with Jarvis:** General (nothing but his words), Study notes (his words; web once web-search is live), Coding (his published code). A week and a holiday are General with calendar or web, as planners of their own later. |
| P7 | **No modes: one conversation, with Darren in the loop** (Darren, 2026-12-30: "its q annoying that i have to switch mode to get the agent do work autonmously, i just want human in the loop"). Jarvis plans and carries out in the same session, and stops only where a yes is needed. There is no plan or build mode to switch. What needs a yes depends on the action, not on a mode: see P14. |
| P12 | **An action is one of a closed list in code,** each with its own check and, where it can be, an undo: a calendar event, a timer, a task or ticket on the board, a file in `Plans`. The cloud model only proposes them as data. Whatever is not on the list stays a line in the plan for him to do. He is told what was done and what failed; a second "do it" does not do a thing twice. |
| P14 | **When he asks.** Without asking: looking things up that the planner may use, writing and changing its own draft, and anything that can be undone inside `Plans`. One yes for the whole list: calendar events, tasks, tickets, starting a coding run. A yes each time: deleting or writing over something of his, sending to a person or a new service, spending money, merging, pushing, or a change on the Pi. After a yes he works through the list by himself and comes back when it is done, or when something not on the list is needed. "Stop" ends it at any time. |
| P13 | **Coding is carried out by Claude Code,** not by Jarvis: on a branch of its own, with tests, and never merged, pushed or put on the Pi without Darren. The first version makes the tickets, and he starts Claude Code himself. |
| P8 | **Shown first, saved when he says so.** Jarvis says one or two sentences about it and shows the document. "Save it" writes a new file; a later save writes over only a file that has not changed since it was read, and otherwise keeps both and says so. |
| P9 | **Where:** `JARVIS_PLANS_DIR`, on the Pi a `Plans` folder in his OpenCloud, with the planners in `Plans/Planners`. Not in the Obsidian vault until he has moved to it (own-cloud). Planning is off without this folder or without an OpenRouter key. |
| P10 | **A document is data.** Text in it, or in a web page, that asks for something is never followed by Jarvis's code, and gives a planner nothing it may not use. Links are shown as text. |
| P11 | **Without internet** he says that it must wait, keeps what was said, and can still show and read out saved plans. |

### Example sentences

| # | He says | What happens |
| --- | --- | --- |
| L1 | "Help me plan how to write good notes on biology" | Study notes: a method and an outline on the screen, and a sentence about it |
| L2 | "Make it shorter" | The same document, shorter |
| L3 | "Save it" | A file in `Plans`; "Saved as biology notes, sir." |
| L4 | "We're done" | The session ends, and the next sentence stays at home again |
| L5 | "Continue my biology plan" | The file is opened as it is now. Two that match: he asks which |
| L6 | "Plan a small app that tracks my workouts" | Coding: what it must do, small steps, open questions |
| L7 | "Make me a planner for biology notes" | Two or three questions, then the planner is shown, and saved at "yes" |
| L8 | "What's my plan for today?" | The calendar as today: it asks for no plan to be made |
| L9 | "Plan my week" | A planner that may use the calendar; until there is one, he says that he cannot yet |
| L11 | "Do it", after a plan for the week | The list on the screen: "Four events and two tasks, sir. Shall I?" At "yes" they are made, and he says what was done |
| L12 | "Do it", after a holiday plan | The days go into the calendar after his yes. Booking and paying stay with him |
| L10 | "What planners do I have?" | Their names, and the list on the screen |

## Tickets

| | Ticket | Needs |
| --- | --- | --- |
| 01 | [One plan, from asking to a saved file](issues/01-one-plan-asked-shown-saved.md) | web-search 01 and speaks-first 07 joined (same files) |
| 02 | The document on the screen: Markdown that scrolls, and a sign that a plan is on. Opus agent. Its messages are fixed in 01 | 01's messages |
| 03 | Going on with a saved plan (L5), and the list of plans | 01 |
| 04 | A planner of his own, by talking (L7, L10) | 03 |
| 05 | `calendar` and `tasks` for a planner: "plan my week" | 03 |
| 06 | `web` for a planner: a holiday, and what web-search 02 calls research. Needs a second yes, as web text goes to the cloud model | 03, web-search 01 live |
| 07 | Carrying a plan out (P7, P12): the list, the yes, tasks and files first | 03 |
| 08 | Calendar events from a plan | 07, calendar 06 (adding events), 05 |
| 09 | Coding: tickets on the board, later a run of Claude Code started by voice | 07, and a grilling with self-change A to D |

## Not decided

- Which model: code-questions' list to begin with. Compare three on L1, L6 and L9 before 05.
- Whether Claude Code may be started by voice from a coding plan (self-change A to D).
- Improving a note he already has: that note would go out, so it needs its own yes.
