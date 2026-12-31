//! What titling past conversations (sessions 04) needs from SQLite: the newest one
//! still without a title, with the first of what Darren said in it, and the storing
//! of a title or of a run that made none.

use rusqlite::{Connection as Sqlite, OptionalExtension, TransactionBehavior, params};
use tokio::sync::watch;
use tokio_rusqlite::Connection;

use super::error::StorageError;

/// A conversation is given up on after this many runs that made no title.
pub(crate) const MAX_TITLE_FAILURES: i64 = 3;
/// A title is made from at most this many of his turns, the first ones.
pub(crate) const MAX_TITLED_TURNS: i64 = 5;
/// What he said in those turns is cut off here, at a character.
pub(crate) const MAX_TITLED_BYTES: usize = 1_500;

/// Whether the turn `t` holds words Darren said that may still be read. It takes
/// proof that they were his, because a prompt Jarvis wrote itself (a timer's
/// reminder) is archived like one of his: a report of a prompt, a code question's
/// run, or, for the turns from before there were reports, a memory of his words
/// (v8 deleted the reminders'). A turn Darren made Jarvis forget is never read.
const HIS_WORDS: &str = "t.outcome = 'completed'
     AND TRIM(t.user_text) <> ''
     AND NOT EXISTS (SELECT 1 FROM sources s WHERE s.turn_id = t.id AND s.state = 'forgotten')
     AND (EXISTS (SELECT 1 FROM turn_reports r WHERE r.turn_id = t.id AND r.kind = 'prompt')
          OR EXISTS (SELECT 1 FROM code_runs c WHERE c.turn_id = t.id)
          OR EXISTS (SELECT 1 FROM sources s JOIN memories m ON m.source_id = s.id
                     WHERE s.turn_id = t.id AND m.conversation_text = 'user'))";

/// The row id of a conversation in `sessions`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct SessionId(pub(crate) i64);

/// A conversation to be titled. It carries only what Darren said: the answers
/// Jarvis gave are not read here, so they cannot reach the model.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct UntitledConversation {
    pub(crate) id: SessionId,
    /// One turn to a line, at most [`MAX_TITLED_BYTES`].
    pub(crate) said: String,
}

#[derive(Clone)]
pub(crate) struct TitlesRepository {
    pub(super) connection: Connection,
    pub(super) changed: watch::Sender<()>,
}

impl TitlesRepository {
    /// Marked changed each time a title is stored, so that a list on the screen
    /// can be read again.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the Conversations page (sessions 02) listens here"
        )
    )]
    pub(crate) fn changes(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    /// The newest conversation with words of his that has no title, is not deleted
    /// and has not used up its runs. `current`, the one going on, has not ended
    /// and is never returned.
    pub(crate) async fn next_untitled(
        &self,
        current: SessionId,
    ) -> Result<Option<UntitledConversation>, StorageError> {
        let conversation = self
            .connection
            .call(move |connection| newest_untitled(connection, current))
            .await?;
        Ok(conversation)
    }

    /// Stores `title`, unless the conversation got one, was deleted or was given up
    /// on while the model was running. The caller has checked the title.
    pub(crate) async fn save_title(
        &self,
        id: SessionId,
        title: String,
    ) -> Result<(), StorageError> {
        let changed = self.changed.clone();
        self.connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let stored = transaction.execute(
                    "UPDATE sessions SET title = ?2
                     WHERE id = ?1 AND title IS NULL AND deleted_at_unix_ms IS NULL
                       AND title_failures < ?3",
                    params![id.0, title, MAX_TITLE_FAILURES],
                )?;
                transaction.commit()?;
                if stored > 0 {
                    changed.send_replace(());
                }
                Ok(())
            })
            .await?;
        Ok(())
    }

    /// Counts a run that answered with no usable title.
    pub(crate) async fn count_title_failure(&self, id: SessionId) -> Result<(), StorageError> {
        self.connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                transaction.execute(
                    "UPDATE sessions SET title_failures = title_failures + 1
                     WHERE id = ?1 AND title IS NULL",
                    [id.0],
                )?;
                transaction.commit()
            })
            .await?;
        Ok(())
    }
}

fn newest_untitled(
    connection: &Sqlite,
    current: SessionId,
) -> Result<Option<UntitledConversation>, rusqlite::Error> {
    // Driven from the turns, so a conversation with no word of his (every start
    // makes a session) is never picked and never hides an older one.
    let id: Option<i64> = connection
        .query_row(
            &format!(
                "SELECT t.session_id FROM turns t JOIN sessions c ON c.id = t.session_id
                 WHERE c.title IS NULL AND c.deleted_at_unix_ms IS NULL
                   AND c.title_failures < ?1 AND c.id <> ?2 AND {HIS_WORDS}
                 ORDER BY t.session_id DESC LIMIT 1"
            ),
            params![MAX_TITLE_FAILURES, current.0],
            |row| row.get(0),
        )
        .optional()?;
    let Some(id) = id else {
        return Ok(None);
    };
    let mut statement = connection.prepare(&format!(
        "SELECT t.user_text FROM turns t
         WHERE t.session_id = ?1 AND {HIS_WORDS}
         ORDER BY t.id LIMIT ?2"
    ))?;
    let turns = statement
        .query_map(params![id, MAX_TITLED_TURNS], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Some(UntitledConversation {
        id: SessionId(id),
        said: bounded_lines(&turns),
    }))
}

/// Each turn on a line of its own, cut to [`MAX_TITLED_BYTES`] at a character.
fn bounded_lines(turns: &[String]) -> String {
    let lines: Vec<String> = turns
        .iter()
        .map(|turn| turn.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let mut said = lines.join("\n");
    said.truncate(said.floor_char_boundary(MAX_TITLED_BYTES));
    said.truncate(said.trim_end().len());
    said
}

#[cfg(test)]
#[path = "../../tests/unit/storage/titles_tests.rs"]
mod tests;
