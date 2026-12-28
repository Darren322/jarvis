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
