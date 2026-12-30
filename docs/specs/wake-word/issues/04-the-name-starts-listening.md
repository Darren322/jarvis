# 04: The name starts listening

Status: ready-for-human (live since 2026-12-30 14:32, `2179945`; what is left with Darren is in the spec)
Stories: US1
Blocked by: 02, 03
Assignee: Claude (Sonnet agent, effort high)
Owns: src/app.rs, src/interfaces/cli/**, src/features/wake_word/**, src/features/listening/**, src/features/control/command.rs, their tests
Traces to: W1 to W4, W6 to W8, K1 to K5, K7, K8

**What to build:** "Hey Jarvis" does what a tap at rest does, from across the room, in one breath or two.

## Rules
- Only at rest. While he answers, speaks, records or tells something, a call does nothing (W3), and the sound of that time is thrown away: the detector begins afresh when he is at rest again. Typed input, taps, announcements and timers go before a call.
- **One breath (K1).** At a wake the screen shows listening at once, without the sound. A recording that began two seconds back goes on. If speech goes on or starts within 700 ms of the wake, it ends as after a tap, and the whole is transcribed.
- **Two breaths (K2).** With no speech for 700 ms the recording is dropped, the listening sound is played, and he listens afresh as after a tap. The sound itself must not count as speech.
- **Only the name was heard.** The detector can wake before the name has ended, so that its end counts as speech. If the transcript is only the name, in the spellings that speech-to-text gives it, he goes on as for two breaths.
- **Nothing follows (K3).** No speech for 5 seconds after the sound: back to rest without a word, and nothing is transcribed. A tap keeps its present limits.
- The name at the start of a transcript changes nothing: a command after it is known as a command, and a question goes on as it would after a tap.
- The morning summary belongs to the first tap, and to the first call too. It is said before he listens, so a question said in the same breath is kept: with one breath the summary waits for the next tap or call.
- Without `JARVIS_WAKE_WORD_DIR`, or when the detector cannot be loaded, nothing keeps the microphone open and all is as before (W8).
- One log line per wake with its score, for the count of false wakes. Never what was said.

## Acceptance criteria
- [x] K1, K2, K3, K5, K7 and K8 as loop tests with a scripted detector and a pretend recorder.
- [x] 699 ms and 700 ms, 4,999 ms and 5,000 ms.
- [x] A call during an answer is not acted on after it.
- [x] A typed line while he waits for the question wins, as after a tap.
- [x] Without the setting no recorder runs at rest.

## Comments

- 2026-12-30 (coordinator): an agent built it; reviewed and joined, uncommitted. Its own run of the release program on the Mac, with the real models, a fake recorder at real speed and pretend servers: K1 answered 1.1 s after the sentence ended, K2 answered, K3 at rest 5.75 s after the wake with nothing uploaded. Not run on a Pi or with a real microphone.
  - Added in review: a recording started by the name whose transcript has no call by name in it is dropped, neither answered nor shown (W4), and of what was said before the name nothing is answered or shown (`from_the_name`).
  - How the real speech-to-text spells the name, on 15 made-up clips, each also made quiet and noisy (2026-12-30): "Jarvis" 22 times, "Javis" 4, "Jivas", "Jovis" and "Jabez" once each. `is_the_name` knows them all. One quiet "Hey Jarvis" alone came back as another sentence altogether and would be missed. "Hey Travis" came back as "Travis" all 5 times. Darren's own voice is not measured.
  - Sometimes the server writes a short sentence twice (3 of 35). After a call or a tap a command written twice is not known as a command.
  - `CUE_TAIL_WAIT` (300 ms after the listening sound, only while the microphone is kept open) is an estimate; it also delays a recording after a tap.
  - Known gaps: a question begun after the 700 ms and before the sound has ended is lost; a name said in the first 400 ms of a rest is missed.
  - Only the Pi can show: the 300 ms and 700 ms, calls from across the room, false wakes, processor and memory, the recorder staying up for hours, how speech-to-text spells the name.
- 2026-12-30, on the 8 GB Pi in a scratch folder (before 05), with the real models, a pretend microphone and pretend servers: it builds there (13 min 53 s from nothing, at low priority); K1 answered, K2 answered, "Hey Travis" did not wake him, no recorder without the setting. At rest with the detector: 10 % of one core and 39 MB.
  - Found there and fixed the same day: the end of the name counted as speech, so the name went to speech-to-text before the listening sound came. With the name alone it happened to 2 of 5 made-up voices (Daniel, Karen). Speech in the first 300 ms after the wake (`NAME_TAIL`) no longer counts. On the Mac, with the real models: 0 of 5 after it, and the one-breath question still answered for the 4 voices that wake him. A question of one very short word, over within 0.4 s of the wake, now gets the listening sound instead of an answer. Not measured with Darren's voice.
  - The detector misses the voice "Rishi" in one breath (score 0.32): that is the model, not this ticket. The threshold waits for the evening with the TV.
