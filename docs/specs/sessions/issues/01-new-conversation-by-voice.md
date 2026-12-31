# 01: Start a new conversation by voice

Status: ready-for-human (live since 2026-12-31, `2ad7caa`; Darren says "new conversation", hears the line and presses the button)
Assignee: Claude (Opus agent)
Stories: US1
Blocked by: web-search 03 (same files)
Traces to: C1, C2

**What to build:** "new conversation", "start a new conversation", "start over" and "let's start over", as speech-to-text writes them, with or without his name, and a button in the menu, run `Command::Reset`. Without the model.

## Rules
- The line said: "A fresh start, sir."
- The words have to be the whole sentence: "I want to start over with my diet" goes to the model.
- A timer or a search that waits for a yes: the timer stays, the search is dropped (web-search 03).

## Acceptance criteria
- [x] Each phrase resets, and sentences that only hold it do not.
- [x] The next request holds nothing of the talk before; facts, memories and timers stay.
- [x] The menu's button does the same, on a real screen at 800 x 480.

## Comments

- 2026-12-31: built by an Opus agent, reviewed and joined by the coordinator. Going back: `~/jarvis-8a33302.bak` with `~/jarvis-ui-dist-8a33302.bak`.
- The button ends what runs, as a tap on the Orb does, then resets; an answer cut short is not kept. While a fixed line is said (the summary) it waits for its end. A typed `/reset` says the line too.
- Tried on the Pi beside the live program, typed and with the button pressed in its own browser, idle and during an answer. Not shown: how speech-to-text writes the words, the line in his voice, and a finger on the button, which touches the microphone button.
- What he noted as a fact while idle is still known in the next conversation, also when it was said a moment before ("The user left their umbrella in the blue cupboard."). That is C1, but may surprise him.
