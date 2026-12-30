CREATE TABLE alerts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    key TEXT NOT NULL UNIQUE,
    kind TEXT NOT NULL CHECK (kind IN ('event', 'summary', 'timer', 'notice')),
    text TEXT NOT NULL,
    aloud TEXT NOT NULL,
    at_unix_ms INTEGER NOT NULL,
    seen INTEGER NOT NULL DEFAULT 0
);
PRAGMA user_version = 14;
