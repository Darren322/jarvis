# 01: Start a new conversation by voice

Status: ready-for-agent
Stories: US1
Blocked by: web-search 03 (same files)
Traces to: C1, C2

**What to build:** "new conversation", "start a new conversation", "start over" and "let's start over", as speech-to-text writes them, with or without his name, and a button in the menu, run `Command::Reset`. Without the model.

## Rules
- The line said: "A fresh start, sir."
- The words have to be the whole sentence: "I want to start over with my diet" goes to the model.
- A timer or a search that waits for a yes: the timer stays, the search is dropped (web-search 03).

## Acceptance criteria
- [ ] Each phrase resets, and sentences that only hold it do not.
- [ ] The next request holds nothing of the talk before; facts, memories and timers stay.
- [ ] The menu's button does the same, on a real screen at 800 x 480.

## Comments
