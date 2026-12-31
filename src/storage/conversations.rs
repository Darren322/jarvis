//! The past conversations and what was said in one, for the conversations page
//! (sessions 02), read from `sessions`, `turns` and what is known of each turn.
//!
//! This reads what was said back out of the archive, so a forgotten exchange is
//! left out by the query itself, as in `activity`.

use rusqlite::{Connection as SqliteConnection, OptionalExtension, params};
use tokio::sync::watch;
use tokio_rusqlite::Connection;

use super::error::StorageError;

/// Whether the prompt of the completed turn `t` was Darren's. It takes proof, because
/// one that Jarvis wrote himself (a timer's reminder) is archived like his: a report
/// of a prompt, a code question's run, or, for the turns from before there were
/// reports, a memory of his words (v8 deleted the reminders').
pub(super) const HIS_PROMPT: &str = "(
    EXISTS (SELECT 1 FROM turn_reports r WHERE r.turn_id = t.id AND r.kind = 'prompt')
    OR EXISTS (SELECT 1 FROM code_runs c WHERE c.turn_id = t.id)
    OR EXISTS (SELECT 1 FROM sources s JOIN memories m ON m.source_id = s.id
               WHERE s.turn_id = t.id AND m.conversation_text = 'user'))";

/// Every exchange somebody said something in, but for those of a deleted
/// conversation. `asked` is Darren's sentence, so it is null for a reminder, whose
/// prompt Jarvis wrote. One that was cut off and has no report reads as Darren's.
fn said() -> String {
    format!(
        "WITH turn AS (
             SELECT t.*,
                    EXISTS (SELECT 1 FROM turn_reports r
                            WHERE r.turn_id = t.id AND r.kind = 'reminder')
                    OR t.outcome = 'completed' AND NOT {HIS_PROMPT} AS is_reminder
             FROM turns t
             JOIN sessions c ON c.id = t.session_id AND c.deleted_at_unix_ms IS NULL
             LEFT JOIN sources f ON f.turn_id = t.id
             WHERE f.state IS NOT 'forgotten'
         ), said AS (
             SELECT id, session_id, created_at_unix_ms AS at,
                    CASE WHEN is_reminder THEN NULL ELSE user_text END AS asked,
                    assistant_text AS replied
             FROM turn
             WHERE NOT is_reminder OR assistant_text IS NOT NULL
         )"
    )
}

/// What the list calls the conversation `id`. No row when it is not one of the list.
pub(super) fn listed_title(
    connection: &SqliteConnection,
    id: SessionId,
) -> rusqlite::Result<String> {
    connection.query_row(
        &format!(
            "{} SELECT COALESCE(sessions.title, said.asked)
             FROM said JOIN sessions ON sessions.id = said.session_id
             WHERE said.session_id = ?1 AND said.asked IS NOT NULL
             ORDER BY said.id LIMIT 1",
            said()
        ),
        [id.0],
        |row| row.get(0),
    )
}

/// Every conversation of the list, in no order.
pub(super) fn listed_ids(connection: &SqliteConnection) -> rusqlite::Result<Vec<SessionId>> {
    connection
        .prepare(&format!(
            "{} SELECT DISTINCT session_id FROM said WHERE asked IS NOT NULL",
            said()
        ))?
        .query_map([], |row| row.get(0).map(SessionId))?
        .collect()
}

/// A conversation: one row of `sessions`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct SessionId(pub(crate) i64);

/// A conversation Darren said something in. What was said is for this Pi's screen
/// only: never logged, traced or sent on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PastConversation {
    pub(crate) id: SessionId,
    /// The one Gemma gave it (sessions 04), or else his first sentence in it.
    pub(crate) title: String,
    /// When something was last said in it.
    pub(crate) at_unix_ms: i64,
    /// What is said next belongs to it.
    pub(crate) is_present: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PastConversations {
    /// How many there are, listed or not.
    pub(crate) total: u32,
    /// Newest first.
    pub(crate) newest: Vec<PastConversation>,
}

