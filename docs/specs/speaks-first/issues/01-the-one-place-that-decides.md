# 01: The one place that decides

Status: done (live since 2026-12-30 01:06, `fbb818f`; it is heard through 02 and 03)
Stories: US1, US2, US3, US4
Blocked by: None
Assignee: Claude (coordinator)
Owns: src/features/unasked/**, src/storage/unasked/**, src/storage/schema.rs, src/storage/migrations/v11.sql, src/storage/mod.rs, src/features/mod.rs, src/features/panel/mod.rs, src/interfaces/cli/repl/mod.rs, src/app.rs, their tests
Traces to: S4, S6, S7, P3, P5

**What to build:** the place that decides when Jarvis says something unasked. It has nothing to say yet.

## Rules
- Each topic has one producer, which publishes its whole list. A new list replaces the old one, so what no longer holds is never said (P2).
- Nothing is chosen ahead of time: the choice is made when Jarvis is idle, from the lists as they are then. Typed input, a tap, an announcement and a timer all go first.
- A thing is said only between `from` and `until`. Ten minutes lie between two unasked sentences, also after a restart; `Urgency::Near` skips that wait.
- From midnight to 8:00 nothing is said. It is shown once, and said after 8:00 if it still matters.
- It is stored as said before it is spoken: after a crash it may be lost, but it is never said twice.
- What is stored is the key and the time, never the sentence or a title.
- Without the archive, or when saving fails, it still works, and remembers only until a restart.

## Acceptance criteria
- [x] 23:59 speaks, 0:00 does not, 7:59 does not, 8:00 does, in the local time zone.
- [x] Ten minutes less a millisecond waits; ten minutes speaks; `Near` speaks at once.
- [x] A thing is said at `from`, and not at `until`.
- [x] A thing that is withdrawn while Jarvis answers is not said after the answer.
- [x] After a restart a said thing stays said, and one only shown at night is still said.
- [x] A version 10 database with rows opens as version 11 with all of them.

## Comments

- 2026-12-29 (coordinator): built in the main checkout, uncommitted. Fmt, clippy, all Rust tests (1245 in the main crate), UI typecheck, lint and 1153 UI tests pass; the new tests ran 20 times. Breaking the ten minutes, the hour and the end of a thing by one each failed a test. Schema is 11: back up the database before the Pi.
  - Shown at night, a Panel stays until the thing is over or somebody touches it, then it goes after the usual time.
  - A sentence is chosen at most 10 seconds after its time.
  - Not proven here: the real screen and voice on the Pi.
