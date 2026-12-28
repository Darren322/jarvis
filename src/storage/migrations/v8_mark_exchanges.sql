ALTER TABLE memories ADD COLUMN conversation_text TEXT
    CHECK (conversation_text IN ('user', 'exchange'));
UPDATE memories SET conversation_text = 'exchange'
    WHERE kind = 'excerpt' AND source_id IN (
        SELECT id FROM sources WHERE kind = 'conversation' AND state = 'active'
    );
