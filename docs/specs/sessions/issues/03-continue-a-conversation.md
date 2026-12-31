# 03: Continue a conversation

Status: in-progress
Assignee: Claude (Sonnet agent; the part without a screen, beside 02)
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
