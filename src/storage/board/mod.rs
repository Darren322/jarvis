//! What Darren did to the work board (work-board 03): its own two tables (schema
//! v10) and every SQL statement about them. The ticket files are not written; a
//! row holds what they do not say yet.
//!
//! `INSERT OR REPLACE` deletes the row it replaces, so a card moved again gets a
//! new, larger id.

use rusqlite::{Transaction, TransactionBehavior, params};
use tokio_rusqlite::Connection;

use super::error::StorageError;

mod types;

pub(crate) use types::{
    BoardEdit, FinishedRows, KeptChanges, KeptMove, KeptPlace, KeptTick, MoveId, TickId,
};

/// SQL for the work board.
#[derive(Clone)]
pub(crate) struct BoardRepository {
    pub(super) connection: Connection,
}

impl BoardRepository {
    pub(crate) async fn kept(&self) -> Result<KeptChanges, StorageError> {
        let kept = self
            .connection
            .call(|connection| {
                let transaction = connection.transaction()?;
                read(&transaction)
            })
            .await?;
        Ok(kept)
    }

    /// Deletes rows by their ids, so a change made since they were read stays.
    pub(crate) async fn forget(&self, finished: FinishedRows) -> Result<(), StorageError> {
        self.connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                delete(&transaction, &finished)?;
                transaction.commit()
            })
            .await?;
        Ok(())
    }

    /// Deletes the finished rows and applies `edit` in one transaction, and
    /// returns what is kept after it.
    pub(crate) async fn edit(
        &self,
        edit: BoardEdit,
        finished: FinishedRows,
    ) -> Result<KeptChanges, StorageError> {
        let kept = self
            .connection
            .call(move |connection| {
                let transaction =
                    connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
                delete(&transaction, &finished)?;
                apply(&transaction, &edit)?;
                let kept = read(&transaction)?;
                transaction.commit()?;
                Ok::<_, rusqlite::Error>(kept)
            })
            .await?;
        Ok(kept)
    }
}

fn delete(transaction: &Transaction<'_>, finished: &FinishedRows) -> rusqlite::Result<()> {
    for id in &finished.moves {
        transaction.execute("DELETE FROM board_moves WHERE id = ?1", [id.0])?;
    }
    for id in &finished.ticks {
        transaction.execute("DELETE FROM board_ticks WHERE id = ?1", [id.0])?;
    }
    Ok(())
}

fn apply(transaction: &Transaction<'_>, edit: &BoardEdit) -> rusqlite::Result<()> {
    match edit {
        BoardEdit::KeepMove {
            card,
            to,
            file_said,
        } => transaction.execute(
            "INSERT OR REPLACE INTO board_moves (card, place, file_said) VALUES (?1, ?2, ?3)",
            params![card, to, file_said],
        ),
        BoardEdit::DropMove { card } => {
            transaction.execute("DELETE FROM board_moves WHERE card = ?1", [card])
        }
        BoardEdit::KeepTick {
            card,
            check_text,
            met,
        } => transaction.execute(
            "INSERT OR REPLACE INTO board_ticks (card, check_text, met) VALUES (?1, ?2, ?3)",
            params![card, check_text, met],
        ),
        BoardEdit::DropTick { card, check_text } => transaction.execute(
            "DELETE FROM board_ticks WHERE card = ?1 AND check_text = ?2",
            params![card, check_text],
        ),
    }?;
    Ok(())
}

fn read(transaction: &Transaction<'_>) -> rusqlite::Result<KeptChanges> {
    let moves = transaction
        .prepare("SELECT id, card, place, file_said FROM board_moves ORDER BY id")?
        .query_map([], |row| {
            Ok(KeptMove {
                id: MoveId(row.get(0)?),
                card: row.get(1)?,
                to: row.get(2)?,
                file_said: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let ticks = transaction
        .prepare("SELECT id, card, check_text, met FROM board_ticks ORDER BY id")?
        .query_map([], |row| {
            Ok(KeptTick {
                id: TickId(row.get(0)?),
                card: row.get(1)?,
                check_text: row.get(2)?,
                met: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(KeptChanges { moves, ticks })
}

#[cfg(test)]
#[path = "../../../tests/unit/storage/board/board_tests.rs"]
mod tests;
