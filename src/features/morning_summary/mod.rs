//! The first tap or call of the day, whenever it comes, tells Darren what the day
//! holds (speaks-first 03).
//!
//! It makes no request and runs no model (S5): the events are the last ones the
//! event warnings read, and the cards are those of the work board. Once a day is
//! what [`Unasked`] notes, so it holds after a restart too.

mod wording;

use std::{future::Future, path::PathBuf, time::Duration};

use orb_protocol::BuiltPanel;
use thiserror::Error;
use tokio::{sync::watch, task::JoinError, time::timeout};

use crate::error_chain::error_chain;
use crate::features::board::{Board, BoardRead, UnreadReason};
use crate::features::event_warnings::LastRead;
use crate::features::unasked::{SayingKey, Unasked};

/// The local hour in which a day begins. A tap after midnight and before it still
/// belongs to the evening, and must not take the summary of the day to come.
const DAY_BEGINS_HOUR: i8 = 4;
/// The longest a tap waits for the board's files to be read.
const BOARD_DEADLINE: Duration = Duration::from_millis(500);

/// What an interface tells without being asked: what [`Unasked`] chooses while
/// idle, and the morning summary at a tap.
pub(crate) struct Unprompted {
    pub(crate) unasked: Unasked,
    /// The events the summary is made from.
    pub(crate) calendar: watch::Receiver<Option<LastRead>>,
}

/// The summary of one morning, noted as said.
pub(crate) struct MorningSummary {
    /// Said and shown.
    pub(crate) line: String,
    /// Opened on the screen with it.
    pub(crate) panel: Option<BuiltPanel>,
    /// What did not work while it was made.
    pub(crate) warnings: Vec<String>,
}

/// Why the board has no part in the summary.
#[derive(Debug, Error)]
enum BoardLeftOut {
    #[error("it was not read within {} ms", BOARD_DEADLINE.as_millis())]
    TimedOut,
    #[error("reading it did not finish")]
    Read(#[from] JoinError),
    #[error("{} could not be used", path.display())]
    Unreadable {
        path: PathBuf,
        #[source]
        reason: UnreadReason,
    },
}

impl Unprompted {
    /// The summary this tap brings, or `None` before `DAY_BEGINS_HOUR` and once one
    /// was said today. It is noted as said before it is returned, so after a
    /// crash it may be lost but is never said twice. Dropped while the board is
    /// read, nothing is noted.
    pub(crate) async fn morning_summary(&mut self, board: &Board) -> Option<MorningSummary> {
        let now = self.unasked.now()?;
        if now.hour() < DAY_BEGINS_HOUR {
            return None;
        }
        let key = SayingKey(format!("summary:{}", now.date()));
        if self.unasked.was_said(&key) {
            return None;
        }
        let mut warnings = Vec::new();
        let waiting = waiting_cards(board.read()).await.unwrap_or_else(|error| {
            warnings.push(format!(
                "the board was left out of the morning summary: {}",
                error_chain(&error)
            ));
            0
        });
        let (line, panel) = wording::summary(self.calendar.borrow().as_ref(), waiting, &now);
        if let Err(error) = self.unasked.record_said(&key).await {
            warnings.push(format!(
                "that the morning summary was said could not be saved: {}",
                error_chain(&error)
            ));
        }
        Some(MorningSummary {
            line,
            panel,
            warnings,
        })
    }
}

/// How many cards wait for Darren, by what `read` gives within
/// [`BOARD_DEADLINE`]. With no board there are none.
async fn waiting_cards(
    read: impl Future<Output = Result<BoardRead, JoinError>>,
) -> Result<u32, BoardLeftOut> {
    let read = timeout(BOARD_DEADLINE, read)
        .await
        .map_err(|_| BoardLeftOut::TimedOut)??;
    match read.panel {
        Some(board) => Ok(board.waiting().total),
        None => match read.unread.into_iter().next() {
            Some(unread) => Err(BoardLeftOut::Unreadable {
                path: unread.path,
                reason: unread.reason,
            }),
            None => Ok(0),
        },
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/morning_summary/morning_summary_tests.rs"]
mod tests;
