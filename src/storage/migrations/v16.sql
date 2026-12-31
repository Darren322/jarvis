CREATE TABLE limit_notes (
    fact_id INTEGER PRIMARY KEY REFERENCES facts(id) ON DELETE CASCADE,
    avoid TEXT NOT NULL,
    remind TEXT NOT NULL
);
PRAGMA user_version = 16;
