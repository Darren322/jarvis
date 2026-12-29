//! The work board, without the model: "show the board" (work-board 01), and the
//! moves and ticks from the screen (work-board 03).

use tokio::sync::mpsc;

use super::Notice;
use crate::error_chain::error_chain;
use crate::features::{
    board::{Board, BoardChange, ChangeError, Unread},
    panel::{PanelHandle, Showing},
};

const SHOWING: &str = "Showing the board.";
const NO_SCREEN: &str = "No screen is connected to show it on.";
const NOT_FOUND: &str = "I cannot find the board's files.";
const GONE: &str = "That card is no longer there.";
const NOT_SAVED: &str = "I cannot save that right now.";

/// The answer to `Command::ShowBoard`.
pub(crate) struct BoardReply {
    /// Printed only: the files the board left out, and how it went.
    pub(crate) printed: Vec<Notice>,
    /// Printed and said: why there is no board.
    pub(crate) said: Option<Notice>,
}

/// Runs `Command::ShowBoard`: reads the ticket files and the kept changes and
/// puts the board on the screen. With no ticket to show nothing opens. No model is
/// involved.
pub(crate) async fn show_board(panels: &PanelHandle, board: &Board) -> BoardReply {
    let mut printed = Vec::new();
    let read = match board.read().await {
        Ok(read) => read,
        Err(error) => {
            printed.push(Notice::Warning(format!(
                "reading the board's files did not finish: {error}"
            )));
            return not_found(printed);
        }
    };
    printed.extend(read.unread.iter().map(left_out));
    if let Some(error) = &read.unkept {
        printed.push(Notice::Warning(format!(
            "trouble with the board's kept moves and ticks: {}",
            error_chain(error)
        )));
    }
    let Some(panel) = read.panel else {
        printed.push(Notice::Warning(format!(
            "no ticket could be read in {}",
            board.dir().display()
        )));
        return not_found(printed);
    };
    printed.push(match panels.show_board(panel).await {
        Ok(Showing::OnScreen) => Notice::Info(SHOWING.to_owned()),
        Ok(Showing::NoScreen) => Notice::Info(NO_SCREEN.to_owned()),
        Err(error) => Notice::Warning(format!("could not show the board: {error}")),
    });
    BoardReply {
        printed,
        said: None,
    }
}

fn not_found(printed: Vec<Notice>) -> BoardReply {
    BoardReply {
        printed,
        said: Some(Notice::Info(NOT_FOUND.to_owned())),
    }
}

/// Takes the screen's moves and ticks, one after the other, until the screen's
/// server is gone. None replaces another.
///
/// Safe to drop at any `.await`: each change is one transaction.
pub(crate) async fn serve_board(
    mut changes: mpsc::Receiver<BoardChange>,
    panels: &PanelHandle,
    board: &Board,
) {
    while let Some(change) = changes.recv().await {
        if let Some(Notice::Warning(warning)) = change_board(panels, board, &change).await {
            eprintln!("Warning: {warning}");
        }
    }
}

/// Keeps one change and answers the board that shows: with the new board, or with
/// why not. A board that has been closed hears neither, and stays closed. The
/// notice is what the terminal is warned of.
async fn change_board(panels: &PanelHandle, board: &Board, change: &BoardChange) -> Option<Notice> {
    let (answered, warning) = match board.apply(change).await {
        Ok(panel) => (panels.update_board(panel).await, None),
        Err(error) => {
            let (reason, warning) = refusal(&error);
            let answered = panels
                .refuse_board_change(change.card().clone(), reason)
                .await;
            (answered, warning)
        }
    };
    match answered {
        Ok(()) => warning,
        Err(error) => Some(Notice::Warning(format!(
            "could not answer the board: {error}"
        ))),
    }
}

/// What the screen is told, and the warning when it is Jarvis's own trouble.
fn refusal(error: &ChangeError) -> (String, Option<Notice>) {
    match error {
        ChangeError::Gone => (GONE.to_owned(), None),
        ChangeError::NotDone { open: 1 } => {
            ("Not done yet. 1 check is still open.".to_owned(), None)
        }
        ChangeError::NotDone { open } => {
            (format!("Not done yet. {open} checks are still open."), None)
        }
        ChangeError::Unkept(_) | ChangeError::Read(_) => {
            let warning = format!("a change to the board was lost: {}", error_chain(error));
            (NOT_SAVED.to_owned(), Some(Notice::Warning(warning)))
        }
    }
}

/// The one warning for a file the board left out.
fn left_out(unread: &Unread) -> Notice {
    Notice::Warning(format!(
        "the board left out {}: {}",
        unread.path.display(),
        error_chain(&unread.reason)
    ))
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/board_tests.rs"]
mod tests;
