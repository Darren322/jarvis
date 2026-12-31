//! What Jarvis has already told without being asked (speaks-first S6), so that a
//! restart does not make him say it again. A row holds a key and a time, never the
//! sentence.

use rusqlite::{ToSql, params, types::ToSqlOutput};
use tokio_rusqlite::Connection;

use super::alerts::AlertsRepository;
use super::error::StorageError;

/// How a thing was told.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ToldHow {
    Said,
    /// Only on the screen, in the quiet hours; it may still be said after them.
    Shown,
}

impl ToSql for ToldHow {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(match self {
            Self::Said => "said",
            Self::Shown => "shown",
        }
        .into())
    }
}

/// Everything told so far, by key.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct ToldRows {
    /// With when it was said, in unix milliseconds.
    pub(crate) said: Vec<(String, i64)>,
    /// With when it was shown.
    pub(crate) shown: Vec<(String, i64)>,
}

/// SQL for what was told unasked.
#[derive(Clone)]
pub(crate) struct UnaskedRepository {
    pub(super) connection: Connection,
}

impl UnaskedRepository {
    /// The words of what was told, on the same SQLite worker.
    pub(crate) fn alerts(&self) -> AlertsRepository {
        AlertsRepository::new(self.connection.clone())
    }

    pub(crate) async fn told(&self) -> Result<ToldRows, StorageError> {
        let rows = self
            .connection
            .call(|connection| {
                let said = connection
                    .prepare("SELECT key, at_unix_ms FROM unasked_told WHERE how = ?1")?
                    .query_map([ToldHow::Said], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                let shown = connection
                    .prepare("SELECT key, at_unix_ms FROM unasked_told WHERE how = ?1")?
                    .query_map([ToldHow::Shown], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                Ok::<_, rusqlite::Error>(ToldRows { said, shown })
            })
            .await?;
        Ok(rows)
    }

    /// Stores that `key` was told. A second time changes nothing.
    pub(crate) async fn record(
        &self,
        key: String,
        how: ToldHow,
        at_unix_ms: i64,
    ) -> Result<(), StorageError> {
        self.connection
            .call(move |connection| {
                connection.execute(
                    "INSERT OR IGNORE INTO unasked_told (key, how, at_unix_ms)
                     VALUES (?1, ?2, ?3)",
                    params![key, how, at_unix_ms],
                )
            })
            .await?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/storage/unasked_tests.rs"]
mod tests;
