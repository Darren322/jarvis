# 03: Continue a conversation

Status: ready-for-human (live since 2026-12-31 16:34, `01f6793`, schema 15; Darren tries it)
Assignee: Claude (the part without a screen beside 02, then the button)
Stories: US2
Blocked by: 02
Traces to: C4

**What to build:** a button "Continue" on an open conversation, and "go back to our last conversation" by voice. What is said next belongs to that conversation.

## Rules
- The next turns are archived in the old session. The history gets its last whole exchanges, within the limits it has today (`MAX_HISTORY_BYTES`, and trimmed as `TRIMMED_HISTORY_BYTES`).
- The archive holds text, not tool calls: an exchange comes back as his words and the answer.
- The cache warm-up starts at the tap, so that Gemma has read it before he speaks. Measure the first word after it on the Pi.
- It ends what runs, as "New conversation" does. A waiting timer stays, a waiting search is dropped. The 30 minutes start again.
- He says one short line that names it: "Back to Korea, sir."
- Finding one by its topic ("go back to the Korea conversation") comes after 04, when there are titles to match.

## Acceptance criteria
- [ ] The next request holds the old exchanges, and the turn lands in the old session.
- [ ] A long conversation is cut to the limit in whole exchanges.
- [ ] Continuing the one that is going on changes nothing.
- [ ] Tried on the Pi, with the wait for the first word in this ticket.

## Comments

- 2026-12-31: the part without a button is joined (`515d94d`): "go back to our last conversation" and `/continue [number]`.
- What comes back: a conversation of at most 12 exchanges and 6 KiB comes back whole. A longer one is trimmed as a running one is, to its newest 6 or fewer, at most 3 KiB.
- Tried on the Pi (`bffb5b9`, empty database, no voice): after "go back" Gemma knew what was talked about, and still called `current_time`.
- The wait for the first word with 11 made-up exchanges of about 450 bytes: 16.0 s when he asks 1 s after going back, 1.2 s when he asks 30 s after it. A short conversation (two exchanges) took 3.5 s with no pause at all. One run each. The long one was probably trimmed to 3 KiB before it was read (the request grew by about 600 tokens), so one of nearly 6 KiB may take longer: not measured yet.
- 2026-12-31: the button is built, not yet tried on the Pi. "Continue" is a press like the menu's "New conversation": in every state it ends what runs, then goes the way of the spoken request. The page closes before the line is said. The conversation going on has no button. One that is gone is refused on the page, and nothing is said aloud.
- 2026-12-31: a conversation becomes the present one in the same step on the SQLite worker that finds it, so it cannot be deleted in between (05).
- 2026-12-31, on the Pi with real taps in a headless browser and made-up conversations: Continue closed the page, he said "Back to Korea trip, sir.", knew the country, and the turn landed in the old conversation. Not heard by voice. Gemma sometimes misses "which country" with one exchange about it, also in a conversation that never stopped.
