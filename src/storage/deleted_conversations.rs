//! Deleting a past conversation (sessions 05): a mark that hides it at once and
//! can be taken away again, and the erase that removes its words for good.
//!
//! The mark changes nothing else: the reads leave a marked conversation out, so
//! taking the mark away puts everything back. The erase deletes the rows in one
//! transaction and then rewrites the file, since SQLite, FTS5 and sqlite-vec all
//! leave deleted text or vectors behind. The marked `sessions` row goes last, so
//! an erase that was stopped is finished by the next one.

use std::collections::HashSet;

use rusqlite::{
    Connection as SqliteConnection, OptionalExtension, Transaction, TransactionBehavior, params,
};
use tokio::sync::watch;

use super::SessionId;
use super::conversations::{listed_ids, listed_title};
use super::error::StorageError;
use super::memory_repository::MemoryRepository;
use super::time::unix_time_ms;

/// The sources of the conversations marked as deleted, as a subquery for
/// `source_id NOT IN`. `CROSS JOIN` keeps SQLite starting at the few marked
/// sessions.
pub(super) const HIDDEN_SOURCES: &str = "(SELECT s.id FROM sessions d
    CROSS JOIN turns t ON t.session_id = d.id
    CROSS JOIN sources s ON s.turn_id = t.id
    WHERE d.deleted_at_unix_ms IS NOT NULL)";

/// The turns of the conversations marked as deleted, as a subquery.
const MARKED_TURNS: &str = "(SELECT t.id FROM sessions d
    CROSS JOIN turns t ON t.session_id = d.id
    WHERE d.deleted_at_unix_ms IS NOT NULL)";

/// What asking to mark several conversations at once came to (sessions 08).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum MarkingAll {
    /// `ids` are hidden, and can be put back until the erase. `listed` of them
    /// were on the list; with none of those left nothing is marked. The others
    /// are the older ones the list leaves out.
    Marked { ids: Vec<SessionId>, listed: usize },
    /// One of them is the one going on, so none is marked.
    Present,
}

/// What asking to mark a conversation came to. Only `Marked` changes anything.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Marking {
    /// It is hidden, and can be put back until the erase. It is listed by `title`.
    Marked { title: String },
    /// It is the one going on, which has to end first.
    Present,
    /// There is none by that id on the list.
    Gone,
}

impl MemoryRepository {
    /// Marks a conversation as deleted: from now on no search, list, count,
    /// embedding or noting pass reads it, and nothing can be added to it.
    ///
    /// `present` is [`ConversationsRepository::present`](super::ConversationsRepository::present).
    /// It is read on the SQLite worker, which also changes it, so no conversation
    /// is marked while it is the present one or about to be.
    pub(crate) async fn mark_conversation_deleted(
        &self,
        id: SessionId,
        present: watch::Receiver<Option<SessionId>>,
    ) -> Result<Marking, StorageError> {
        let now = unix_time_ms()?;
        let marking = self
            .connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let Some(title) = listed_title(&transaction, id).optional()? else {
                    return Ok(Marking::Gone);
                };
                if *present.borrow() == Some(id) {
                    return Ok(Marking::Present);
                }
                transaction.execute(
                    "UPDATE sessions SET deleted_at_unix_ms = ?2 WHERE id = ?1",
                    params![id.0, now],
                )?;
                transaction.commit()?;
                Ok::<_, rusqlite::Error>(Marking::Marked { title })
            })
            .await?;
        Ok(marking)
    }

    /// Marks those of `ids` that are on the list, all in one transaction, or none
    /// of them: as [`mark_conversation_deleted`](Self::mark_conversation_deleted)
    /// for several. With them go the ones up to the newest of them that the list
    /// leaves out, which hold only reminders or what he had forgotten: "delete
    /// all" must leave no words behind. The present one is never among those.
    pub(crate) async fn mark_conversations_deleted(
        &self,
        ids: Vec<SessionId>,
        present: watch::Receiver<Option<SessionId>>,
    ) -> Result<MarkingAll, StorageError> {
        let now = unix_time_ms()?;
        let marking = self
            .connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let listed: HashSet<i64> = listed_ids(&transaction)?
                    .into_iter()
                    .map(|id| id.0)
                    .collect();
                let mut marked: Vec<SessionId> = ids
                    .into_iter()
                    .filter(|id| listed.contains(&id.0))
                    .collect();
                let present = *present.borrow();
                if present.is_some_and(|id| marked.contains(&id)) {
                    return Ok(MarkingAll::Present);
                }
                let listed_marked = marked.len();
                if let Some(newest) = marked.iter().map(|id| id.0).max() {
                    let unlisted: Vec<i64> = transaction
                        .prepare(
                            "SELECT id FROM sessions
                             WHERE id <= ?1 AND deleted_at_unix_ms IS NULL
                               AND EXISTS (SELECT 1 FROM turns WHERE session_id = sessions.id)",
                        )?
                        .query_map([newest], |row| row.get(0))?
                        .collect::<rusqlite::Result<_>>()?;
                    marked.extend(
                        unlisted
                            .into_iter()
                            .filter(|id| !listed.contains(id))
                            .map(SessionId)
                            .filter(|id| present != Some(*id)),
                    );
                }
                for id in &marked {
                    transaction.execute(
                        "UPDATE sessions SET deleted_at_unix_ms = ?2 WHERE id = ?1",
                        params![id.0, now],
                    )?;
                }
                transaction.commit()?;
                Ok::<_, rusqlite::Error>(MarkingAll::Marked {
                    ids: marked,
                    listed: listed_marked,
                })
            })
            .await?;
        Ok(marking)
    }

    /// Takes the marks of `ids` away, in one transaction: the undo. Once the
    /// erase has removed the turns there is nothing to put back, and the mark
    /// stays so that the erase is finished. Whether any is back.
    pub(crate) async fn restore_conversations(
        &self,
        ids: Vec<SessionId>,
    ) -> Result<bool, StorageError> {
        let restored = self
            .connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let mut restored = 0;
                for id in ids {
                    restored += transaction.execute(
                        "UPDATE sessions SET deleted_at_unix_ms = NULL
                         WHERE id = ?1 AND EXISTS (SELECT 1 FROM turns WHERE session_id = ?1)",
                        [id.0],
                    )?;
                }
                transaction.commit()?;
                Ok::<_, rusqlite::Error>(restored)
            })
            .await?;
        Ok(restored > 0)
    }

    /// Erases every marked conversation: its turns, their reports, code runs,
    /// sources, links and memories. Facts stay. A conversation that recalled an
    /// erased one keeps its turns and Darren's words, and loses the link and its
    /// exchange memories, as when a source is forgotten. Safe to repeat, and
    /// nothing marked costs one query.
    ///
    /// It rewrites the whole database file, so it holds the SQLite worker for a
    /// time that grows with the archive.
    pub(crate) async fn erase_deleted_conversations(&self) -> Result<(), StorageError> {
        self.connection
            .call(|connection| {
                let has_marked: bool = connection.query_row(
                    "SELECT EXISTS (SELECT 1 FROM sessions WHERE deleted_at_unix_ms IS NOT NULL)",
                    [],
                    |row| row.get(0),
                )?;
                if !has_marked {
                    return Ok(());
                }
                erase_rows(connection)?;
                rewrite_file(connection)?;
                connection.execute(
                    "DELETE FROM sessions
                     WHERE deleted_at_unix_ms IS NOT NULL
                       AND NOT EXISTS (SELECT 1 FROM turns t WHERE t.session_id = sessions.id)",
                    [],
                )?;
                Ok::<_, rusqlite::Error>(())
            })
            .await?;
        Ok(())
    }
}

