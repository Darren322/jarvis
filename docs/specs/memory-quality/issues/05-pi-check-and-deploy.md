# 05: Check it on Darren's data and deploy

Status: ready-for-agent
Stories: US1, US2, US3, US5
Blocked by: 01, 02, 03, 04, 06
Assignee: unassigned
Owns: this file

**Darren's OK, 2026-12-28:** "pls redeploy so i cld test at the end". Deploy to the 8 GB Pi and restart Jarvis once the tickets are integrated and the check on the copy passes. The coordinator makes the backup first. `dev` is still not pushed.

**What to do:** run the example sentences with a scratch build on a copy of Darren's database, then deploy. The "said earlier" lines are typed into the copy, never into the real database.

## Acceptance criteria
- [ ] The migration runs on the copy; counts of sources, imports, facts and links match before and after.
- [ ] Every example sentence gives the expected answer because the search found it: check what was recalled, since the facts list can hold the same thing and hide a failed search.
- [ ] The regular 22-question model check passes.
- [ ] `data/jarvis.sqlite3` is backed up on the Pi before the new binary opens it: an older binary refuses schema v8, so going back needs the backup.
- [ ] The idle passes finish embedding the rebuilt memories (`/memory status`).
- [ ] Darren checks one of his sentences by voice.

## Comments

- 2026-12-28: first pass of the example sentences on the 8 GB Pi, on a migrated and fully indexed copy of the database, with a scratch build of `cf2ea9b` (before ticket 06). Judged by what the search handed the model, not only by the answer. Script: `notes/memory_check_2026-12-28.py`.
  - M2 passes: "I parked on level 4" is the only memory recalled, and the answer says level 4.
  - M3 passes: nothing recalled, and the answer says no appointment was mentioned.
  - M5 passes: the earlier question "Where did I park?" is not recalled.
  - M1 does not pass on this copy: two older statements about sisters take both places and "My sister is moving to Perth in March" is left out. Waiting until it was embedded, and noted as a fact, did not change that.
  - Raising `MAX_CONTEXT_DOCUMENTS` from 2 to 6 was tried, two runs each. The Perth memory was then recalled, fifth of five, but the answer still left it out, and the first text took 7.3 s instead of 3.2 s. The limit stays 2. Preferring newer statements is an open question for Darren.
  - Indexing the 429 new memories took 12 s. It starts only after the first line is handled, so a search just after the upgrade can run on keywords alone.
  - Still to run: M4 and a repeat of all five once 06 is in, and the regular questions.
