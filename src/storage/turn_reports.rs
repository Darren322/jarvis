//! How each archived turn went (turn-reports spec): one `turn_reports` row per turn
//! and one `turn_report_stages` row per model call.
//!
//! A report is written inside the turn's own transaction, so it must not be able to
//! fail on its own: that would cost Darren the turn. Numbers too large for SQLite
//! are saved as `i64::MAX`, stages are numbered by their position, and the tables
//! have no CHECK these types can break. Only a database failure stops both.
//!
//! `None` means not observed and is stored as NULL, never as 0.

use std::time::Duration;

use rusqlite::{
    Connection as SqliteConnection, OptionalExtension, Row, Transaction, TransactionBehavior,
    params,
};
use tokio_rusqlite::Connection;

use super::error::StorageError;
use super::noting::TurnId;

/// Who started the run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TurnKind {
    /// Darren asked.
    Prompt,
    /// Jarvis spoke up by itself for a timer.
    Reminder,
}

impl TurnKind {
    fn as_sql(self) -> &'static str {
        match self {
            Self::Prompt => "prompt",
            Self::Reminder => "reminder",
        }
    }

    fn from_sql(value: &str) -> rusqlite::Result<Self> {
        match value {
            "prompt" => Ok(Self::Prompt),
            "reminder" => Ok(Self::Reminder),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

/// How a tool call ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ToolOutcome {
    Incomplete,
    Success,
    Error,
    Refused,
    Skipped,
}

impl ToolOutcome {
    fn as_sql(self) -> &'static str {
        match self {
            Self::Incomplete => "incomplete",
            Self::Success => "success",
            Self::Error => "error",
            Self::Refused => "refused",
            Self::Skipped => "skipped",
        }
    }

    fn from_sql(value: &str) -> rusqlite::Result<Self> {
        match value {
            "incomplete" => Ok(Self::Incomplete),
            "success" => Ok(Self::Success),
            "error" => Ok(Self::Error),
            "refused" => Ok(Self::Refused),
            "skipped" => Ok(Self::Skipped),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

/// The run's one tool call. Its arguments and result are never kept (D4).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ToolReport {
    pub(crate) name: String,
    pub(crate) outcome: ToolOutcome,
    pub(crate) elapsed: Option<Duration>,
}

/// One model call.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ModelStageReport {
    pub(crate) elapsed: Option<Duration>,
    pub(crate) first_text: Option<Duration>,
    pub(crate) input_tokens: Option<u64>,
    pub(crate) cached_input_tokens: Option<u64>,
    pub(crate) output_tokens: Option<u64>,
}

/// What is saved with a turn. Times are kept in whole milliseconds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TurnReport {
    pub(crate) kind: TurnKind,
    pub(crate) total: Duration,
    pub(crate) searched_memory: bool,
    pub(crate) tool: Option<ToolReport>,
    /// In the order the model was called.
    pub(crate) stages: Vec<ModelStageReport>,
}

/// A report as read back, with what was added to it later.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SavedReport {
    pub(crate) turn_id: TurnId,
    /// When the turn was archived, which is when its answer was complete.
    pub(crate) created_at_unix_ms: i64,
    pub(crate) report: TurnReport,
    /// Time to first audio, written when the speech settled (D6).
    pub(crate) first_audio: Option<Duration>,
}

/// How many of the newest answered prompts the averages cover (turn-reports D7).
pub(crate) const AVERAGED_ANSWERS: usize = 50;

/// A mean in whole milliseconds, and how many answers it was counted from (at
/// least one).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Average {
    pub(crate) mean: Duration,
    pub(crate) counted: u32,
}

/// The averages over the newest [`AVERAGED_ANSWERS`] answered prompts. An answer
/// without a value is left out of that average; `None` means none had it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct AnswerAverages {
    pub(crate) total: Option<Average>,
    /// Of the last model stage, the one that gave the answer.
    pub(crate) first_text: Option<Average>,
    pub(crate) first_audio: Option<Average>,
}

/// Which answers [`FirstSounds`] covers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AnswerPeriod {
    /// Every one of today's.
    Today,
    /// The newest [`AVERAGED_ANSWERS`], because none today has a first sound.
    Latest,
}

/// How long answered prompts took to their first sound. Only answers with a
/// measured sound and no memory search count: after a search the sound is usually
/// the filler line, not the answer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FirstSounds {
    pub(crate) average: Average,
    /// The newest of the answers counted in `average`.
    pub(crate) last: Duration,
    pub(crate) period: AnswerPeriod,
}

/// SQLite reads a negative `LIMIT` as no limit.
const NO_LIMIT: i64 = -1;

/// A turn that is an answer to Darren. `r` is `turn_reports`, `t` is `turns`.
const ANSWERED_PROMPT: &str = "r.kind = 'prompt' AND t.outcome = 'completed'";

/// SQL for turn reports.
#[derive(Clone)]
pub(crate) struct TurnReportsRepository {
    pub(super) connection: Connection,
}