/// Deletes, in one immediate transaction, everything of the marked conversations
/// but their `sessions` rows, which lose their titles.
fn erase_rows(connection: &mut SqliteConnection) -> rusqlite::Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Memories go first, while the links still say who recalled them. Their
    // delete trigger removes the keyword and vector rows.
    transaction.execute_batch(&format!(
        "WITH RECURSIVE affected(id) AS (
             SELECT id FROM {HIDDEN_SOURCES}
             UNION
             SELECT l.source_id FROM source_links l
             JOIN affected a ON l.depends_on_source_id = a.id
         )
         DELETE FROM memories
         WHERE source_id IN {HIDDEN_SOURCES}
            OR (conversation_text = 'exchange' AND source_id IN (SELECT id FROM affected));
         DELETE FROM source_links
         WHERE source_id IN {HIDDEN_SOURCES} OR depends_on_source_id IN {HIDDEN_SOURCES};
         DELETE FROM sources WHERE turn_id IN {MARKED_TURNS};
         DELETE FROM turn_report_stages WHERE turn_id IN {MARKED_TURNS};
         DELETE FROM turn_reports WHERE turn_id IN {MARKED_TURNS};
         DELETE FROM code_run_files
         WHERE run_id IN (SELECT id FROM code_runs WHERE turn_id IN {MARKED_TURNS});
         DELETE FROM code_runs WHERE turn_id IN {MARKED_TURNS};
         DELETE FROM turns WHERE id IN {MARKED_TURNS};
         UPDATE sessions SET title = NULL WHERE deleted_at_unix_ms IS NOT NULL;
         -- An FTS5 delete only adds a marker: the old words stay in its segments.
         INSERT INTO memories_fts(memories_fts) VALUES ('rebuild');"
    ))?;
    rebuild_vectors(&transaction)?;
    transaction.commit()
}

/// Builds the vector table anew around the vectors it holds: sqlite-vec 0.1.6
/// leaves a deleted vector's bytes in its chunk (its issue 54), also those of
/// vectors that were replaced long ago.
fn rebuild_vectors(transaction: &Transaction<'_>) -> rusqlite::Result<()> {
    // The table's own definition, so that no later migration is undone here.
    let create_table: String = transaction.query_row(
        "SELECT sql FROM sqlite_master WHERE name = 'memory_vectors'",
        [],
        |row| row.get(0),
    )?;
    transaction.execute_batch(
        "CREATE TEMP TABLE kept_vectors AS
             SELECT rowid AS memory_id, embedding, is_exchange FROM memory_vectors;
         DROP TABLE memory_vectors;",
    )?;
    transaction.execute_batch(&create_table)?;
    transaction.execute_batch(
        "INSERT INTO memory_vectors (rowid, embedding, is_exchange)
             SELECT memory_id, embedding, is_exchange FROM kept_vectors;
         DROP TABLE kept_vectors;",
    )
}

/// Rewrites the database so that only what is live is in it. Deleted rows leave
/// their bytes in free pages and in the free space of pages still used.
fn rewrite_file(connection: &SqliteConnection) -> rusqlite::Result<()> {
    connection.execute_batch("VACUUM")?;
    // A write-ahead log, if the database has one, still holds the old pages.
    let is_busy: bool =
        connection.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
    if is_busy {
        return Err(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some("the write-ahead log is still being read".to_owned()),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/storage/deleted_conversations_tests.rs"]
mod tests;
