# 01: Store turn reports

Status: ready-for-agent
Stories: US1
Blocked by: memory-quality 03
Assignee: unassigned
Owns: `src/storage/{schema,archive,mod}.rs`, `src/storage/turn_reports.rs` (new), `src/storage/migrations/v9.sql` (new), and the tests that mirror them
Traces to: D1 to D6

**Answered by Darren on 2026-12-28:** yes to P1.

**What to build:** schema v9 with the two tables, storage's own report types, `append_turn` saving the report in the turn's transaction, an update that sets first audio by turn id, and the two reads `/report` needs. Storage never imports `RunReport` from features.

Decide with memory-quality 03: if its v8 is not wanted (its P1), this becomes v8.

## Acceptance criteria
- [ ] The version before migrates with its turns untouched, and old turns simply have no report.
- [ ] A turn and its report are saved together or not at all.
- [ ] Every value that can be unobserved reads back as unobserved, not 0.
- [ ] Setting first audio twice, or for a turn with no report, changes nothing else and is not an error.
- [ ] Averages leave out unobserved values and return the number counted: tested with 0, 1, 50 and 51 answers.
- [ ] `scripts/verify.sh` passes.

## Comments
