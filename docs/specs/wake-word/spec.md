# "Hey Jarvis"

Status: active
Resume here: 02 to 05 are live on the 8 GB Pi since 2026-12-30 14:32 (`2179945`, schema 12), with the microphone open. The first two calls there woke him (0.813 and 0.768) and were answered. Off closed the recorder and on opened it again. Going back needs `~/jarvis-fbb818f.bak`, `~/jarvis-ui-dist-fbb818f.bak` and `data/jarvis.sqlite3.bak-2026-12-30b` together, and `JARVIS_WAKE_WORD_DIR` out of `.env`. Left with Darren: calls from across the room, the spoken switch, the place of the button, and an evening with the TV on, which settles the threshold.

## Problem Statement

Darren, 2026-12-29: "there shld be wake word like 'hey jarvis' b4 auth?" Today Jarvis listens only after a tap or a command, so Darren has to be at the screen.

## User Stories

1. As Darren, I want to say "Hey Jarvis" from across the room and ask something.
2. As Darren, I want to see whether he listens for his name, and to switch it off.

## What was checked (2026-12-29)

- openWakeWord has a ready "hey jarvis" model. Its README: the code is Apache 2.0, the models are CC BY-NC-SA 4.0, so not for anything sold. The model is downloaded on the Pi, not put into this public repo.
- Its README says that one core of a Pi 3 runs 15 to 20 such models at once. Not tried on the 8 GB Pi.
- Rust crates, compared on 2026-12-30 with the Python reference on the 35 clips (ticket 01): `tract-onnx` 0.23.12, running the three models directly, gives the same scores to 0.00001 and is recommended. `oww-rs` 0.3.3 matches too (0.0003) but compiles the non-commercial models in and needs ALSA's headers. `livekit-wakeword` 0.1.3 puts 7 clips on the wrong side of 0.5, and 0.2.0 refuses the model. Adding one needs Darren's approval.
- `arecord` is started for each recording today. Listening all the time needs one owner of the microphone that both the detector and a recording read from.

## Decisions

Settled by Darren on 2026-12-29 ("yes to all").

| ID | Decision |
| --- | --- |
| W1 | **The microphone is always on.** The sound stays in the memory of the 8 GB Pi, is never saved, and is thrown away after about two seconds. Only what is said with and after the name goes to the 16 GB Pi, as after a tap. |
| W2 | **One breath or two.** "Hey Jarvis, what's the time?" works, and so does the name, a pause, and then the question. |
| W3 | **Not while he speaks,** in the first version: his own voice could hide Darren's or wake him. A tap still stops him. |
| W4 | **Rather miss a call than wake wrongly:** at most one false wake a day. Woken with nothing said, he goes back quietly. |
| W5 | **A microphone button on the screen, and "stop listening for your name".** The screen always shows whether it is on. It is remembered after a restart. A tap to talk always works. |
| W6 | **Anyone may wake him.** What he then does is for the voice lock ([voice-lock](../voice-lock/spec.md)). Until that is built he answers anyone, as after a tap today. |

Claude's choices, easy to change:

| ID | Choice |
| --- | --- |
| W7 | **The screen shows at once that he heard his name; the sound comes only when a pause follows.** Played into a sentence said in one breath, it would be recorded with it. |
| W8 | If the detector cannot run, Jarvis works as today, with one warning. |

### Example sentences

| # | It happens | Expected |
| --- | --- | --- |
| K1 | "Hey Jarvis, what's the time?" in one breath | The time |
| K2 | "Hey Jarvis", a pause, "what's the time?" | The sound, then the time |
| K3 | "Hey Jarvis", then nothing | Back to rest, without a word |
| K4 | The TV talks for an evening | He stays at rest |
| K5 | He is speaking and hears "Hey Jarvis" | Nothing. A tap stops him |
| K6 | "Stop listening for your name" | "Very well, sir." The button shows it is off, also after a restart |
| K7 | A tap while the wake word is off | He listens, as today |
| K8 | "Jarvis is slow today", said to somebody else | Nothing |

## Tickets to write

| | Ticket | Needs |
| --- | --- | --- |
| 01 | Test on the 8 GB Pi with Darren's voice and an evening of TV: misses, false wakes, processor, Jarvis's speed before and after. Compare the crates | Darren, about 10 minutes |
| 02 | One owner of the microphone, with the last two seconds in memory | None |
| 03 | The detector: the three models, run with `tract-onnx` | None |
| 04 | The name starts listening (K1 to K5, K8) | 02, 03 |
| 05 | The button on the screen and the spoken switch (Opus agent for the UI) | 04 |
