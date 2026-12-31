# 02: He says it when the internet goes and when it is back

Status: ready-for-human (all of it is live, the sign since 2026-12-31 19:19, `31243e7`; Darren hears both lines)
Assignee: Claude (Sonnet agent; the voice part. The sign on the screen follows, by an Opus agent)
Stories: US1
Blocked by: 01, speaks-first 01 (both live)
Traces to: O2, N1, N2

**What to build:** one line by himself when the internet has been gone for a minute, and one when it is back.

## Rules
- It goes through `src/features/unasked/`, as an event warning does: never while someone speaks, and at night only on the screen (S4, S7). The Alerts page lists it.
- It goes by what `InternetHandle` proves, never by one failed check. The minute counts from the first failed check.
- N1 names only what is set up and needs the internet. With nothing set up that needs it, nothing is checked and nothing is said.
- "The internet is back, sir." is said only when he said, or showed, that it was gone. A break of under a minute says nothing.
- If it is back before the first line could be said, neither is said.
- A start without internet is told once too, after the same minute.
- A connection that comes and goes must not make him talk all day: at most one pair in ten minutes (Claude's choice, for Darren to confirm).
- No model is involved.

## Acceptance criteria
- [ ] Each rule above has a test at its boundary (59 s and 60 s; the ten minutes), with paused time.
- [ ] A test with nothing set up that needs the internet: no check, no line.
- [ ] The sign on the screen for as long as it lasts (after sessions 05).
- [ ] Tried on the Pi without cutting its real network: a test copy with a check that is made to fail.
- [ ] Darren hears both.

## Comments

- 2026-12-31: the voice part is built and joined, not yet tried on the Pi. The producer is `src/features/internet/notices.rs`; it follows the one checker and what was told.
- "It is back" waits for the ten minutes between two unasked sentences: after a short outage it can come up to ten minutes late, and it is dropped once the return is 30 minutes old. An outage that starts before it was said counts as the same one.
- At night a card shows for at most 30 minutes, and the Alerts page has a row. What is still so at 8:00 is said then.
- A restart during an outage does not say it again. "Gone" told more than 24 hours before a start is forgotten.
- With web search alone set up nothing is checked by itself (as in 01), so nothing is said.
- Expect "gone" 60 to 100 seconds after the cut, because the checks are 30 seconds apart.
- 2026-12-31, on the Pi: a test copy whose two check addresses were made to fail said N1 about 80 s after the cut ("The calendar, web searches and code questions must wait."). The real network was not touched. Not heard by voice.
- 2026-12-31, the sign: a small globe with a stroke through it and "No internet", at the foot of the column under the corner Orb, at the same place in every view. It opens nothing, and a finger goes through it. The open sidebar covers it for as long as it is open.
- The sign follows the proven state and the minute only (`src/features/internet/sign.rs`). The ten minutes between two outages and the quiet hours are about what he says, so the sign can show for an outage he does not speak of.
- To the screen: `{"type":"internet","gone":true}`, at every change and on connecting once there has been an outage. `false` means not proven gone. With nothing set up that is checked, nothing is sent. When Jarvis is away the sign goes, as the count of unseen alerts does.
- 2026-12-31, on the Pi with a test copy: the sign came 70 s after the cut and went 10 s after the return.
