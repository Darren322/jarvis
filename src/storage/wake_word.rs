//! Whether Darren wants Jarvis to listen for his name (wake-word W5), so that
//! it is remembered after a restart.

use rusqlite::{OptionalExtension, TransactionBehavior};
use tokio_rusqlite::Connection;

use super::error::StorageError;

/// What is wanted of listening for the name.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum WakeWordSwitch {
    On,
    Off,
}

/// SQL for the one row of `wake_word_switch`.
#[derive(Clone)]
pub(crate) struct WakeWordRepository {
    pub(super) connection: Connection,
}

impl WakeWordRepository {
    /// What was stored last; `On` when nothing ever was.
    pub(crate) async fn stored(&self) -> Result<WakeWordSwitch, StorageError> {
        let is_on: Option<bool> = self
            .connection
            .call(|connection| {
                connection
                    .query_row(
                        "SELECT is_on FROM wake_word_switch WHERE id = 1",
                        [],
                        |row| row.get(0),
                    )
                    .optional()
            })
            .await?;
        Ok(match is_on {
            Some(false) => WakeWordSwitch::Off,
            Some(true) | None => WakeWordSwitch::On,
        })
    }

    pub(crate) async fn store(&self, switch: WakeWordSwitch) -> Result<(), StorageError> {
        let is_on = switch == WakeWordSwitch::On;
        self.connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                transaction.execute(
                    "INSERT INTO wake_word_switch (id, is_on) VALUES (1, ?1)
                     ON CONFLICT (id) DO UPDATE SET is_on = excluded.is_on",
                    [is_on],
                )?;
                transaction.commit()
            })
            .await?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/unit/storage/wake_word_tests.rs"]
mod tests;
