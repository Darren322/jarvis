# Jarvis without internet, and away from home

Status: active
Resume here: 01, and the voice part of 02, are live since 2026-12-31 (`01f6793`). The sign on the screen (02) is built, not installed. Next: try it on the Pi, then 04. The cable between the Pis works since 2026-12-29 (03).

## Problem Statement

Darren, 2026-12-29: "remember the edge case wherea there is no internet accesss cus jarvis is meant to be local portable ai assistant soo it has to announce or inform me that i cant access openrouter or cc".

## User Stories

1. As Darren, I want to be told when there is no internet, and what does not work without it.
2. As Darren, I want everything that runs at home to keep working without it.
3. As Darren, I want to take Jarvis somewhere else and still talk to him.

## What was checked on the 8 GB Pi (2026-12-29)

- Gemma, speech-to-text and memory search run on the 16 GB Pi, and speech on the 8 GB one. None needs the internet.
- **They do need the home router.** The 8 GB Pi reaches the 16 GB one over Wi-Fi (192.168.50.144). Without that router he cannot hear or think, whether or not there is internet. A cable is plugged into the 8 GB Pi with a working link, but it has no IPv4 address, so nothing uses it. Darren says the two Pis are attached together, and it fits: the 16 GB Pi has a cable with a working link and no address too. Each waits for a router to hand out an address, and there is none on a direct cable.
- The calendar says "I can't reach your calendar.", without saying why.
- NetworkManager says "full" for its connectivity, but no check is configured, so that is no proof of internet.
- The Pi's clock has a chip for when it is off, but its battery reads 1.7 V and charging is off. A good battery reads about 3 V, so there is probably none. After a power cut without internet the time could then be wrong, and with it timers and "today". Not tried.

## Proposed decisions

| ID | Recommendation |
| --- | --- |
| O1 | **One place knows whether there is internet,** and every cloud feature asks it. It tells apart: no network at all, network without internet, and one service that is down. It opens a connection to two well-known addresses and sends nothing; one failed try is no proof. |
| O2 | **He says it by himself once** when the internet has been gone for a minute, and once when it is back. Speaks-first S4 and S7 apply: never while someone speaks, and at night only on the screen. A small sign stays on the screen as long as it lasts. |
| O3 | **Asked for something that needs it,** he answers within seconds, names what is missing and does not try a long time. Never an answer made up by Gemma in its place. |
| O4 | **Nothing local waits for the cloud.** Jarvis starts, listens, answers, remembers and runs timers without internet. A test starts him with no way out. |
| O5 | **Work in the background pauses and goes on later:** reading the calendar, Claude Code's work, the wording loop. A pause is not announced as a failure. |
| O6 | **Old data is named as old.** Events read before may be told with their time: "As of nine this morning". They are kept in memory only, so after a restart there are none. |
| O7 | **The two Pis get a line of their own,** a cable between them with fixed addresses, so that they work with no router. Home Wi-Fi is then only for the internet. |
| O8 | **A clock that is not sure says so.** Started without internet and never set since, he says once that the time may be wrong. A battery for the clock solves it. |

### Example sentences

| # | It happens, or Darren says | Expected |
| --- | --- | --- |
| N1 | The internet has been gone for a minute | "I have lost the internet, sir. The calendar, code questions and Claude must wait. The rest of me is fine." |
| N2 | It is back | "The internet is back, sir." |
| N3 | "How does your timer code work?" while offline | "There is no internet, so I cannot reach OpenRouter." |
| N4 | "What is Claude doing?" while offline | "Claude cannot work without internet. It stopped at 14:10." |
| N5 | "What's on today?" while offline, read at 9:00 | What he read then, and that it is as of nine |
| N6 | "Set a timer for ten minutes" while offline | As always |
| N7 | OpenRouter is down, the internet is not | "OpenRouter is not answering. The internet itself works." |
| N8 | "Are you online?" | Yes or no, and what does not work |

## Tickets to write

| | Ticket | Needs |
| --- | --- | --- |
| 01 | Know whether there is internet; answers to N3, N5, N7, N8 | code-questions 01 |
| 02 | Say it by himself, and the sign on the screen (Opus agent) | 01, speaks-first 01 |
| 03 | The cable between the Pis: set up on 2026-12-29 (below). Left: a restart of both Pis, and one question with the router off | Darren |
| 04 | A clock that is not sure | 01 |
| 05 | Claude Code's work pauses and goes on | observability E |

## The cable (2026-12-29, with Darren's yes)

- `scripts/pi/cable.sh` gave the 8 GB Pi 10.55.0.1 and the 16 GB Pi 10.55.0.2 on `eth0`, in a NetworkManager profile `pi-cable`. The Wi-Fi profiles are untouched, and the way to the internet is still Wi-Fi. Undo with `nmcli connection delete pi-cable` on each.
- Measured from the 8 GB Pi, five pings each: 0.2 ms over the cable, 11 ms over Wi-Fi. All three model servers answer over the cable.
- `jarvis-ai.local` now gives 10.55.0.2, so Jarvis uses the cable without a change to his settings.
- Not tried: a restart of either Pi, and Jarvis with the router off.
