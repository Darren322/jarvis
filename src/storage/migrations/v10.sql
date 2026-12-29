CREATE TABLE board_moves (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    card TEXT NOT NULL UNIQUE,
    place TEXT NOT NULL CHECK (place IN ('todo', 'doing', 'waiting', 'done', 'bin')),
    file_said TEXT NOT NULL
);
CREATE TABLE board_ticks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    card TEXT NOT NULL,
    check_text TEXT NOT NULL,
    met INTEGER NOT NULL CHECK (met IN (0, 1)),
    UNIQUE (card, check_text)
);
PRAGMA user_version = 10;
