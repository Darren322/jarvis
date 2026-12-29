# 05: Check it on Darren's data and deploy

Status: ready-for-human
Stories: US1, US2, US3, US5
Blocked by: 01, 02, 03, 04, 06
Assignee: unassigned
Owns: this file

**Darren's OK, 2026-12-28:** "pls redeploy so i cld test at the end". Deploy to the 8 GB Pi and restart Jarvis once the tickets are integrated and the check on the copy passes. The coordinator makes the backup first. `dev` is still not pushed.

**What to do:** run the example sentences with a scratch build on a copy of Darren's database, then deploy. The "said earlier" lines are typed into the copy, never into the real database.

## Acceptance criteria
- [x] The migration runs on the copy; counts of sources, imports, facts and links match before and after.
- [ ] Every example sentence gives the expected answer because the search found it: check what was recalled, since the facts list can hold the same thing and hide a failed search.
- [x] The regular 22-question model check passes.
- [x] `data/jarvis.sqlite3` is backed up on the Pi before the new binary opens it: an older binary refuses schema v8, so going back needs the backup.
- [x] The idle passes finish embedding the rebuilt memories (`/memory status`).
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
- 2026-12-28: second pass, with ticket 06 and turn-reports 03 in. **Not deployed: M1 fails, so it waits for Darren's yes.**
  - M2, M3, M4 and M5 pass, judged by what was recalled. M1 still leaves out the newest statement about the sister.
  - The deployed program (`ab264ef`), asked M1, M2, M4 and M5 on a copy: M1 also leaves it out and recalls two old question-and-answer pairs instead; M2 answers "I do not recall where you parked"; M4 recalls nothing and says it has no memory of past conversations; M5 recalls an unrelated exchange. So M1 is a remaining gap, not a regression.
  - The regular 22 questions pass: 14 on a copy of the database, 8 on an empty one. The right tool ran each time one was needed, and none ran for the jokes and the goodbye.
  - Migration from v7 to v9 on a fresh copy (`e4d8e1d`): turns 456, sources 454, links 2,180, facts 5 and timers 3 unchanged; 432 memories became 429 exchanges and 429 of Darren's words; integrity ok, no foreign-key errors.
  - `/report` matched the `Run diagnostics` lines of the same answer. First audio is still unchecked: the check ran without speech.
  - The deploy steps are in `notes/deploy_2026-12-28.sh`. The service has no keyboard, so embedding starts only after the first spoken sentence.
- 2026-12-28: Darren said "yes redeploy", knowing M1 fails. `e4d8e1d` is deployed on the 8 GB Pi with `notes/deploy_2026-12-28.sh`: the service is active with no restarts, port 8765 listens, the database is at v9 with 456 turns, 5 facts and 3 timers as before. Backups: `~/jarvis-ab264ef.bak` and `data/jarvis.sqlite3.bak-2026-12-28`, to be restored together. Left: his first sentence starts the embedding of 429 memories, his voice check, and first audio in `/report` against the journal.
- 2026-12-29 (Claude): Darren has not spoken to Jarvis since the deploy: still 456 turns, no turn reports, and 429 memories without a vector. So the embedding and his voice check are still open. First audio in `/report` is checked (turn-reports 03).
- 2026-12-29 (Claude): Darren has talked to Jarvis since the deploy (473 turns). All 878 memories have a vector, none is waiting. Left: his voice check of a memory sentence.
