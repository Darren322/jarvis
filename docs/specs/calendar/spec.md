# Google Calendar

Status: active
Resume here: live on the real Jarvis since 2026-12-29 (`eb741d7`). Darren's own questions work (03). 07 (the ring) is live since `bbcfcb1`. 08 (the whole month) is live since 2026-12-29 (`4cbf525`). Left: he sees the Panels (04, 07, 08). 09 (months and dates by voice) is live since 2026-12-30 20:15; he tries it. For later: adding events (06).

Drafted 2026-12-28, settled with Darren on 2026-12-29. Tickets are in `issues/`; their `Status:` lines are the progress record.

## Problem Statement

Roadmap step 5. Jarvis cannot say what is on Darren's calendar (8A) or add to it (8B). This is Jarvis's first request to the internet, so it needs his explicit opt-in.

## User Stories

1. As Darren, I want to ask what is on today, tomorrow or this week, and what is next.
2. As Darren, I want to see the day's events on the screen.
3. As Darren, I want to add an event by voice, and have it created only after I say yes.

## Decisions

Q1 to Q7 are settled: Darren, 2026-12-29, "yes to all". P1 to P5 are Claude's choices that follow from them.

| ID | Decision |
| --- | --- |
| Q1 | **Login with OAuth, no API key.** A one-time browser login on the Mac, for the main calendar of a personal account Darren owns. |
| Q2 | **The opt-in Darren agreed to, in these words:** "Jarvis may send Google my login token, calendar ID and the dates asked about. No speech, history or memory." Off unless configured. **Widened on 2026-12-29 (Darren: "Yes, every 10 minutes"):** Jarvis may also read today's and tomorrow's events by itself every 10 minutes, to warn before events (speaks-first S2). |
| Q3 | **What is read:** his own primary calendar; title, start and end, and the place only when asked. At most 8 events. No descriptions or attendees. The token itself could read every calendar he owns. |
| Q4 | **Not remembered:** answers stay in the archive but never become memories, or an old appointment could be recalled as current. |
| Q5 | **Titles are untrusted:** an invitation's title can come from a stranger. It is shown and read out, and never treated as an instruction. |
| Q6 | **When it fails:** "I can't reach your calendar", or "Calendar needs signing in again". No cache at first. |
| Q7 | **Adding events is a second stage,** with its own wider permission from Google and the same proposal and "yes" as timers. Nothing is retried blindly. |
| P1 | **The login is one JSON file** (`client_id`, `client_secret`, `refresh_token`), readable by its owner only, outside the repo and the database. `JARVIS_CALENDAR_TOKEN_FILE` names it. Unset means no Calendar: no request, and no `calendar` tool. |
| P2 | **A search by title is done on the Pi.** Asked where the dentist appointment is (C6), Jarvis asks Google for a range of dates and looks for "dentist" itself, because Q2 allows only dates. |
| P3 | **Google is asked only for the fields Q3 names,** so descriptions and guests never reach the Pi. |
| P6 | **Events that Darren answered No to are left out** (Darren, 2026-12-29: "sure"). For that, Google is also asked for his own answer to each invitation: `self` and `responseStatus` of at most one guest entry, never a name or an address. It narrows Q3's "no attendees" to "no other attendees". |
| P4 | **An answer that used `calendar` is archived but is no memory** and is not examined for facts (Q4), as a timer's reminder is (memory-quality D2). |
| P5 | **A search by name reads more than 8 events.** To find "dentist" in the next 60 days (C6), the Pi reads the titles, places and times of up to 100 events. At most 8 matches are used, and nothing is kept. Q3 says at most 8 are read, so this is wider than Q3. Darren agreed on 2026-12-29 ("yes to your qns to the tickets"). |

## The login

Read on Google's own pages on 2026-12-29. Nothing has been tried yet.

