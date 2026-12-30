# 01: Know whether there is internet

Status: ready-for-human (live since 2026-12-30 01:06, `fbb818f`; Darren asks "Are you online?")
Stories: US1, US2
Blocked by: None
Assignee: Claude (Sonnet agent)
Owns: src/clients/internet.rs, src/features/internet/**, src/features/code_questions/**, src/features/control/**, src/features/event_warnings/mod.rs, src/tools/calendar/**, src/tools/mod.rs, src/interfaces/cli/repl/**, src/app.rs, their tests
Traces to: O1, O3, O4, N3, N5, N7, N8

**What to build, first half:** one place that knows whether there is internet, in three states: online, a network without internet, no network at all. The second half joins it to code questions, the calendar and "Are you online?".

## Rules
- The check opens a TCP connection to two well-known addresses, given as numbers so that no name server is asked, on port 443. It sends no byte and closes at once. One that answers is enough.
- Both failing once is no proof: only failing twice in a row changes "online" to something else. One success changes it back.
- No network at all is told apart by the error (unreachable) of both connections.
- A check every 30 seconds, and after a failed one 10 seconds. Each connection waits at most 2 seconds.
- Until the first check has ended the state is "not known", which no caller may treat as offline.
- A caller that needs a fresh answer can ask for a check now, and gets it within 2 seconds.
- Nothing waits for it at start.

## Rules of the second half
- **Code questions (N3, N7).** While the state says there is no internet, a question first asks for a check now; if that fails too, nothing is sent to OpenRouter. A question that could not reach OpenRouter asks for a check now to tell the two apart. Lines: "There is no internet, so I cannot reach OpenRouter." and "OpenRouter is not answering. The internet itself works." "Not known", or a check that is not running, never stops a question.
- **The calendar (N5).** When Google cannot be reached and the last read (speaks-first 03's, in memory) covers the whole time asked about, the answer is made from it, opens with when it was read ("As of nine this morning"), and says that the calendar cannot be reached now. Not covered, or no read: as today. A login that needs signing in is never hidden behind old events. The Panel shows the old list only if it can say that it is old; otherwise no Panel.
- **"Are you online?" (N8).** Recognised by code, spoken or typed, no model run. It asks for a check now. Online: "Yes, sir. The internet works." No internet: "No, sir. The network is there, but the internet is not. The calendar and code questions must wait." No network: "No, sir. I have no network at all. The calendar and code questions must wait." Only what is configured is named.
- **O4.** The monitor runs beside the loop; nothing awaits it at start.

## Acceptance criteria
- [x] Each state is reached from the outcomes that prove it, as a pure function with a table test.
- [x] One failed check while online changes nothing; the second does; one success brings it back.
- [x] No byte is sent: a test server reads end of stream at once.
- [x] N3, N5, N7 and N8 answer as in the spec.
- [ ] Jarvis starts and answers a local question with no way out (O4).

## Comments

- 2026-12-29 (coordinator): the first half is built by an agent (check, state and loop, 23 tests), reviewed and joined, uncommitted. The second half changes the same files as speaks-first 03, so it comes after it.
- 2026-12-30 (coordinator): the second half is built by an agent, reviewed and joined, uncommitted.
  - With neither a calendar nor code questions set up, he checks only when asked, so nothing leaves the house unasked.
  - "Are you online?" goes by the check just made. An old calendar list opens no Panel.
  - O4 was checked once by hand (the program with all outside connections blocked started, answered a local question and N3 and N8). No kept test does it, so its box stays open: it needs the addresses to be a setting.
  - For 02: `InternetHandle::watch()` was removed as unused, and the state is now sent after every check, so a follower must compare.
  - Only the Pi can show: the model check for the sentence before an old list ("As of ..."), how long that answer takes when packets are lost, and "no network" with the cable to the other Pi still in.
- 2026-12-30 (coordinator): the model check passed on the 8 GB Pi with a scratch release build of the uncommitted work (`~/jarvis-next`): 18 of 18 calendar and related questions, and 6 of 6 with a calendar that answers the first read and then fails with status 503. Gemma opened all five answers from an old list with "As of 12:37 this morning" and said the calendar cannot be reached; a week that was not read got "I can't reach your calendar." Asked for a flight that is not on the list, it said it could not tell. Not tried: lost packets, and no network with the cable in.
