//! An earlier conversation, read back to carry on with it (sessions 03).

use rusqlite::{Connection, OptionalExtension};

use super::{ConversationArchive, SessionId, SourceId, StorageError, conversations::HIS_PROMPT};

/// A conversation that can be gone back to.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct EarlierConversation {
    pub(crate) id: SessionId,
    /// As stored. Untrusted text: check it before it is said.
    pub(crate) title: Option<String>,
    /// What can come back of it, oldest first.
    pub(crate) exchanges: Vec<EarlierExchange>,
}

/// One answered turn of Darren's, as the archive holds it: text, not tool calls.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct EarlierExchange {
    pub(crate) words: String,
    pub(crate) answer: String,
    /// The turn's own source. What its answer was built on is reached through
    /// this one's links, so it is not carried: carried along, it would grow each
    /// time the conversation is gone back to, past what a turn may depend on.
    pub(crate) source: Option<SourceId>,
    /// Whether the answer was saved as a memory. One that was not (it read the
    /// calendar or the web, came from a cloud model, or followed such an answer)
    /// must not become one through a later turn that repeats it.
    pub(crate) answer_is_a_memory: bool,
    /// The tool the run called, when a report was saved.
    pub(crate) tool_name: Option<String>,
}

/// Every source that is forgotten or superseded, and all that was built on one.
const WITHDRAWN: &str = "WITH RECURSIVE withdrawn(id) AS (
    SELECT id FROM sources WHERE state <> 'active'
    UNION
    SELECT l.source_id FROM source_links l JOIN withdrawn w ON l.depends_on_source_id = w.id
) ";

impl ConversationArchive {
    /// `session` and what can come back of it, now the present conversation: from
    /// here on it cannot be deleted before it has ended. `None`, with nothing
    /// changed, when there is none or it was deleted.
    pub(crate) async fn reopen(
        &self,
        session: SessionId,
    ) -> Result<Option<EarlierConversation>, StorageError> {
        let present = self.present.clone();
        Ok(self
            .connection
            .call(move |connection| {
                let found = read(connection, session)?;
                if found.is_some() {
                    present.send_replace(Some(session));
                }
                Ok::<_, rusqlite::Error>(found)
            })
            .await?)
    }

    /// As [`reopen`](Self::reopen), for the conversation Darren talked in most
    /// recently, leaving out `except`, that has something to come back to.
    pub(crate) async fn reopen_last(
        &self,
        except: Option<SessionId>,
    ) -> Result<Option<EarlierConversation>, StorageError> {
        let present = self.present.clone();
        Ok(self
            .connection
            .call(move |connection| {
                for session in newest_first(connection, except)? {
                    if let Some(conversation) = read(connection, session)?
                        && !conversation.exchanges.is_empty()
                    {
                        present.send_replace(Some(session));
                        return Ok(Some(conversation));
                    }
                }
                Ok(None)
            })
            .await?)
    }

    /// The `limit` conversations [`reopen_last`](Self::reopen_last) would come to one
    /// after the other. The present one stays the present one.
    pub(crate) async fn latest(
        &self,
        except: Option<SessionId>,
        limit: usize,
    ) -> Result<Vec<EarlierConversation>, StorageError> {
        Ok(self
            .connection
            .call(move |connection| {
                let mut found = Vec::new();
                for session in newest_first(connection, except)? {
                    if found.len() == limit {
                        break;
                    }
                    found.extend(
                        read(connection, session)?
                            .filter(|conversation| !conversation.exchanges.is_empty()),
                    );
                }
                Ok::<_, rusqlite::Error>(found)
            })
            .await?)
    }
}

/// The conversations with an answered prompt of his, the one last talked in first.
fn newest_first(
    connection: &Connection,
    except: Option<SessionId>,
) -> rusqlite::Result<Vec<SessionId>> {
    connection
        .prepare(&format!(
            "SELECT t.session_id FROM turns t
                 WHERE t.outcome = 'completed' AND t.session_id IS NOT ?1
                   AND {HIS_PROMPT}
                 GROUP BY t.session_id
                 ORDER BY MAX(t.id) DESC"
        ))?
        .query_map([except.map(|id| id.0)], |row| row.get(0).map(SessionId))?
        .collect()
}

/// Leaves out what did not come to an answer, what Jarvis asked itself (a timer's
/// reminder) and what was forgotten.
fn read(
    connection: &Connection,
    session: SessionId,
) -> rusqlite::Result<Option<EarlierConversation>> {
    let Some(title) = connection
        .query_row(
            "SELECT title FROM sessions WHERE id = ?1 AND deleted_at_unix_ms IS NULL",
            [session.0],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()?
    else {
        return Ok(None);
    };
    let mut turns = connection.prepare(&format!(
        "{WITHDRAWN}
         SELECT t.user_text, t.assistant_text, s.id,
                s.id IS NOT NULL AND s.id IN (SELECT id FROM withdrawn),
                EXISTS (SELECT 1 FROM memories m
                        WHERE m.source_id = s.id AND m.conversation_text = 'exchange'),
                r.tool_name
         FROM turns t
         LEFT JOIN sources s ON s.turn_id = t.id
         LEFT JOIN turn_reports r ON r.turn_id = t.id
         WHERE t.session_id = ?1 AND t.outcome = 'completed' AND {HIS_PROMPT}
         ORDER BY t.id"
    ))?;
    let mut exchanges = Vec::new();
    // A turn with no source has no record of what its answer was built on, so
    // after something withdrawn it could repeat it.
    let mut followed_the_withdrawn = false;
    let mut rows = turns.query([session.0])?;
    while let Some(row) = rows.next()? {
        let source = row.get::<_, Option<i64>>(2)?.map(SourceId);
        if row.get(3)? {
            followed_the_withdrawn = true;
            continue;
        }
        if source.is_none() && followed_the_withdrawn {
            continue;
        }
        exchanges.push(EarlierExchange {
            words: row.get(0)?,
            answer: row.get(1)?,
            source,
            answer_is_a_memory: row.get(4)?,
            tool_name: row.get(5)?,
        });
    }
    Ok(Some(EarlierConversation {
        id: session,
        title,
        exchanges,
    }))
}

#[cfg(test)]
#[path = "../../tests/unit/storage/resume_tests.rs"]
mod tests;
