CREATE TABLE turn_reports (
    turn_id INTEGER PRIMARY KEY REFERENCES turns(id),
    kind TEXT NOT NULL CHECK (kind IN ('prompt', 'reminder')),
    total_ms INTEGER NOT NULL,
    searched_memory INTEGER NOT NULL CHECK (searched_memory IN (0, 1)),
    tool_name TEXT,
    tool_outcome TEXT
        CHECK (tool_outcome IN ('incomplete', 'success', 'error', 'refused', 'skipped')),
    tool_ms INTEGER,
    first_audio_ms INTEGER,
    CHECK ((tool_name IS NULL) = (tool_outcome IS NULL)),
    CHECK (tool_outcome IS NOT NULL OR tool_ms IS NULL)
);
CREATE TABLE turn_report_stages (
    turn_id INTEGER NOT NULL REFERENCES turn_reports(turn_id),
    stage INTEGER NOT NULL,
    elapsed_ms INTEGER,
    first_text_ms INTEGER,
    input_tokens INTEGER,
    cached_input_tokens INTEGER,
    output_tokens INTEGER,
    PRIMARY KEY (turn_id, stage)
);
PRAGMA user_version = 9;
