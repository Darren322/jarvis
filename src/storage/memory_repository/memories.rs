use rusqlite::{OptionalExtension, TransactionBehavior, params, params_from_iter};

use crate::storage::chunking::conversation_text;
use crate::storage::deleted_conversations::HIDDEN_SOURCES;
use crate::storage::sqlite_vec::{EMBEDDING_DIMENSIONS, vector_blob};
use crate::storage::{
    MemoryId, MemoryKind, MemoryRepository, MemoryStats, MemorySummary, RecalledMemory, SourceId,
    SourceKind, Speaker, StorageError,
};

const MAX_LIST_ITEMS: usize = 50;
const MAX_SEARCH_RESULTS: usize = 50;
/// The largest `k` sqlite-vec 0.1.6 takes.
const MAX_VECTOR_NEIGHBOURS: i64 = 4096;
const MAX_EMBEDDING_PAGE: usize = 32;

/// How many memories the selected rows are to Darren: the two sides of an
/// exchange, however many chunks, are one; every other row is its own.
pub(super) const LISTED_MEMORIES: &str = "COUNT(*) FILTER (WHERE conversation_text IS NULL)
    + COUNT(DISTINCT source_id) FILTER (WHERE conversation_text IS NOT NULL)";

impl MemoryRepository {
    /// Lists the newest memories, optionally filtered by a case-insensitive
    /// substring. A conversation is listed once: as its exchange when it still
    /// has one, else as Darren's words, and with a filter as the chunk that
    /// matches, so that what only Jarvis said can still be found and forgotten.
    pub(crate) async fn list_memories(
        &self,
        query: Option<String>,
        limit: usize,
    ) -> Result<Vec<MemorySummary>, StorageError> {
        let limit = limit.clamp(1, MAX_LIST_ITEMS) as i64;
        let memories = self
            .connection
            .call(move |connection| {
                let mut statement = connection.prepare(&format!(
                    "SELECT id, source_id, kind, text FROM (
                         SELECT id, source_id, kind, text, created_at_unix_ms,
                                ROW_NUMBER() OVER (
                                    PARTITION BY CASE WHEN conversation_text IS NULL
                                                      THEN id ELSE -source_id END
                                    ORDER BY conversation_text IS 'exchange' DESC, id
                                ) AS place
                         FROM memories
                         WHERE (?1 IS NULL OR instr(lower(text), lower(?1)) > 0)
                           AND source_id NOT IN {HIDDEN_SOURCES}
                     )
                     WHERE place = 1
                     ORDER BY created_at_unix_ms DESC, id DESC LIMIT ?2"
                ))?;
                statement
                    .query_map(params![query, limit], |row| {
                        Ok(MemorySummary {
                            id: MemoryId(row.get(0)?),
                            source_id: SourceId(row.get(1)?),
                            kind: MemoryKind::from_sql(&row.get::<_, String>(2)?)?,
                            text: row.get(3)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .await?;
        Ok(memories)
    }

    pub(crate) async fn stats(
        &self,
        embedding_model: &'static str,
    ) -> Result<MemoryStats, StorageError> {
        let stats = self
            .connection
            .call(move |connection| {
                let count = |sql: &str, params: &[&dyn rusqlite::ToSql]| {
                    connection
                        .query_row(sql, params, |row| row.get::<_, i64>(0))
                        .map(|count| count.max(0) as usize)
                };
                Ok(MemoryStats {
                    memories: count(
                        &format!(
                            "SELECT {LISTED_MEMORIES} FROM memories
                             WHERE source_id NOT IN {HIDDEN_SOURCES}"
                        ),
                        &[],
                    )?,
                    pending_embeddings: count(
                        &format!(
                            "SELECT COUNT(*) FROM memories
                             WHERE embedding_model IS NOT ?1 AND source_id NOT IN {HIDDEN_SOURCES}"
                        ),
                        &[&embedding_model],
                    )?,
                    conversation_sources: count(
                        &format!(
                            "SELECT COUNT(*) FROM sources s
                             WHERE s.kind = 'conversation' AND s.state = 'active'
                               AND s.id NOT IN {HIDDEN_SOURCES}
                               AND EXISTS (SELECT 1 FROM memories m WHERE m.source_id = s.id)"
                        ),
                        &[],
                    )?,
                    import_sources: count(
                        "SELECT COUNT(*) FROM sources WHERE kind = 'import' AND state = 'active'",
                        &[],
                    )?,
                })
            })
            .await?;
        Ok(stats)
    }

    /// Oldest memories without a vector from `embedding_model`.
    pub(crate) async fn pending_embeddings(
        &self,
        embedding_model: &'static str,
        limit: usize,
    ) -> Result<Vec<(MemoryId, String)>, StorageError> {
        let limit = limit.clamp(1, MAX_EMBEDDING_PAGE) as i64;
        let pending = self
            .connection
            .call(move |connection| {
                let mut statement = connection.prepare(&format!(
                    "SELECT id, text FROM memories
                     WHERE embedding_model IS NOT ?1 AND source_id NOT IN {HIDDEN_SOURCES}
                     ORDER BY id LIMIT ?2"
                ))?;
                statement
                    .query_map(params![embedding_model, limit], |row| {
                        Ok((MemoryId(row.get(0)?), row.get(1)?))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .await?;
        Ok(pending)
    }

    /// Stores one vector. Returns `false` when the memory, or its conversation,
    /// was deleted while it was being embedded, in which case nothing is written.
    pub(crate) async fn store_embedding(
        &self,
        id: MemoryId,
        embedding_model: &'static str,
        vector: Vec<f32>,
    ) -> Result<bool, StorageError> {
        if vector.len() != EMBEDDING_DIMENSIONS {
            return Err(StorageError::InvalidInput(
                "embedding has the wrong dimensions",
            ));
        }
        let blob = vector_blob(&vector);
        let stored = self
            .connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let is_exchange: Option<bool> = transaction
                    .query_row(
                        &format!(
                            "UPDATE memories SET embedding_model = ?2
                             WHERE id = ?1 AND source_id NOT IN {HIDDEN_SOURCES}
                             RETURNING conversation_text IS 'exchange'"
                        ),
                        params![id.0, embedding_model],
                        |row| row.get(0),
                    )
                    .optional()?;
                if let Some(is_exchange) = is_exchange {
                    transaction.execute("DELETE FROM memory_vectors WHERE rowid = ?1", [id.0])?;
                    transaction.execute(
                        "INSERT INTO memory_vectors (rowid, embedding, is_exchange)
                         VALUES (?1, ?2, ?3)",
                        params![id.0, blob, is_exchange],
                    )?;
                }
                transaction.commit()?;
                Ok(is_exchange.is_some())
            })
            .await?;
        Ok(stored)
    }

    /// Drops every vector so the idle pass re-embeds all memories.
    pub(crate) async fn reset_embeddings(&self) -> Result<usize, StorageError> {
        let reset = self
            .connection
            .call(|connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                transaction.execute("DELETE FROM memory_vectors", [])?;
                let reset = transaction.execute(
                    "UPDATE memories SET embedding_model = NULL WHERE embedding_model IS NOT NULL",
                    [],
                )?;
                transaction.commit()?;
                Ok(reset)
            })
            .await?;
        Ok(reset)
    }

    /// BM25-ranked ids for an FTS5 `MATCH` expression, best first. Exchange
    /// memories alone for [`Speaker::Jarvis`], and never one for
    /// [`Speaker::Darren`].
    pub(crate) async fn search_keyword(
        &self,
        fts_query: String,
        speaker: Speaker,
        limit: usize,
    ) -> Result<Vec<MemoryId>, StorageError> {
        let limit = limit.clamp(1, MAX_SEARCH_RESULTS) as i64;
        let exchanges = speaker == Speaker::Jarvis;
        let ids = self
            .connection
            .call(move |connection| {
                let mut statement = connection.prepare(&format!(
                    "SELECT m.id FROM memories_fts
                     JOIN memories m ON m.id = memories_fts.rowid
                     WHERE memories_fts MATCH ?1 AND (m.conversation_text IS 'exchange') = ?3
                       AND m.source_id NOT IN {HIDDEN_SOURCES}
                     ORDER BY memories_fts.rank LIMIT ?2"
                ))?;
                statement
                    .query_map(params![fts_query, limit, exchanges], |row| {
                        Ok(MemoryId(row.get(0)?))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .await?;
        Ok(ids)
    }

    /// Nearest memories by cosine similarity, best first, exchange memories or
    /// not as in [`Self::search_keyword`]. The others are left out inside the KNN,
    /// so they take none of its `limit` places. Vectors from another embedding
    /// model are ignored until they are re-embedded.
    ///
    /// The memories of a deleted conversation that is not yet erased are still in
    /// the vector table, so the KNN asks for that many more.
    pub(crate) async fn search_vector(
        &self,
        vector: Vec<f32>,
        embedding_model: &'static str,
        speaker: Speaker,
        limit: usize,
    ) -> Result<Vec<(MemoryId, f32)>, StorageError> {
        if vector.len() != EMBEDDING_DIMENSIONS {
            return Err(StorageError::InvalidInput(
                "embedding has the wrong dimensions",
            ));
        }
        let limit = limit.clamp(1, MAX_SEARCH_RESULTS) as i64;
        let blob = vector_blob(&vector);
        let exchanges = speaker == Speaker::Jarvis;
        let hits = self
            .connection
            .call(move |connection| {
                let hidden: i64 = connection.query_row(
                    &format!("SELECT COUNT(*) FROM memories WHERE source_id IN {HIDDEN_SOURCES}"),
                    [],
                    |row| row.get(0),
                )?;
                let nearest = limit.saturating_add(hidden).min(MAX_VECTOR_NEIGHBOURS);
                let mut statement = connection.prepare(&format!(
                    "WITH nearest AS (
                        SELECT rowid, distance FROM memory_vectors
                        WHERE embedding MATCH ?1 AND k = ?2 AND is_exchange = ?4
                     )
                     SELECT n.rowid, n.distance FROM nearest n
                     JOIN memories m ON m.id = n.rowid AND m.embedding_model = ?3
                     WHERE m.source_id NOT IN {HIDDEN_SOURCES}
                     ORDER BY n.distance LIMIT ?5"
                ))?;
                let values = params![blob, nearest, embedding_model, exchanges, limit];
                statement
                    .query_map(values, |row| {
                        let distance: f64 = row.get(1)?;
                        // Vectors are L2-normalized, so cosine = 1 - d^2 / 2.
                        Ok((
                            MemoryId(row.get(0)?),
                            (1.0 - distance * distance / 2.0) as f32,
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .await?;
        Ok(hits)
    }

    /// Those of `listed` that are still what they were. One of a deleted
    /// conversation is not, and once that is erased its id can name another memory.
    pub(crate) async fn still_there(
        &self,
        listed: Vec<MemorySummary>,
    ) -> Result<Vec<MemorySummary>, StorageError> {
        if listed.is_empty() {
            return Ok(listed);
        }
        let there = self
            .connection
            .call(move |connection| {
                let mut statement = connection.prepare(&format!(
                    "SELECT 1 FROM memories WHERE id = ?1 AND source_id = ?2 AND text = ?3
                       AND source_id NOT IN {HIDDEN_SOURCES}"
                ))?;
                let mut there = Vec::with_capacity(listed.len());
                for memory in listed {
                    if statement.exists(params![memory.id.0, memory.source_id.0, memory.text])? {
                        there.push(memory);
                    }
                }
                Ok::<_, rusqlite::Error>(there)
            })
            .await?;
        Ok(there)
    }

    /// Loads the listed memories that still exist, with source provenance. An
    /// exchange memory comes with its whole exchange, read from the turn: a long
    /// one is stored in chunks, and the matching one may not hold the reply.
    pub(crate) async fn hydrate(
        &self,
        ids: Vec<MemoryId>,
    ) -> Result<Vec<RecalledMemory>, StorageError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let memories = self
            .connection
            .call(move |connection| {
                let placeholders = vec!["?"; ids.len()].join(", ");
                let mut statement = connection.prepare(&format!(
                    "SELECT m.id, m.source_id, s.kind, s.display_name, s.created_at_unix_ms,
                            m.kind, m.text, t.user_text, t.assistant_text
                     FROM memories m JOIN sources s ON s.id = m.source_id
                     LEFT JOIN turns t
                       ON t.id = s.turn_id AND m.conversation_text = 'exchange'
                     WHERE m.id IN ({placeholders}) AND s.state = 'active'
                       AND s.id NOT IN {HIDDEN_SOURCES}"
                ))?;
                statement
                    .query_map(params_from_iter(ids.iter().map(|id| id.0)), |row| {
                        let user: Option<String> = row.get(7)?;
                        let reply: Option<String> = row.get(8)?;
                        let (text, exchange_user_text) = match user.zip(reply) {
                            Some((user, reply)) => (
                                conversation_text(&user, &reply),
                                Some(user.trim().to_owned()),
                            ),
                            None => (row.get(6)?, None),
                        };
                        Ok(RecalledMemory {
                            id: MemoryId(row.get(0)?),
                            source_id: SourceId(row.get(1)?),
                            source_kind: SourceKind::from_sql(&row.get::<_, String>(2)?)?,
                            source_name: row.get(3)?,
                            source_created_at_unix_ms: row.get(4)?,
                            kind: MemoryKind::from_sql(&row.get::<_, String>(5)?)?,
                            text,
                            exchange_user_text,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .await?;
        Ok(memories)
    }
}
