# 02: One owner of the microphone

Status: ready-for-human (live since 2026-12-30 14:32, `2179945`; what is left with Darren is in the spec)
Stories: US1
Blocked by: None
Assignee: Claude (Sonnet agent, effort high)
Owns: src/features/listening/**, tests/unit/features/listening/**
Traces to: W1, W2, W3, W8

**What to build:** the recorder program can run all the time under one owner, which keeps the last two seconds in memory. A recording and an observer (the detector of 03) read from it. Without the owner a recording works as today.

## Rules
- One `arecord` at a time. While the owner runs, a recording does not start a second one, which the microphone would refuse.
- The sound stays in memory. More than two seconds old it is overwritten, unless a recording holds it.
- A recording may begin in the past, at most two seconds back, so that a question said in one breath with the name is whole (K1). One started by a tap begins now, as today.
- Length limits, the end of speech and the level meter work the same from both sources. The past part counts for the 15 seconds.
- The recorder ending or failing is told to its users: a recording under way ends as it does today, and the owner starts it again after a named pause that grows to a named limit. No warning per try.
- The owner can be stopped and started again (the switch of 05). Stopped, no recorder runs.
- No observer can slow the reading down. One that falls behind is told that it lost sound.

## Acceptance criteria
- [x] The last two seconds are kept to the byte: 2 s is there, one sample more is not.
- [x] A recording from the past and the present has no gap and no doubled sample.
- [x] During a recording no second recorder starts; without the owner one does.
- [x] A recorder that dies is started again with growing pauses, and works afterwards.
- [x] Stopped, or dropped, no recorder process is left.

## Comments

- 2026-12-30 (coordinator): an agent built it; reviewed and joined, uncommitted. Nothing runs it until 04. 24 new tests, the listening and loop tests 20 times; 18 rules broken one at a time, all caught but one: that a stopped recorder is reaped before the owner returns, which looks the same to a test as the kill on drop.
  - The owner tries again after 0.5 s, doubling to 30 s, with one warning per outage. Five seconds without sound count as a failure.
  - Stopping can take up to 5 s if the recorder closed its output and does not exit.
  - For 04: a tap with the owner running can record the end of the cue, and a name in the past part arms the end-of-speech rule.
  - Only the Pi can show: hours of `arecord` on the real microphone, an unplugged one coming back, and the processor it takes.