- **Once, about 5 clicks:** on the [Personal mode page](https://console.cloud.google.com/auth/overview/personal) choose "Desktop app", accept the terms, press Continue and download the JSON file. That makes the project and the OAuth client in one step. The Calendar API may also have to be switched on for the project. This cannot be skipped: every app that uses Google login needs its own client.
- **Then one click:** the helper opens the browser and Darren presses Allow. Google sends the code back to `127.0.0.1` on the Mac.
- **Personal mode** shows no "unverified app" warning, needs no review by Google, and its login does not end after 7 days. Only the account that made the project can use it, and the choice cannot be changed later ([source](https://support.google.com/cloud/answer/15549945), [setup](https://support.google.com/cloud/answer/15544987)).
- **The login ends** when Darren revokes it, or after six months without use ([source](https://developers.google.com/identity/protocols/oauth2)).
- **Permissions:** `calendar.events.owned.readonly` reads events on calendars he owns. Adding events needs `calendar.events.owned`, so a second Allow click later ([source](https://developers.google.com/workspace/calendar/api/auth)).
- A login by code on another screen is not possible: Google does not allow Calendar for it ([source](https://developers.google.com/identity/protocols/oauth2/limited-input-device)).

## Example sentences

Proposed by Claude, accepted by Darren on 2026-12-29. Every decision is checked against this table.

| # | Darren says | Expected |
| --- | --- | --- |
| C1 | "What's on my calendar today?" | The events left today, with times |
| C2 | "Do I have anything tomorrow morning?" | Only tomorrow before noon, or that it is free |
| C3 | "When is my next meeting?" | One event, with its day and time |
| C4 | "What does my week look like?" | A short spoken summary, with the list on the screen |
| C5 | "Am I free on Friday afternoon?" | Yes, or what is in the way |
| C6 | "Where is my dentist appointment?" | The place, or that the event has none |

## Tickets

| | Ticket | Needs |
| --- | --- | --- |
| 01 | [Login helper for the Mac](issues/01-login-helper.md) | Nothing |
| 02 | [Google Calendar client](issues/02-calendar-client.md) | Nothing (the file format is P1) |
| 03 | [The `calendar` tool](issues/03-calendar-tool.md) | 02, and 01 done by Darren for its Pi check |
| 04 | [The Calendar Panel](issues/04-calendar-panel.md) (Opus agent) | Nothing for the Panel; 03 to use it |
| 05 | [A follow-up does not remember the calendar](issues/05-follow-ups.md) | 03 |
| 06 | Adding events with approval (Q7); written after 03 is in daily use | 03 |
| 08 | [A month on the screen](issues/08-a-month-on-the-screen.md) | work-board 03 |

## Needs from Darren

- About five clicks on Google's page, then Allow (01), once the helper is ready.
- His OK before the login file and a new build go to the Pi.

## A month on the screen (Darren, 2026-12-29)

"why is the calendar only showing the next 7 days, cant i see whole month then see next month etc like normal calendar?" Seven days was Claude's choice for the menu button (panel-touch 01), not a limit of Google.

Ticket [08](issues/08-a-month-on-the-screen.md):

- The Calendar button opens the month as a grid, with today marked and dots on days that have events. The ring of the coming week stays, one tap away.
- A swipe or an arrow goes to the next or the previous month, and a tap on a day lists its events.
- Each month is read when it is opened, so Google gets only the dates looked at (Q2). Nothing is remembered (Q4).
- It needs a new view in the protocol: a calendar Panel holds one week today. By voice, months stay out for now (05).

## Further than next week by voice (wanted)

Darren, 2026-12-30: "jarvis can't look further than 1 week in the calendar?" By voice the `calendar` tool knows days up to next week, `next_event`, and a search for one named event 60 days ahead; months are only on the screen (08). He said yes the same day: ticket [09](issues/09-months-and-dates-by-voice.md). It holds: "next month", a named month, and a date such as "January 5th", within the 24 months the screen allows. It changes what Gemma sees, so it needs the model check on the Pi.
