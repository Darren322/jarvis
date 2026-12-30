# 03: The backup on the screen

Status: ready-for-human (live since 2026-12-30, `2a809de`; Darren tries it)
Blocked by: memory-quality 11 (the same protocol and command files)
Assignee: Claude (Rust: Sonnet agent. Screen: Opus agent)
Owns (Rust): crates/orb-protocol/**, src/config/**, src/features/{stats,control}/**, src/interfaces/cli/**, src/app.rs, their tests
Owns (screen): ui/**
Traces to: docs/agents/pi.md (`/mnt/photos/jarvis`), scripts/pi/backup.py

Darren, 2026-12-30: "make sure jarvis and i can also see the backup on the ui".

**What to build:** the Stats page shows when Jarvis's database and Darren's private files were last copied to the other disk, and how full the USB disk is. Asked about it, Jarvis says it.

## The message
Two optional objects in `stats`, left out when the setting is not there (his Mac, a Pi without the disk):

```json
"backup":{"database":{"state":"fine","last":"Today, 3:30 AM","copies":12},
          "files":{"state":"old","last":"Monday 28 December, 3:30 AM","copies":12}},
"disk":{"available_bytes":970662608896,"total_bytes":983349346304}
```

- `state`: `fine` (the newest copy is at most 26 hours old), `old`, `none` (no copy yet) or `unreadable` (the disk is gone or does not answer). `last` is left out for the last two; `copies` is 0 to 30, left out for `unreadable`. `last` is Jarvis's words, at most 40 characters.
- `disk` is left out when it cannot be read.

## Rules
- **What it says comes from the copies themselves,** their names and times, not from a note that the job ran. Only the names `scripts/pi/backup.py` gives count; a `.part` does not.
- The folders come from one new setting, `JARVIS_BACKUP_DISK` (such as `/mnt/photos`), checked to be another disk than the database's. Nothing in Immich's folder is listed or read.
- Read when the page opens and once a minute while it shows, off the async threads, with a named timeout: a dying USB disk can hang a read. At most one read runs at a time, also after a timeout.
- "When was the last backup", "is my backup okay", "are my backups working", "show me the backup" and `/backup` open the Stats page and say it, without the model: "The last backup was today at 3:30 AM, sir. Both copies are fine." An old, missing or unreadable one is said first and plainly.
- An `old`, `none` or `unreadable` one is told apart in words, not by colour alone.
- Nothing the model sees changes. That he speaks up by himself when a backup is old belongs to speaks-first 06 and the Alerts page (07).

## Acceptance criteria
- [x] A table of folders and times to states: 26 hours and one second more, none, only a `.part`, a strange name, no disk, the same disk.
- [x] A read that hangs leaves the rest of the Stats page alive and says `unreadable`.
- [x] Each phrase and its nearest other sentence.
- [x] The Stats page still fits 800 x 480 beside timers, with pictures: fine, old, none, unreadable, without the setting.
- [x] `scripts/verify.sh` passes.
- [x] On the Pi: the page shows the real copy of the night.

## Comments
- 2026-12-30: both halves are joined; 1,536 Rust tests in the main crate and 1,499 UI tests pass. The files' copies are dated by their change time, as rsync gives a copy the times of its source. A disk that hangs costs the question about 5 s and the page nothing.
- The newest reading is kept between openings and judged anew for each message, so the page does not change its layout after it opens.
- Live 2026-12-30: the page shows the first copy (3:25 PM, both fine) and the USB disk. `JARVIS_BACKUP_DISK=/mnt/photos` is in `.env`. The first copy by the timer comes at 03:30 on 2026-12-31. Going back needs `~/jarvis-aa8cd8a.bak` and `~/jarvis-ui-dist-aa8cd8a.bak`; the schema did not change (13).
- 2026-12-30: Darren's first try failed. Speech-to-text wrote "That was the last backup." and "I see when was the last backup.", which matched no phrase, so Gemma answered that it knows nothing of backups. A line of at most 8 words that ends in one of the phrases, or in "last backup" or "latest backup", is now the question. "Remember that ..." and "forget ..." are read first.
