CREATE TABLE wake_word_switch (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    is_on INTEGER NOT NULL CHECK (is_on IN (0, 1))
);
PRAGMA user_version = 12;
