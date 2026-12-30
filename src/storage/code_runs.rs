//! What each code question sent to the cloud (observability 02): `code_runs`, one
//! row per question, and `code_run_files`, one per file read. A row without a turn
//! is a question that was stopped, which archives none.
//!
//! A row is written inside the turn's own transaction, so like a turn report it
//! must not be able to fail on its own (see `turn_reports`).

use std::time::Duration;

use rusqlite::{Connection as SqliteConnection, OptionalExtension, Transaction, params};

use super::noting::TurnId;
use super::turn_reports::{duration, millis, saturated, unsigned};

/// What one code question sent.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CodeRunReport {
    pub(crate) model: String,
    /// Requests made to the cloud.
    pub(crate) requests: u64,
    /// `None` unless the provider counted every request.
    pub(crate) tokens: Option<CodeRunTokens>,
    /// The paths that were read.
    pub(crate) files: Vec<String>,
    /// How long the question took, until it was answered, failed or stopped.
    pub(crate) elapsed: Duration,
}

/// The tokens of all of a question's requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CodeRunTokens {
    pub(crate) input: u64,
    pub(crate) output: u64,
}

/// Writes what a question sent, beside `turn` when it was archived.
pub(super) fn insert(
    transaction: &Transaction<'_>,
    turn: Option<TurnId>,
    created_at_unix_ms: i64,
    run: &CodeRunReport,
) -> rusqlite::Result<()> {
    transaction.execute(
        "INSERT INTO code_runs (
            turn_id, created_at_unix_ms, model, requests, elapsed_ms, input_tokens, output_tokens
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            turn.map(|turn| turn.0),
            created_at_unix_ms,
            run.model,
            saturated(run.requests),
            millis(run.elapsed),
            run.tokens.map(|tokens| saturated(tokens.input)),
            run.tokens.map(|tokens| saturated(tokens.output)),
        ],
    )?;
    let id = transaction.last_insert_rowid();
    let mut statement = transaction
        .prepare("INSERT OR IGNORE INTO code_run_files (run_id, path) VALUES (?1, ?2)")?;
    for path in &run.files {
        statement.execute(params![id, path])?;
    }
    Ok(())
}

/// What the run `id` sent; `None` for a question asked before this was kept.
pub(super) fn read(
    connection: &SqliteConnection,
    id: i64,
) -> rusqlite::Result<Option<CodeRunReport>> {
    let run = connection
        .query_row(
            "SELECT model, requests, elapsed_ms, input_tokens, output_tokens
             FROM code_runs WHERE id = ?1",
            [id],
            |row| {
                let (Some(model), Some(requests), Some(elapsed)) =
                    (row.get(0)?, unsigned(row, 1)?, duration(row, 2)?)
                else {
                    return Ok(None);
                };
                let tokens = unsigned(row, 3)?
                    .zip(unsigned(row, 4)?)
                    .map(|(input, output)| CodeRunTokens { input, output });
                Ok(Some(CodeRunReport {
                    model,
                    requests,
                    tokens,
                    files: Vec::new(),
                    elapsed,
                }))
            },
        )
        .optional()?
        .flatten();
    let Some(mut run) = run else {
        return Ok(None);
    };
    let mut statement =
        connection.prepare("SELECT path FROM code_run_files WHERE run_id = ?1 ORDER BY path")?;
    run.files = statement
        .query_map([id], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some(run))
}