impl TurnReportsRepository {
    /// The report of the newest answered prompt, or `None` before the first one.
    pub(crate) async fn latest_answer(&self) -> Result<Option<SavedReport>, StorageError> {
        let saved = self
            .connection
            .call(|connection| latest_answer(connection))
            .await?;
        Ok(saved)
    }

    pub(crate) async fn answer_averages(&self) -> Result<AnswerAverages, StorageError> {
        let averages = self
            .connection
            .call(|connection| answer_averages(connection))
            .await?;
        Ok(averages)
    }

    /// The first sounds of the answers archived from `today_unix_ms` on, or of the
    /// latest ones when there is none. `None` when no answer has one.
    pub(crate) async fn first_sounds(
        &self,
        today_unix_ms: i64,
    ) -> Result<Option<FirstSounds>, StorageError> {
        let sounds = self
            .connection
            .call(move |connection| first_sounds(connection, today_unix_ms))
            .await?;
        Ok(sounds)
    }

    /// Adds the time to first audio to `turn`'s report. It is written once: for a
    /// report that has one, or a turn without a report, this changes nothing and
    /// is not an error.
    pub(crate) async fn set_first_audio(
        &self,
        turn: TurnId,
        first_audio: Duration,
    ) -> Result<(), StorageError> {
        let first_audio_ms = millis(first_audio);
        self.connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                transaction.execute(
                    "UPDATE turn_reports SET first_audio_ms = ?2
                     WHERE turn_id = ?1 AND first_audio_ms IS NULL",
                    params![turn.0, first_audio_ms],
                )?;
                transaction.commit()
            })
            .await?;
        Ok(())
    }
}

/// Writes the report of `turn` inside the transaction that archives it.
pub(super) fn insert(
    transaction: &Transaction<'_>,
    turn: TurnId,
    report: &TurnReport,
) -> rusqlite::Result<()> {
    let tool = report.tool.as_ref();
    transaction.execute(
        "INSERT INTO turn_reports (
            turn_id, kind, total_ms, searched_memory, tool_name, tool_outcome, tool_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            turn.0,
            report.kind.as_sql(),
            millis(report.total),
            report.searched_memory,
            tool.map(|tool| tool.name.as_str()),
            tool.map(|tool| tool.outcome.as_sql()),
            tool.and_then(|tool| tool.elapsed).map(millis),
        ],
    )?;
    let mut statement = transaction.prepare(
        "INSERT INTO turn_report_stages (
            turn_id, stage, elapsed_ms, first_text_ms, input_tokens, cached_input_tokens,
            output_tokens
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for (number, stage) in (1_i64..).zip(&report.stages) {
        statement.execute(params![
            turn.0,
            number,
            stage.elapsed.map(millis),
            stage.first_text.map(millis),
            stage.input_tokens.map(saturated),
            stage.cached_input_tokens.map(saturated),
            stage.output_tokens.map(saturated),
        ])?;
    }
    Ok(())
}

fn latest_answer(connection: &SqliteConnection) -> rusqlite::Result<Option<SavedReport>> {
    let sql = format!(
        "SELECT r.turn_id FROM turn_reports r JOIN turns t ON t.id = r.turn_id
         WHERE {ANSWERED_PROMPT}
         ORDER BY r.turn_id DESC LIMIT 1"
    );
    match connection
        .query_row(&sql, [], |row| row.get(0))
        .optional()?
    {
        Some(turn) => saved_report(connection, TurnId(turn)),
        None => Ok(None),
    }
}

