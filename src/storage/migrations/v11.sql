CREATE TABLE unasked_told (
    key TEXT NOT NULL,
    how TEXT NOT NULL CHECK (how IN ('said', 'shown')),
    at_unix_ms INTEGER NOT NULL,
    PRIMARY KEY (key, how)
);
PRAGMA user_version = 11;
