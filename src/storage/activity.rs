//! The newest answers and today's, for the activity page (observability 02), read
//! across `turns`, their reports, their code runs and their memory sources.
//!
//! This reads what was said back out of the archive, so the words of a forgotten
//! turn, and of a conversation marked as deleted, are left out by the query
//! itself. Only a turn that is a memory has a source, so only such a turn can
//! have been forgotten.

use std::time::Duration;

use rusqlite::{Connection as SqliteConnection, Row, params};
use tokio_rusqlite::Connection;

use super::code_runs::{self, CodeRunReport};
use super::error::StorageError;
use super::noting::TurnId;
use super::turn_reports::{self, TurnReport, duration};

/// Every answer there is: an archived turn that was run or asked of the cloud, or
/// was cut off before its report, and a code question that was stopped. A turn
/// from before there were reports is none of these. `run_id` is a code run's id.
const ANSWERS: &str = "WITH answers AS (
    SELECT t.id AS turn_id, c.id AS run_id, t.created_at_unix_ms AS at, t.outcome,
           r.kind, r.total_ms,
           CASE WHEN r.kind IS 'reminder' OR s.state IS 'forgotten'
                     OR d.deleted_at_unix_ms IS NOT NULL THEN NULL
                ELSE t.user_text END AS asked,
           CASE WHEN s.state IS 'forgotten' OR d.deleted_at_unix_ms IS NOT NULL THEN NULL
                ELSE t.assistant_text END AS replied
    FROM turns t
    JOIN sessions d ON d.id = t.session_id
    LEFT JOIN turn_reports r ON r.turn_id = t.id
    LEFT JOIN code_runs c ON c.turn_id = t.id
    LEFT JOIN sources s ON s.turn_id = t.id
    WHERE r.turn_id IS NOT NULL OR c.id IS NOT NULL
       OR (t.outcome = 'prompt_failed' AND t.id > (SELECT MIN(turn_id) FROM turn_reports))
    UNION ALL
    SELECT NULL, id, created_at_unix_ms, NULL, NULL, NULL, NULL, NULL
    FROM code_runs WHERE turn_id IS NULL
)";

/// Which answer this is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PastAnswerId {
    Turn(TurnId),
    /// A stopped code question, by its code run.
    Unarchived(i64),
}

/// How an answer ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Ending {
    Answered,
    Failed,
    /// Cut off or cancelled.
    Stopped,
}

/// Who worked on an answer, and what was kept of it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum PastRun {
    /// The model at home.
    Home {
        report: TurnReport,
        first_audio: Option<Duration>,
    },
    /// A question about the code; `None` for one asked before what it sent was
    /// kept.
    Cloud(Option<CodeRunReport>),
    /// Cut off before its run could be reported.
    CutOff,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct PastAnswer {
    pub(crate) id: PastAnswerId,
    pub(crate) at_unix_ms: i64,
    pub(crate) ending: Ending,
    /// What was said, for this Pi's screen only: never logged, traced or sent on.
    /// `None` for a reminder, a stopped code question, a forgotten turn and a
    /// deleted conversation.
    pub(crate) asked: Option<String>,
    /// As `asked`; `None` also when there was no answer.
    pub(crate) replied: Option<String>,
    pub(crate) run: PastRun,
}

/// Today's answers, however many.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TodayAnswers {
    pub(crate) answers: u32,
    pub(crate) failed: u32,
    /// The mean total of the questions the model at home answered; `None` with
    /// none.
    pub(crate) average: Option<Duration>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Activity {
    pub(crate) today: TodayAnswers,
    /// Newest first.
    pub(crate) newest: Vec<PastAnswer>,
}

/// SQL for the activity page.
#[derive(Clone)]
pub(crate) struct ActivityRepository {
    pub(super) connection: Connection,
}

impl ActivityRepository {
    /// The newest `limit` answers, and those from `today_unix_ms` on counted.
    pub(crate) async fn activity(
        &self,
        today_unix_ms: i64,
        limit: usize,
    ) -> Result<Activity, StorageError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let activity = self
            .connection
            .call(move |connection| {
                Ok::<_, rusqlite::Error>(Activity {
                    today: today(connection, today_unix_ms)?,
                    newest: newest(connection, limit)?,
                })
            })
            .await?;
        Ok(activity)
    }
}

fn today(connection: &SqliteConnection, from_unix_ms: i64) -> rusqlite::Result<TodayAnswers> {
    let sql = format!(
        "{ANSWERS}
         SELECT COUNT(*),
                COUNT(CASE WHEN outcome <> 'completed'
                            AND (kind IS NOT NULL OR run_id IS NOT NULL) THEN 1 END),
                CAST(ROUND(AVG(CASE WHEN kind = 'prompt' AND outcome = 'completed'
                                    THEN total_ms END)) AS INTEGER)
         FROM answers WHERE at >= ?1"
    );
    connection.query_row(&sql, [from_unix_ms], |row| {
        Ok(TodayAnswers {
            answers: row.get(0)?,
            failed: row.get(1)?,
            average: duration(row, 2)?,
        })
    })
}

fn newest(connection: &SqliteConnection, limit: i64) -> rusqlite::Result<Vec<PastAnswer>> {
    let sql = format!(
        "{ANSWERS}
         SELECT turn_id, run_id, at, outcome, kind IS NOT NULL, asked, replied
         FROM answers ORDER BY at DESC, turn_id DESC, run_id DESC LIMIT ?1"
    );
    let mut statement = connection.prepare(&sql)?;
    statement
        .query_map(params![limit], |row| past_answer(connection, row))?
        .collect()
}

fn past_answer(connection: &SqliteConnection, row: &Row<'_>) -> rusqlite::Result<PastAnswer> {
    let turn = row.get::<_, Option<i64>>(0)?.map(TurnId);
    let run_id: Option<i64> = row.get(1)?;
    let outcome: Option<String> = row.get(3)?;
    let has_report: bool = row.get(4)?;
    let id = match turn {
        Some(turn) => PastAnswerId::Turn(turn),
        None => PastAnswerId::Unarchived(row.get(1)?),
    };
    let report = match turn {
        Some(turn) if has_report => turn_reports::saved_report(connection, turn)?,
        Some(_) | None => None,
    };
    let run = match (report, run_id) {
        (Some(saved), _) => PastRun::Home {
            report: saved.report,
            first_audio: saved.first_audio,
        },
        (None, Some(run_id)) => PastRun::Cloud(code_runs::read(connection, run_id)?),
        (None, None) => PastRun::CutOff,
    };
    let ending = match (&run, outcome.as_deref()) {
        (PastRun::CutOff, _) | (_, None) => Ending::Stopped,
        (_, Some("completed")) => Ending::Answered,
        (_, Some(_)) => Ending::Failed,
    };
    Ok(PastAnswer {
        id,
        at_unix_ms: row.get(2)?,
        ending,
        asked: row.get(5)?,
        replied: row.get(6)?,
        run,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/storage/activity_tests.rs"]
mod tests;