/// The report of `turn`, stages and all; `None` when it has none.
pub(super) fn saved_report(
    connection: &SqliteConnection,
    turn: TurnId,
) -> rusqlite::Result<Option<SavedReport>> {
    let Some(mut saved) = connection
        .query_row(
            "SELECT r.turn_id, r.kind, r.total_ms, r.searched_memory, r.tool_name,
                    r.tool_outcome, r.tool_ms, r.first_audio_ms, t.created_at_unix_ms
             FROM turn_reports r JOIN turns t ON t.id = r.turn_id
             WHERE r.turn_id = ?1",
            [turn.0],
            report_without_stages,
        )
        .optional()?
    else {
        return Ok(None);
    };
    let mut statement = connection.prepare(
        "SELECT elapsed_ms, first_text_ms, input_tokens, cached_input_tokens, output_tokens
         FROM turn_report_stages WHERE turn_id = ?1 ORDER BY stage",
    )?;
    saved.report.stages = statement
        .query_map([saved.turn_id.0], |row| {
            Ok(ModelStageReport {
                elapsed: duration(row, 0)?,
                first_text: duration(row, 1)?,
                input_tokens: unsigned(row, 2)?,
                cached_input_tokens: unsigned(row, 3)?,
                output_tokens: unsigned(row, 4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Some(saved))
}

fn answer_averages(connection: &SqliteConnection) -> rusqlite::Result<AnswerAverages> {
    // The newest answers are picked before anything is averaged, so one without a
    // value still takes its place. AVG, unlike SUM, cannot overflow.
    let sql = format!(
        "WITH answers AS (
             SELECT r.turn_id, r.total_ms, r.first_audio_ms
             FROM turn_reports r JOIN turns t ON t.id = r.turn_id
             WHERE {ANSWERED_PROMPT}
             ORDER BY r.turn_id DESC LIMIT ?1
         )
         SELECT CAST(ROUND(AVG(a.total_ms)) AS INTEGER), COUNT(a.total_ms),
                CAST(ROUND(AVG(s.first_text_ms)) AS INTEGER), COUNT(s.first_text_ms),
                CAST(ROUND(AVG(a.first_audio_ms)) AS INTEGER), COUNT(a.first_audio_ms)
         FROM answers a LEFT JOIN turn_report_stages s
           ON s.turn_id = a.turn_id
          AND s.stage = (SELECT MAX(stage) FROM turn_report_stages WHERE turn_id = a.turn_id)"
    );
    let limit = i64::try_from(AVERAGED_ANSWERS).unwrap_or(i64::MAX);
    connection.query_row(&sql, [limit], |row| {
        Ok(AnswerAverages {
            total: average(row, 0)?,
            first_text: average(row, 2)?,
            first_audio: average(row, 4)?,
        })
    })
}

fn first_sounds(
    connection: &SqliteConnection,
    today_unix_ms: i64,
) -> rusqlite::Result<Option<FirstSounds>> {
    let today = newest_first_sounds(connection, today_unix_ms, NO_LIMIT, AnswerPeriod::Today)?;
    if today.is_some() {
        return Ok(today);
    }
    let limit = i64::try_from(AVERAGED_ANSWERS).unwrap_or(i64::MAX);
    newest_first_sounds(connection, i64::MIN, limit, AnswerPeriod::Latest)
}

/// Over the newest `limit` first sounds of the answers archived from `from_unix_ms` on.
fn newest_first_sounds(
    connection: &SqliteConnection,
    from_unix_ms: i64,
    limit: i64,
    period: AnswerPeriod,
) -> rusqlite::Result<Option<FirstSounds>> {
    let sql = format!(
        "WITH heard AS (
             SELECT r.turn_id, r.first_audio_ms
             FROM turn_reports r JOIN turns t ON t.id = r.turn_id
             WHERE {ANSWERED_PROMPT} AND r.searched_memory = 0
               AND r.first_audio_ms IS NOT NULL AND t.created_at_unix_ms >= ?1
             ORDER BY r.turn_id DESC LIMIT ?2
         )
         SELECT CAST(ROUND(AVG(first_audio_ms)) AS INTEGER), COUNT(first_audio_ms),
                (SELECT first_audio_ms FROM heard ORDER BY turn_id DESC LIMIT 1)
         FROM heard"
    );
    connection.query_row(&sql, [from_unix_ms, limit], |row| {
        let (Some(average), Some(last)) = (average(row, 0)?, duration(row, 2)?) else {
            return Ok(None);
        };
        Ok(Some(FirstSounds {
            average,
            last,
            period,
        }))
    })
}

/// The mean in `column` and the count in the column after it.
fn average(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<Average>> {
    let Some(mean) = duration(row, column)? else {
        return Ok(None);
    };
    Ok(Some(Average {
        mean,
        counted: row.get(column + 1)?,
    }))
}

fn report_without_stages(row: &Row<'_>) -> rusqlite::Result<SavedReport> {
    let tool = match row.get::<_, Option<String>>(4)? {
        Some(name) => Some(ToolReport {
            name,
            outcome: ToolOutcome::from_sql(&row.get::<_, String>(5)?)?,
            elapsed: duration(row, 6)?,
        }),
        None => None,
    };
    let total_ms: i64 = row.get(2)?;
    Ok(SavedReport {
        turn_id: TurnId(row.get(0)?),
        created_at_unix_ms: row.get(8)?,
        report: TurnReport {
            kind: TurnKind::from_sql(&row.get::<_, String>(1)?)?,
            total: Duration::from_millis(non_negative(2, total_ms)?),
            searched_memory: row.get(3)?,
            tool,
            stages: Vec::new(),
        },
        first_audio: duration(row, 7)?,
    })
}

/// A number as SQLite can hold it.
pub(super) fn saturated(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// A duration as whole milliseconds.
pub(super) fn millis(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

fn non_negative(column: usize, value: i64) -> rusqlite::Result<u64> {
    u64::try_from(value).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(column, value))
}

pub(super) fn unsigned(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<u64>> {
    row.get::<_, Option<i64>>(column)?
        .map(|value| non_negative(column, value))
        .transpose()
}

pub(super) fn duration(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<Duration>> {
    Ok(unsigned(row, column)?.map(Duration::from_millis))
}

#[cfg(test)]
#[path = "../../tests/unit/storage/turn_reports_tests.rs"]
mod tests;
