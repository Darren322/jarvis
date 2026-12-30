# 22: Hearing nothing is not a sentence

Status: ready-for-human (live since 2026-12-30 01:06, `fbb818f`; Darren makes a silent recording)
Stories: US1
Blocked by: None
Assignee: Claude (Sonnet agent)
Owns: src/clients/speech_to_text.rs, tests/unit/clients/speech_to_text_tests.rs

Seen on the Pi (handoff of 2026-12-29): with nothing said, Whisper writes "Thanks for watching!" or "you", and Jarvis answers it.

**What to build:** a transcript that is exactly one of the phrases Whisper is known to make up from silence counts as `Transcript::Nothing`, so Darren gets the usual "didn't catch that".

## Rules
- The whole transcript has to match, ignoring case, spaces and closing punctuation. "Thanks for watching the kids" and "you there?" stay.
- The list holds only the two phrases that were seen. "Thank you" and "bye" are not on it: Darren says those.

## Acceptance criteria
- [x] Both phrases, in several spellings, are `Nothing`; a longer sentence that contains one is `Text`.
- [x] "Thank you." is `Text`.

## Comments

- 2026-12-29 (coordinator): an agent built it; reviewed and joined, uncommitted. "You?" alone now counts as nothing heard. Real silence can only be tried on the Pi.