/// One exchange. Never without both.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PastExchange {
    /// `None` for a reminder.
    pub(crate) asked: Option<String>,
    /// `None` when there was no answer.
    pub(crate) replied: Option<String>,
}

/// SQL for the conversations page. It only reads.
#[derive(Clone)]
pub(crate) struct ConversationsRepository {
    pub(super) connection: Connection,
    /// See `ConversationArchive::present`.
    pub(super) present: watch::Receiver<Option<SessionId>>,
}

impl ConversationsRepository {
    /// Follows which conversation is the present one.
    pub(crate) fn present(&self) -> watch::Receiver<Option<SessionId>> {
        self.present.clone()
    }

    /// Every conversation of the list, however long it is, in no order.
    pub(crate) async fn listed_ids(&self) -> Result<Vec<SessionId>, StorageError> {
        let ids = self
            .connection
            .call(|connection| listed_ids(connection))
            .await?;
        Ok(ids)
    }

    /// Whether the list has this conversation, however long the list is.
    pub(crate) async fn is_listed(&self, id: SessionId) -> Result<bool, StorageError> {
        let title = self
            .connection
            .call(move |connection| listed_title(connection, id).optional())
            .await?;
        Ok(title.is_some())
    }

    /// The newest `limit` conversations by what was said last, and how many there are.
    pub(crate) async fn newest(&self, limit: usize) -> Result<PastConversations, StorageError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let present = *self.present.borrow();
        let said = said();
        let conversations = self
            .connection
            .call(move |connection| {
                let total = connection.query_row(
                    &format!(
                        "{said} SELECT COUNT(DISTINCT session_id) FROM said WHERE asked IS NOT NULL"
                    ),
                    [],
                    |row| row.get(0),
                )?;
                // Beside MIN or MAX, SQLite takes the other columns from the row
                // it found.
                let mut statement = connection.prepare(&format!(
                    "{said},
                     opening AS (SELECT session_id, MIN(id), asked FROM said
                                 WHERE asked IS NOT NULL GROUP BY session_id),
                     latest AS (SELECT session_id, MAX(id) AS id, at FROM said
                                GROUP BY session_id)
                     SELECT session_id, COALESCE(sessions.title, opening.asked), latest.at
                     FROM opening JOIN latest USING (session_id)
                     JOIN sessions ON sessions.id = session_id
                     ORDER BY latest.id DESC LIMIT ?1"
                ))?;
                let newest = statement
                    .query_map(params![limit], |row| {
                        let id = SessionId(row.get(0)?);
                        Ok(PastConversation {
                            id,
                            title: row.get(1)?,
                            at_unix_ms: row.get(2)?,
                            is_present: present == Some(id),
                        })
                    })?
                    .collect::<rusqlite::Result<_>>()?;
                Ok::<_, rusqlite::Error>(PastConversations { total, newest })
            })
            .await?;
        Ok(conversations)
    }

    /// The newest `limit` exchanges of a conversation, in the order they were said.
    /// Empty when there is no such conversation, or none of it is left.
    pub(crate) async fn exchanges(
        &self,
        id: SessionId,
        limit: usize,
    ) -> Result<Vec<PastExchange>, StorageError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let said = said();
        let exchanges = self
            .connection
            .call(move |connection| {
                let mut statement = connection.prepare(&format!(
                    "{said} SELECT asked, replied FROM (
                         SELECT id, asked, replied FROM said
                         WHERE session_id = ?1 ORDER BY id DESC LIMIT ?2
                     ) ORDER BY id"
                ))?;
                statement
                    .query_map(params![id.0, limit], |row| {
                        Ok(PastExchange {
                            asked: row.get(0)?,
                            replied: row.get(1)?,
                        })
                    })?
                    .collect::<rusqlite::Result<_>>()
            })
            .await?;
        Ok(exchanges)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/storage/conversations_tests.rs"]
mod tests;
