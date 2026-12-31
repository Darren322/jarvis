//! What a fact about a limit of his (an allergy, a diet, bad knees) means in daily
//! life (memory-quality 18). It goes when the fact goes.

use std::time::Duration;

use rusqlite::params;

use super::error::StorageError;
use super::facts::{Fact, FactId, FactsRepository, list_all};

/// Between two entries of a list in the table. No entry holds one.
const SEPARATOR: &str = "\n";

/// What to know beside a fact. Empty for a fact that limits nothing.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct LimitNote {
    /// What conflicts with the fact.
    pub(crate) avoid: Vec<String>,
    /// The words of a question it matters to.
    pub(crate) remind: Vec<String>,
}

impl FactsRepository {
    /// The facts nobody has looked at yet, oldest first.
    pub(crate) async fn without_limit_note(&self) -> Result<Vec<Fact>, StorageError> {
        let facts = self
            .connection
            .call(|connection| {
                let seen: Vec<i64> = connection
                    .prepare("SELECT fact_id FROM limit_notes")?
                    .query_map([], |row| row.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                let mut facts = list_all(connection)?;
                facts.retain(|fact| !seen.contains(&fact.id.0));
                Ok::<_, rusqlite::Error>(facts)
            })
            .await?;
        Ok(facts)
    }

    /// Whether a fact saved less than `age` ago has not been looked at yet.
    pub(crate) async fn has_new_without_limit_note(
        &self,
        age: Duration,
    ) -> Result<bool, StorageError> {
        let age_ms = i64::try_from(age.as_millis()).unwrap_or(i64::MAX);
        let is_waiting = self
            .connection
            .call(move |connection| {
                connection.query_row(
                    "SELECT EXISTS (
                         SELECT 1 FROM facts
                         WHERE created_at_unix_ms > unixepoch('subsec') * 1000 - ?1
                           AND id NOT IN (SELECT fact_id FROM limit_notes)
                     )",
                    params![age_ms],
                    |row| row.get(0),
                )
            })
            .await?;
        Ok(is_waiting)
    }

    /// Keeps `note` with the fact, unless the fact is gone by now. An empty one is
    /// kept too, so that the fact is not looked at again.
    pub(crate) async fn save_limit_note(
        &self,
        id: FactId,
        note: &LimitNote,
    ) -> Result<(), StorageError> {
        let avoid = note.avoid.join(SEPARATOR);
        let remind = note.remind.join(SEPARATOR);
        self.connection
            .call(move |connection| {
                connection.execute(
                    "INSERT OR REPLACE INTO limit_notes (fact_id, avoid, remind)
                     SELECT id, ?2, ?3 FROM facts WHERE id = ?1",
                    params![id.0, avoid, remind],
                )
            })
            .await?;
        Ok(())
    }

    /// The facts that limit him, each with its note, oldest first.
    pub(crate) async fn limits(&self) -> Result<Vec<(String, LimitNote)>, StorageError> {
        let limits = self
            .connection
            .call(|connection| {
                connection
                    .prepare(
                        "SELECT f.text, n.avoid, n.remind FROM limit_notes n
                         JOIN facts f ON f.id = n.fact_id
                         WHERE n.avoid <> '' ORDER BY f.id",
                    )?
                    .query_map([], |row| {
                        let list = |column: usize| {
                            row.get::<_, String>(column)
                                .map(|text| text.split(SEPARATOR).map(str::to_owned).collect())
                        };
                        Ok((
                            row.get(0)?,
                            LimitNote {
                                avoid: list(1)?,
                                remind: list(2)?,
                            },
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .await?;
        Ok(limits)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/storage/limit_notes_tests.rs"]
mod tests;
