# Google Calendar

Status: parked
Resume here: grill the questions below. The research is in `notes/CALENDAR_RESEARCH_2026-12-28.md`; recheck its sources for the login choice first, since the agent's report was not verified.

Draft written 2026-12-28 at Darren's request to plan the whole roadmap. **Nothing below is settled:** every row is a recommendation for the grilling. Ticket files are written after it, so the ticket table is only a proposed split.

## Problem Statement

Roadmap step 5. Jarvis cannot say what is on Darren's calendar (8A) or add to it (8B). This is Jarvis's first request to the internet, so it needs his explicit opt-in.

## User Stories

1. As Darren, I want to ask what is on today, tomorrow or this week, and what is next.
2. As Darren, I want to see the day's events on the screen.
3. As Darren, I want to add an event by voice, and have it created only after I say yes.

## Proposed decisions

| ID | Recommendation |
| --- | --- |
| Q1 | **Login:** Google's Calendar API with a one-time browser login on the Mac; the token is copied to the 8 GB Pi as an owner-only file, outside the repo and the database. |
| Q2 | **Opt-in, in these words:** "Jarvis may send Google my login token, calendar ID and the dates asked about. No speech, history or memory." Off unless configured. |
| Q3 | **What is read:** his own primary calendar; title, start and end, and the place only when asked. At most 8 events. No descriptions or attendees. The token itself could read every calendar he owns. |
| Q4 | **Not remembered:** answers stay in the archive but never become memories, or an old appointment could be recalled as current. |
| Q5 | **Titles are untrusted:** an invitation's title can come from a stranger. It is shown and read out, and never treated as an instruction. |
| Q6 | **When it fails:** "I can't reach your calendar", or "Calendar needs signing in again". No cache at first. |
| Q7 | **Adding events is a second stage,** with its own wider permission from Google and the same proposal and "yes" as timers. Nothing is retried blindly. |

## Proposed tickets

| | Ticket | Needs |
| --- | --- | --- |
| A | Login helper for the Mac, and the token's file and config | Q1, Q2 |
| B | HTTPS client with fixed Google hosts, no redirects, and timeouts (`local_endpoint.rs` allows only the LAN) | A |
| C | `calendar` tool, its rule in `must_call_tool`, and the model check | B |
| D | Calendar Panel (Opus agent) | C |
| E | Create an event with approval (8B) | C, in daily use |

## Needs from Darren

- Is the calendar in a personal account that he owns?
- Five sentences he would ask about it.
