CREATE TABLE code_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    turn_id INTEGER UNIQUE REFERENCES turns(id),
    created_at_unix_ms INTEGER NOT NULL,
    model TEXT,
    requests INTEGER,
    elapsed_ms INTEGER,
    input_tokens INTEGER,
    output_tokens INTEGER
);
CREATE TABLE code_run_files (
    run_id INTEGER NOT NULL REFERENCES code_runs(id),
    path TEXT NOT NULL,
    PRIMARY KEY (run_id, path)
);
-- A turn without a report, after the first turn with one, was a code question.
INSERT INTO code_runs (turn_id, created_at_unix_ms)
SELECT t.id, t.created_at_unix_ms
FROM turns t
WHERE t.id > (SELECT MIN(turn_id) FROM turn_reports)
  AND NOT EXISTS (SELECT 1 FROM turn_reports r WHERE r.turn_id = t.id)
ORDER BY t.id;
PRAGMA user_version = 13;
