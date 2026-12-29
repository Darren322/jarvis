# Jarvis knows it is Darren

Status: active
Resume here: settled with Darren on 2026-12-29 (V1 to V9). He still checks the example sentences and V10 to V12. Comes after wake-word; its test (01) can share that recording session. Ticket 01 tests voice on the 16 GB Pi's processor and face on the AI HAT, and its result decides which is built first (V13).

## Problem Statement

Darren, 2026-12-29: "jarvis shld always authenticate b4 doing anything? if its authenticated then the session is allowed for like 30mins-1hr?" Today anyone who taps the screen can ask about his calendar and his memories.

## User Stories

1. As Darren, I want Jarvis to do nothing for anyone until he knows it is me.
2. As Darren, I want to prove it once and then talk normally for a while.
3. As Darren, I want risky things to need more than my voice.

## What was checked (2026-12-29)

- Speech of one second is too short. Seen in search summaries only, not measured here: one study went from about 2% errors at 3 seconds to about 18% at 1 second; ERes2NetV2 (arXiv 2406.02167) gives 1.48% at 2 seconds and 0.98% at 3.
- No ready speaker model for the Hailo-10H was found. One would have to be compiled with Hailo's own compiler. Not tried.
- The HAT is on the 16 GB Pi and runs speech-to-text. Today one process holds it alone (`docs/TWO_PI_STT_DEPLOYMENT.md`), so both have to share it.

## Decisions

Settled by Darren on 2026-12-29.

| ID | Decision |
| --- | --- |
| V1 | **Locked, he does almost nothing.** Timers ring, "stop" works, and he tells the time. For everything else he says "I need to know it's you, sir" and shows the PIN pad. Open Panels close when he locks, and an event warning has no title. |
| V2 | **Voice opens him,** with a PIN on the touchscreen as the backup. Face comes later. |
| V3 | **He checks the whole sentence,** not only his name. Too short or not sure: he asks for a bit more, then shows the PIN pad. He never guesses. |
| V4 | **Open until 30 minutes after Darren last talked to him.** "Lock yourself" or a button locks him at once. |
| V5 | **Risky things need the PIN each time:** adding or deleting calendar events, Yes/No on pull requests, code changes, forgetting memories. So a recording of his voice can open normal questions, which he accepts, but can change nothing. |
| V6 | **Every sentence is checked** while he is open, so a friend's question is refused. |
| V7 | **The voice check runs on the 16 GB Pi's normal processor** (Darren, 2026-12-29, "yes to 2"; he had first chosen the AI HAT). Ready models run there, the sound goes to that Pi anyway, and the check can run while the HAT makes the text. The HAT keeps speech-to-text, and later the face. Not measured yet: the time, and the memory beside Gemma's 12.8 GB. If it does not fit, he decides again. |
| V8 | **He learns from about ten sentences,** close and from across the room, after the PIN. He keeps only numbers, never a recording, and they stay at home. "Forget my voice" deletes them. |
| V9 | **Good enough:** he knows Darren at least 19 times in 20 and lets in none of the other people tested, two or three who agreed to it. If not, the PIN lock comes first and the voice test goes on. |

Also settled: typing in the terminal needs no PIN, because whoever types there has logged in to the Pi.

Added the same day, after "then shld facial auth be first instead of voice" ("okay sure" to this):

| ID | Decision |
| --- | --- |
| V13 | **Voice and face are tested together,** each where it will run (V7). Voice is built first if it meets V9; if it fails or does not fit, face is first. Voice is preferred because it works across the room and tells who is speaking; a face only tells who is in view. The PIN is built either way. |

Claude's choices, for Darren to check:

| ID | Choice |
| --- | --- |
| V10 | **Open and not sure** (a cough, a short "yes"): a normal question is answered. Only a voice that is clearly someone else's is refused. Locked, not sure is always no. |
| V11 | Five wrong PINs, then a wait of a minute. A forgotten PIN is set anew in the terminal. |
| V12 | Code decides, never Gemma: a locked request does not reach the model, its tools or the memories. If the check itself is down, he stays locked and the PIN still works. |

This replaces parts of the roadmap's "Recognizing is not authenticating": for normal questions his voice alone is enough, and the PIN is asked for each risky thing instead of once a session. The Trust rule in `AGENTS.md` changes with the first ticket that is built.

### Example sentences

| # | It happens | Expected |
| --- | --- | --- |
| A1 | Locked, Darren: "Hey Jarvis, what's on today?" | He knows the voice, opens, and answers |
| A2 | Locked, a friend asks the same | "I need to know it's you, sir", and the PIN pad |
| A3 | Locked, Darren: "Hey Jarvis" and "stats" | Too short: he asks for a bit more |
| A4 | Locked, anyone: "What's the time?" | The time |
| A5 | Locked, a timer ends | It rings, as always |
| A6 | Locked, "Dentist" is in 30 minutes | "You have something at two, sir.", no title on the screen |
| A7 | Open, a friend: "What does Darren have tomorrow?" | Refused; it stays open for Darren |
| A8 | Open, Darren: "Forget that" | The PIN pad, then it is forgotten |
| A9 | 31 minutes after his last sentence | Locked, and the Panels are closed |
| A10 | "Lock yourself" | Locked at once |
| A11 | He has a cold and is not recognised | The PIN opens him |
| A12 | The 16 GB Pi is off | The PIN opens him; nothing opens by voice |

## Tickets to write

| | Ticket | Needs |
| --- | --- | --- |
| 01 | A voice model on the 16 GB Pi's processor (V7) and a face model on the AI HAT, both beside Gemma and speech-to-text: how good and how fast is each (V13)? With Darren's voice and two or three others. The recordings are deleted afterwards | Darren, and people who agree |
| 02 | The lock: what is open, what is locked, the 30 minutes, the risky list | wake-word 03 |
| 03 | The PIN: setting it, checking it, the pad (Opus agent for the UI) | 02 |
| 04 | Learning and forgetting a voice | 01, 03 |
| 05 | Checking each sentence | 01, 02, 04 |
| 06 | Face (before 04 and 05 if V13 says so) | 01, the camera work (roadmap 11), its own grilling |
