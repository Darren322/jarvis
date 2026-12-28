CREATE TEMP TABLE vectors_before_v8 AS
    SELECT rowid AS memory_id, embedding FROM memory_vectors;
DROP TABLE memory_vectors;
CREATE VIRTUAL TABLE memory_vectors USING vec0(embedding float[384], is_exchange boolean);
INSERT INTO memory_vectors (rowid, embedding, is_exchange)
    SELECT v.memory_id, v.embedding, m.conversation_text IS 'exchange'
    FROM vectors_before_v8 v JOIN memories m ON m.id = v.memory_id;
DROP TABLE vectors_before_v8;
PRAGMA user_version = 8;
