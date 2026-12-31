# 16: The calendar before an old chat

Status: done, live since 2026-12-31 (`c246bf3`); Darren has not heard it
Stories: US as 13
Blocked by: 13 live
Traces to: 13, calendar Q3 (an event by its name)

**Why:** once he looks back unasked (13), "When is my flight to Osaka?" can be answered from "I'm flying to Osaka in April", said weeks ago, while the calendar holds the exact time. Agreed with Darren on 2026-12-31: check both, and the calendar wins.

## What he says

| The calendar | Jarvis |
| --- | --- |
| Has it | "Your flight to Osaka is on 14 April at 9:40 AM, sir." The old chat is not mentioned |
| Does not have it | "It is not in your calendar for the next year, sir, but on 19 December you told me you are flying in April." |
| Cannot be reached | "I cannot check your calendar now, sir, but on 19 December you told me ..." |

## Rules
- The program decides, not Gemma: only when a look back found a strong match and the question asks when something is ("when", "what day", "what time"). "Which ramen place was it?" never reads the calendar.
- The calendar is searched by the event's name, for these questions a year ahead instead of 60 days (`DAYS_AHEAD`), and the answer names the range that was searched.
- One tool call and two model turns at most, as everywhere. Nothing found goes to the web (W4).
- Without a calendar set up it is as in 13.
- An answer that read the calendar is not kept as a memory (calendar 05).

## Acceptance criteria
- [x] Each row of the table, with the real Gemma on the Pi and the fake Google of `model_check.py` (O1 to O4; "cannot be reached" by a build pointed at a fake Google that was not running).
- [x] A question that is not about when is byte for byte as in 13.
- [x] The wait for the first word, against 13.

## Comments

2026-12-31 (Claude): built (`c246bf3`).
- **How.** The words of Darren's question name the event, not the model's `about`. The first request holds no memory; what he said reaches Gemma only inside the calendar's result (`src/tools/calendar/first.rs`), and only when the event is missing or the read failed. A question that names no event ("When is my next meeting?") is as before.
- **On the 8 GB Pi, real Gemma, made-up chats and events.** O1 to O4 right. With no calendar to reach, four of five gave "I cannot check your calendar now, sir, but on 19 December you told me ..."; "When is the plumber coming?" did not reach the look-back bar, so no old chat was found and she answered without one. "What day is the plumber coming to fix the sink?" did reach it.
- **C3, C5 and C7 of the calendar questions fail**, and fail the same way on the build without this ticket, so they are not from it.
- **Limits.** One read holds 100 events, repeated ones counted, so with a full calendar he says "not in your calendar before <day>". A title in other words ("SIN-KIX") is not found, and the old chat is told in its place.
- **Not heard by voice.**
- **Model check.** Web questions 24 of 24 (X22 is known wrong). The other 82: 80 right in the first run ("Who are you?" and "Make me a list" failed), then both right three times of three on this build and on the one before, so chance is likely; the cause was not found.
- **Live** on the 8 GB Pi, no schema change. Going back: `~/jarvis-31243e7.bak`.
- **First word**, calendar that refuses the connection at once, old chat told: 4.4 to 5.0 s, against 1.8 to 3.8 s with 13. A calendar that does not answer can add up to its 12 s limit (not measured).
- **Fixed the same evening** (`48f83d4`, live in `64eaed3`): the first version did not look in the last list that was read (offline 01) when Google cannot be reached, so an old chat was told before an event of today or tomorrow that he holds. Checked by unit tests, not on the Pi.
