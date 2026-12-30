# 05: The button and the spoken switch

Status: ready-for-human (live since 2026-12-30 14:32, `2179945`; what is left with Darren is in the spec)
Stories: US2
Blocked by: 04
Assignee: Claude (Rust: Sonnet agent, effort high. Screen: Opus agent, effort high)
Owns (Rust): crates/orb-protocol/**, src/app.rs, src/storage/**, src/features/wake_word/**, src/features/control/**, src/interfaces/**, their tests
Owns (screen): ui/**
Traces to: W5, W8, K6, K7

**What to build:** Darren sees whether Jarvis listens for his name, and switches it off or on with a button or by saying so.

## The messages
Fixed here, so that both halves can be built at once. Both sides refuse unknown fields and values, as for every other message.

- Jarvis to the screen, on connecting, at every change, and in answer to every `set_wake_word` even when nothing changed: `{"type":"wake_word","status":"on"}`, or `"off"`, or `"failed"`. Without `JARVIS_WAKE_WORD_DIR` it is never sent, and the screen shows no button.
- The screen to Jarvis: `{"type":"set_wake_word","on":false}`. It names the state wanted, so a tap sent twice does no harm.

## Rules
- **Off means that the microphone is closed.** No recorder runs at rest, and the two seconds in memory are thrown away. On opens it again, without a restart.
- `on` is said only while the microphone is really kept open and the detector runs. Until the detector has loaded nothing is sent. `failed` is for a detector that could not be loaded or stopped (W8); the button shows it and a tap on it loads the detector once more. While the recorder is down and being started again it is `failed` too, and `on` as soon as it is open.
- One long-lived service, with its channels, over off, on and a new try: today `CallService::run` loads once and ends for good, and `Calls::next` then waits for ever.
- It is remembered after a restart (schema 12, one row). Without a row it is on. The change is stored before it is reported; if it cannot be stored it still takes effect, with one warning.
- Switched off during a call, that call still goes on to its end.
- Spoken and typed, known without the model: "stop listening for your name", "don't listen for your name", "listen for your name", "start listening for your name", with the usual polite words, and `/name on` and `/name off`. "Stop listening" alone is not one of them.
- He answers "Very well, sir." to off, and one short sentence to on. Asked for what already is, he says so. Without the setting he says that it is not set up; failed, that it is not working.
- A tap to talk works in every state (K7).
- The screen shows the button in every view, with its state readable without colour alone, and in a size for a finger. It waits from the tap until the next `wake_word` message, whatever it says, and is off while Jarvis is away. The screen never decides the state itself.

## Acceptance criteria
- [x] K6 and K7 as loop tests, K6 also over a restart.
- [x] Off: the pretend recorder has ended, and a call does nothing. On: a call works again.
- [x] Failed, a tap, failed again: the screen gets an answer, and there is one warning a try. On when it is already on: an answer too.
- [x] The recorder goes down and comes back: `failed`, then `on`.
- [x] A migration test from version 11 with realistic rows.
- [x] Both sides parse each message above and refuse an unknown field and an unknown status.
- [x] The button in each of its states, with no message received, and while away, as component tests; pictures of each at the screen's size.

## Comments

- 2026-12-30 (coordinator): two agents built it; reviewed and joined, uncommitted. The two halves have not met yet: the screen was tried with a pretend Jarvis only, and the switch not on a Pi.
  - `/name on|off`, and the phrases in `NAME_OFF_PHRASES` and `NAME_ON_PHRASES`. Schema 12, `wake_word_switch`: going back needs the old program and the database backup together.
  - If what was chosen last cannot be read, he stays off with one warning: a microphone must not open that Darren may have closed.
  - Switched off during a recording, the microphone closes and the button is answered after it.
  - The button is 52 by 52 pixels in the top left corner in every view. Beside a Panel it covers part of the small Orb's rim: Darren judges it.
  - Only the Pi can show: sound within 3 s of opening (`FIRST_SOUND_WAIT`), the device free for a tap right after off, on after hours of off, a finger in the corner, how speech-to-text writes "don't listen for your name".
  - Not handled: a tap on "on" just after the recorder was started again, during a recording, can cut that recording short.
