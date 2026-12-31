use std::path::Path;

use rusqlite::{TransactionBehavior, params};
use tokio::sync::watch;
use tokio_rusqlite::Connection;

use super::error::StorageError;
use super::time::unix_time_ms;
use super::{
    ActivityRepository, BoardRepository, CodeRunReport, ConversationsRepository, FactsRepository,
    MemoryRepository, MemorySaveState, SessionId, SourceId, TimersRepository, TitlesRepository,
    TurnId, TurnReport, TurnReportsRepository, UnaskedRepository, WakeWordRepository, code_runs,
    memory_repository, schema, sqlite_vec, turn_reports,
};

// LEARNING: Raw SQL stays in this storage seam. Services receive typed values
// and a cloned connection handle, while this module owns archive transactions.
#[derive(Clone)]
pub(crate) struct ConversationArchive {
    pub(super) connection: Connection,
    session_id: i64,
    /// Shared by every facts repository, across sessions.
    facts_changed: watch::Sender<()>,
    /// The session of the newest of these archives, shared by all of them; `None`
    /// once there is no next one to archive in. It changes on the SQLite worker
    /// (see `mark_conversation_deleted`).
    pub(super) present: watch::Sender<Option<SessionId>>,
}

impl ConversationArchive {
    pub(crate) async fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref();
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            tokio::fs::create_dir_all(parent).await?;
        }

        let started_at_unix_ms = unix_time_ms()?;
        sqlite_vec::register();
        let connection = Connection::open(path).await?;
        let initialized = connection
            .call(move |connection| schema::initialize(connection, started_at_unix_ms))
            .await?;
        let session_id = match initialized {
            schema::OpenResult::Ready(session_id) => session_id,
            schema::OpenResult::Unsupported(version) => {
                return Err(StorageError::UnsupportedSchemaVersion(version));
            }
        };

        Ok(Self {
            connection,
            session_id,
            facts_changed: watch::Sender::new(()),
            present: watch::Sender::new(Some(SessionId(session_id))),
        })
    }

    pub(crate) fn memory_repository(&self) -> MemoryRepository {
        MemoryRepository {
            connection: self.connection.clone(),
        }
    }

    pub(crate) fn facts_repository(&self) -> FactsRepository {
        FactsRepository {
            connection: self.connection.clone(),
            changed: self.facts_changed.clone(),
        }
    }

    /// The conversations' titles (sessions 04), on the same SQLite worker.
    pub(crate) fn titles_repository(&self) -> TitlesRepository {
        TitlesRepository {
            connection: self.connection.clone(),
        }
    }

    /// The conversation turns are being archived in now.
    pub(crate) fn session_id(&self) -> SessionId {
        SessionId(self.session_id)
    }

    /// The timers (timers spec), on the same SQLite worker.
    pub(crate) fn timers_repository(&self) -> TimersRepository {
        TimersRepository {
            connection: self.connection.clone(),
        }
    }

    /// What Darren did to the work board (work-board 03), on the same SQLite worker.
    pub(crate) fn board_repository(&self) -> BoardRepository {
        BoardRepository {
            connection: self.connection.clone(),
        }
    }

    /// How each turn went (turn-reports spec), on the same SQLite worker.
    pub(crate) fn turn_reports_repository(&self) -> TurnReportsRepository {
        TurnReportsRepository {
            connection: self.connection.clone(),
        }
    }

    /// The newest answers for the activity page (observability 02), on the same
    /// SQLite worker.
    pub(crate) fn activity_repository(&self) -> ActivityRepository {
        ActivityRepository {
            connection: self.connection.clone(),
        }
    }

    /// The past conversations (sessions 02), on the same SQLite worker. It follows
    /// which one is present across sessions.
    pub(crate) fn conversations_repository(&self) -> ConversationsRepository {
        ConversationsRepository {
            connection: self.connection.clone(),
            present: self.present.subscribe(),
        }
    }

    /// What was told unasked (speaks-first 01), on the same SQLite worker.
    pub(crate) fn unasked_repository(&self) -> UnaskedRepository {
        UnaskedRepository {
            connection: self.connection.clone(),
        }
    }

    /// Whether to listen for the name (wake-word 05), on the same SQLite worker.
    pub(crate) fn wake_word_repository(&self) -> WakeWordRepository {
        WakeWordRepository {
            connection: self.connection.clone(),
        }
    }

    /// Opens a fresh archived session on the same SQLite worker. On an error this
    /// one is still the present one.
    pub(crate) async fn next_session(&self) -> Result<Self, StorageError> {
        let started_at_unix_ms = unix_time_ms()?;
        let present = self.present.clone();
        let session_id = self
            .connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let session_id = schema::create_session(&transaction, started_at_unix_ms)?;
                transaction.commit()?;
                present.send_replace(Some(SessionId(session_id)));
                Ok::<_, rusqlite::Error>(session_id)
            })
            .await?;
        Ok(Self {
            connection: self.connection.clone(),
            session_id,
            facts_changed: self.facts_changed.clone(),
            present: self.present.clone(),
        })
    }

    /// Nothing is archived from here on, so no conversation is the present one.
    pub(crate) fn abandon(self) {
        self.present.send_replace(None);
    }

    /// The same archive, appending to `session`, which [`reopen`](Self::reopen)
    /// has found and made the present one.
    pub(crate) fn in_session(&self, session: SessionId) -> Self {
        Self {
            connection: self.connection.clone(),
            session_id: session.0,
            facts_changed: self.facts_changed.clone(),
            present: self.present.clone(),
        }
    }

    /// Archives a successful turn and links it to the bounded, SQLite-hydrated
    /// sources selected for that run in the same transaction, which also saves the
    /// run's report when there is one.
    pub(crate) async fn append_turn(
        &self,
        user_text: &str,
        outcome: ArchiveOutcome,
        eligibility: MemoryEligibility,
        recalled_source_ids: &[SourceId],
        report: Option<TurnReport>,
    ) -> Result<ArchiveReceipt, StorageError> {
        let beside = report.map_or(Beside::Nothing, Beside::Report);
        self.append(user_text, outcome, eligibility, recalled_source_ids, beside)
            .await
    }

    /// Archives a code question with what it sent, in one transaction. It is no
    /// memory (code-questions S7).
    pub(crate) async fn append_code_turn(
        &self,
        user_text: &str,
        outcome: ArchiveOutcome,
        run: CodeRunReport,
    ) -> Result<ArchiveReceipt, StorageError> {
        let beside = Beside::CodeRun(run);
        self.append(
            user_text,
            outcome,
            MemoryEligibility::ArchiveOnly,
            &[],
            beside,
        )
        .await
    }

    /// Keeps what a stopped code question sent. It has no turn.
    pub(crate) async fn save_stopped_code_run(
        &self,
        run: CodeRunReport,
    ) -> Result<(), StorageError> {
        let created_at_unix_ms = unix_time_ms()?;
        self.connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                code_runs::insert(&transaction, None, created_at_unix_ms, &run)?;
                transaction.commit()
            })
            .await?;
        Ok(())
    }

    async fn append(
        &self,
        user_text: &str,
        outcome: ArchiveOutcome,
        eligibility: MemoryEligibility,
        recalled_source_ids: &[SourceId],
        beside: Beside,
    ) -> Result<ArchiveReceipt, StorageError> {
        let created_at_unix_ms = unix_time_ms()?;
        let session_id = self.session_id;
        // LEARNING: SQLite worker closures are `Send + 'static`, so borrowed
        // prompt/answer text becomes owned before the closure is queued.
        let user_text = user_text.to_owned();
        let (outcome_text, assistant_text) = match outcome {
            ArchiveOutcome::Completed(text) => ("completed", Some(text)),
            ArchiveOutcome::PromptFailed => ("prompt_failed", None),
            ArchiveOutcome::TimedOut => ("timed_out", None),
            ArchiveOutcome::InvalidResponse => ("invalid_response", None),
        };
        // Keep the message crossing the worker boundary bounded even when a
        // caller accidentally passes an oversized recall snapshot.
        let recalled_source_ids = recalled_source_ids
            .iter()
            .take(memory_repository::MAX_RECALLED_SOURCES + 1)
            .copied()
            .collect::<Vec<_>>();
        let receipt = self
            .connection
            .call(move |connection| {
                // `None`: the turn is no memory. `Some(None)`: only Darren's words
                // are. A failed run has no answer, so it is never a memory.
                let remembered = match (assistant_text.as_deref(), eligibility) {
                    (Some(answer), MemoryEligibility::Eligible) => Some(Some(answer)),
                    (Some(_), MemoryEligibility::WordsOnly) => Some(None),
                    (Some(_), MemoryEligibility::ArchiveOnly) | (None, _) => None,
                };
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                // A deleted conversation takes no more turns, marked or erased.
                let is_open: bool = transaction.query_row(
                    "SELECT EXISTS (SELECT 1 FROM sessions
                     WHERE id = ?1 AND deleted_at_unix_ms IS NULL)",
                    [session_id],
                    |row| row.get(0),
                )?;
                if !is_open {
                    return Ok(None);
                }
                transaction.execute(
                    "INSERT INTO turns (
                        session_id, created_at_unix_ms, user_text, assistant_text, outcome,
                        memory_eligible
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        session_id,
                        created_at_unix_ms,
                        user_text,
                        assistant_text,
                        outcome_text,
                        remembered.is_some(),
                    ],
                )?;
                let turn_id = transaction.last_insert_rowid();
                let (source_id, memory) = match remembered {
                    Some(reply) => {
                        let (source_id, state) = memory_repository::insert_conversation_source(
                            &transaction,
                            turn_id,
                            &user_text,
                            reply,
                            created_at_unix_ms,
                            &recalled_source_ids,
                        )?;
                        (Some(source_id), state)
                    }
                    None => (None, MemorySaveState::NotEligible),
                };
                match &beside {
                    Beside::Nothing => {}
                    Beside::Report(report) => {
                        turn_reports::insert(&transaction, TurnId(turn_id), report)?;
                    }
                    Beside::CodeRun(run) => {
                        let turn = Some(TurnId(turn_id));
                        code_runs::insert(&transaction, turn, created_at_unix_ms, run)?;
                    }
                }
                transaction.commit()?;
                Ok(Some(ArchiveReceipt {
                    turn_id: TurnId(turn_id),
                    source_id,
                    memory,
                }))
            })
            .await?;
        receipt.ok_or(StorageError::ConversationDeleted)
    }
}

/// What is saved with a turn, in its transaction.
enum Beside {
    Nothing,
    Report(TurnReport),
    CodeRun(CodeRunReport),
}

/// How much of a completed turn becomes a memory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MemoryEligibility {
    /// Darren's words, and the exchange with Jarvis's answer.
    Eligible,
    /// Darren's words alone: the answer could repeat what must not be recalled.
    WordsOnly,
    /// No memory: the turn is only kept in the archive.
    ArchiveOnly,
}

/// What `append_turn` saved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ArchiveReceipt {
    pub(crate) turn_id: TurnId,
    pub(crate) source_id: Option<SourceId>,
    pub(crate) memory: MemorySaveState,
}

// LEARNING: An enum carries only the data meaningful for its outcome. Failed
// runs remain safe archive rows with no assistant content or memory eligibility.
pub(crate) enum ArchiveOutcome {
    Completed(String),
    PromptFailed,
    TimedOut,
    InvalidResponse,
}

#[cfg(test)]
#[path = "../../tests/unit/storage/archive_tests.rs"]
mod tests;
