//! What Jarvis told Darren by himself (speaks-first 07), kept so that he can
//! read it later. Unlike `unasked_told`, which keeps only keys, and for good, a
//! row holds the words and goes after a while.
//!
//! The words may hold calendar titles: they go to this Pi's screen and nowhere
//! else.

use rusqlite::{
    Connection as Database, ToSql, TransactionBehavior, params,
    types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef},
};
use tokio::sync::watch;
use tokio_rusqlite::Connection;

use super::error::StorageError;

/// What an alert is of.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AlertKind {
    Event,
    Summary,
    Timer,
    Notice,
}

impl AlertKind {
    const fn as_sql(self) -> &'static str {
        match self {
            Self::Event => "event",
            Self::Summary => "summary",
            Self::Timer => "timer",
            Self::Notice => "notice",
        }
    }
}

impl ToSql for AlertKind {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(self.as_sql().into())
    }
}

impl FromSql for AlertKind {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let word = value.as_str()?;
        [Self::Event, Self::Summary, Self::Timer, Self::Notice]
            .into_iter()
            .find(|kind| kind.as_sql() == word)
            .ok_or(FromSqlError::InvalidType)
    }
}

/// An alert's id. A later alert always has a larger one, also after the earlier
/// ones are gone.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct AlertId(pub(crate) i64);

/// An alert to keep.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct NewAlert {
    pub(crate) kind: AlertKind,
    /// Names the thing told, so it is kept once also when it is told again.
    pub(crate) key: String,
    /// What the screen shows.
    pub(crate) text: String,
    /// What may be said of it with no screen: no calendar title.
    pub(crate) aloud: String,
}

/// An alert as it was kept.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Alert {
    pub(crate) id: AlertId,
    pub(crate) kind: AlertKind,
    pub(crate) text: String,
    pub(crate) aloud: String,
    pub(crate) at_unix_ms: i64,
    pub(crate) is_seen: bool,
}

/// SQL for the alerts. Make it once: clones share what they tell of changes.
#[derive(Clone)]
pub(crate) struct AlertsRepository {
    connection: Connection,
    /// Told after every commit that adds an alert.
    added: watch::Sender<()>,
    /// How many alerts are not seen, as of the last change.
    unseen: watch::Sender<usize>,
}

impl AlertsRepository {
    pub(super) fn new(connection: Connection) -> Self {
        Self {
            connection,
            added: watch::Sender::new(()),
            unseen: watch::Sender::new(0),
        }
    }

    /// Follows the alerts added from now on.
    pub(crate) fn added(&self) -> watch::Receiver<()> {
        self.added.subscribe()
    }

    /// Follows how many alerts are not seen. Read by [`Self::drop_older`] first:
    /// until then it is 0.
    pub(crate) fn unseen(&self) -> watch::Receiver<usize> {
        self.unseen.subscribe()
    }

    /// Keeps `alert` as told at `at_unix_ms`, and drops the alerts told before
    /// `keep_from_unix_ms`, in one transaction. An alert whose key is kept
    /// already changes nothing.
    pub(crate) async fn add(
        &self,
        alert: NewAlert,
        at_unix_ms: i64,
        keep_from_unix_ms: i64,
    ) -> Result<(), StorageError> {
        let (added, unseen) = (self.added.clone(), self.unseen.clone());
        self.connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                delete_older(&transaction, keep_from_unix_ms)?;
                let inserted = transaction.execute(
                    "INSERT INTO alerts (key, kind, text, aloud, at_unix_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(key) DO NOTHING",
                    params![alert.key, alert.kind, alert.text, alert.aloud, at_unix_ms],
                )?;
                transaction.commit()?;
                // Told here, so a caller that stopped waiting still tells it.
                // The row before the count: whoever shows it reads through this
                // same thread, so has the count by then, and marks it as seen
                // before the screen is told of one more.
                if inserted > 0 {
                    added.send_replace(());
                }
                publish(&unseen, connection)
            })
            .await?;
        Ok(())
    }

    /// Drops the alerts told before `keep_from_unix_ms`.
    pub(crate) async fn drop_older(&self, keep_from_unix_ms: i64) -> Result<(), StorageError> {
        let unseen = self.unseen.clone();
        self.connection
            .call(move |connection| {
                delete_older(connection, keep_from_unix_ms)?;
                publish(&unseen, connection)
            })
            .await?;
        Ok(())
    }

    /// The `limit` newest alerts, newest first.
    pub(crate) async fn newest(&self, limit: usize) -> Result<Vec<Alert>, StorageError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let alerts = self
            .connection
            .call(move |connection| {
                connection
                    .prepare(
                        "SELECT id, kind, text, aloud, at_unix_ms, seen
                         FROM alerts ORDER BY id DESC LIMIT ?1",
                    )?
                    .query_map([limit], |row| {
                        Ok(Alert {
                            id: AlertId(row.get(0)?),
                            kind: row.get(1)?,
                            text: row.get(2)?,
                            aloud: row.get(3)?,
                            at_unix_ms: row.get(4)?,
                            is_seen: row.get(5)?,
                        })
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .await?;
        Ok(alerts)
    }

    /// Marks `ids` as seen, and no other.
    pub(crate) async fn mark_seen(&self, ids: Vec<AlertId>) -> Result<(), StorageError> {
        let unseen = self.unseen.clone();
        self.connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                {
                    let mut mark =
                        transaction.prepare("UPDATE alerts SET seen = 1 WHERE id = ?1")?;
                    for id in ids {
                        mark.execute([id.0])?;
                    }
                }
                transaction.commit()?;
                publish(&unseen, connection)
            })
            .await?;
        Ok(())
    }
}

fn delete_older(connection: &Database, keep_from_unix_ms: i64) -> rusqlite::Result<()> {
    connection.execute(
        "DELETE FROM alerts WHERE at_unix_ms < ?1",
        [keep_from_unix_ms],
    )?;
    Ok(())
}

/// Tells how many are not seen, when that changed.
fn publish(unseen: &watch::Sender<usize>, connection: &Database) -> rusqlite::Result<()> {
    let count: i64 =
        connection.query_row("SELECT COUNT(*) FROM alerts WHERE seen = 0", [], |row| {
            row.get(0)
        })?;
    let count = usize::try_from(count).unwrap_or_default();
    unseen.send_if_modified(|told| {
        let is_new = *told != count;
        *told = count;
        is_new
    });
    Ok(())
}

#[cfg(test)]
#[path = "../../tests/unit/storage/alerts_tests.rs"]
mod tests;
