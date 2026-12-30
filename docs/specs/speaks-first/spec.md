# Jarvis speaks first

Status: active
Resume here: 01 to 03 are live since 2026-12-30 (`fbb818f`, schema 11). 07 (the Alerts page) and 08 (the summary when he asks) are live since 2026-12-30 20:15 (schema 14). Next: Darren hears them, then the ticket files 04 to 06. He says "sir", so the example sentences do too.

## Problem Statement

Darren, 2026-12-29: "I want to jarvis to have abit of autonomou behaviour whereas i dont have to ask him for some stuff for him to tell me". Today only a timer makes Jarvis speak without being asked.

## User Stories

1. As Darren, I want to be told shortly before an event, so I do not miss it.
2. As Darren, I want a short summary the first time I touch the screen in the morning.
3. As Darren, I want to hear when something newly waits for me, or when long work is finished.
4. As Darren, I want a small remark now and then that fits the moment, so that Jarvis feels alive.
5. As Darren, I want to stop any of these with one sentence.

## Settled (Darren, 2026-12-29)

| ID | Decision |
| --- | --- |
| S1 | **He is told four things:** an event that is near, a morning summary, work that is finished or waits for him, and small personal remarks (at most two a day). Problems are observability O11. |
| S2 | **The calendar opt-in is wider now:** Jarvis may read today's and tomorrow's events from Google every 10 minutes by itself. The same data as before (calendar Q2, Q3), and nothing is remembered. |
| S3 | **Aloud only the time, never the title:** "You have something at two, sir." The title is on the screen. |
| S4 | **Quiet from midnight to 8:00.** What was kept back is on the screen, and is said after 8:00 if it still matters. Timers he set himself always ring. |

## Claude's choices, easy to change

| ID | Choice |
| --- | --- |
| S5 | **Code decides when to speak and what the facts are, never Gemma.** Fixed sentences with a few variants each. A model could invent an appointment. The remarks too come from a written list, picked by the hour and the calendar's times. |
| S6 | **One place decides,** for everything Jarvis says unasked, observability O11 included: a small list of things to say, each with the time it stops mattering, how urgent it is, and a key so that nothing is said twice, also after a restart. |
| S7 | **It waits its turn.** It goes through the queue that timers use: never while he speaks or Jarvis answers, and it is dropped when it no longer matters. At least 10 minutes lie between two unasked sentences, except for an event that is near. |
| S8 | **An event is announced once,** 30 minutes before it starts. All-day events are only in the summary. |
| S9 | **The summary is two sentences,** with the ring or list on the screen: how many events and when the first one is, then what broke or waits. Once a day, at the first touch or call of the day, whatever the time (changed by Darren on 2026-12-30: "first tap/first speak no matter what time"; it was 8:00 to noon). A day begins at 4:00, so a tap after midnight does not take the next morning's. |
| S10 | **"Stop telling me that"** switches off the kind that was just said, and "be quiet for an hour" holds all of them. What is off is saved, and "what do you tell me by yourself?" lists it. |

### Example sentences

| # | It happens | Expected |
| --- | --- | --- |
| P1 | "Dentist" starts at 14:00 | 13:30: "You have something at two, sir.", with "Dentist, 2:00 PM" on the screen |
| P2 | It is moved to 15:00 at 13:20 | Nothing at 13:30; told at 14:30 |
| P3 | He is talking to Jarvis at 13:30 | Told right after the answer |
| P4 | First touch at 8:40, two events today | The summary, and the touch still starts listening afterwards |
| P5 | An event starts at 7:30 | Only on the screen: it is in the quiet time |
| P6 | A ticket goes to "For you" | "Something on the board waits for you, sir.", once |
| P10 | A wording round or a GEPA run ends (Darren, 2026-12-29: "these report/update shld go into my jarvis ui screen to show/announced to me") | "The wording test is done, sir. One winner waits for you.", once. The report is on the screen: score before and after, the old and the new wording, what was won and lost |
| P11 | Jarvis was updated | "I have been updated, sir.", once, with what is new on the screen |
| P7 | 23:30, and the first event tomorrow is at 9:00 | A remark such as "Tomorrow starts at nine, sir. I merely mention it." |
| P8 | "Stop telling me that" after P7 | "Very well." No more remarks |
| P12 | "Give me my summary", at any time (08) | The summary as it is now, each time he asks; the first tap of the day still brings its own |
| P9 | Google cannot be reached | Nothing is said about events. No internet is told once (offline O2); Google alone for an hour is a problem (O11) |

## Tickets to write

| | Ticket | Needs |
| --- | --- | --- |
| 01 | The one place that decides (S4, S6, S7), with nothing to say yet | The running tickets joined |
| 02 | Reading the calendar by itself, and the event warning | 01 |
| 03 | The morning summary | 01, 02 |
| 04 | The board and finished work, with its report on the screen (P10, P11) and as a card under "For you" | 01, work-board 01, self-change 02 |
| 05 | Remarks, and switching kinds off by voice | 01 |
| 06 | Problems (observability G) | 01, observability B |
| 07 | The Alerts page (Darren, 2026-12-30: "In case i missed smth from jarvis?", agreed, to build later): a menu button with the number not seen, newest first with the time, seen once opened, kept 7 days, "What did I miss?". Only keys are stored today, so the text has to be stored too. It stays on the Pi; titles are shown, never said | 01 |
| 08 | ["Give me my summary" at any time](issues/08-my-summary-when-i-ask.md) | 03 |
