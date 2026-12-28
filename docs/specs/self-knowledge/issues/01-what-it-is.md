# 01: A true, fixed text about itself

Status: in-progress
Stories: US1
Blocked by: nothing
Assignee: Claude (the wording is measured on the Pi)
Owns: `src/features/assistant/preamble.txt` and its tests
Traces to: Q1

**The problem:** asked on 2026-12-29 what it runs on, Jarvis said "a sophisticated architecture". Asked what it sends to the internet, it said that it "only send[s] what is necessary". Both are made up.

**What to build:** at most about 120 tokens in the system prompt: the two Pis, the models that run on them, that the microphone, voice and memory stay at home, and the one thing that goes to the internet (the calendar, only if it is switched on). It costs nothing per question, because the start of the prompt is cached.

## Acceptance criteria
- [ ] Six questions get true answers on the Pi, with Darren's facts and with an empty database: what it runs on, which model it is, whether it needs the internet, what it sends to the internet, whether it is always listening, who made it.
- [x] At most 120 tokens, by Gemma's own tokenizer.
- [ ] The full model check passes, and `scripts/verify.sh` too.

## Comments
- 2026-12-29: four texts measured on the Pi by Claude, by replaying Jarvis's real request (`self_probe.py`), 8 to 10 questions each.
  - The chosen text is 111 tokens by Gemma's own count. All ten answers were true with an empty database.
  - The first text (99 tokens) was right in 7 of 8, with and without Darren's facts: it put Whisper on the wrong Pi.
  - A text that began "What you are, for when the user asks" and ended with "say you are not sure" was much worse: "I am always listening" and "I was built by Google DeepMind".
  - **When the cloud gateway is built (code-questions), this text has to change with it:** it says that only the calendar uses the internet.
