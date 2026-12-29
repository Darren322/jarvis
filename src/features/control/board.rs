//! "Show the board": the work board, read from the ticket files, without the model.

use std::path::Path;

use super::Notice;
use crate::error_chain::error_chain;
use crate::features::{
    board::{self, Unread},
    panel::{PanelHandle, Showing},
};

const SHOWING: &str = "Showing the board.";
const NO_SCREEN: &str = "No screen is connected to show it on.";
const NOT_FOUND: &str = "I cannot find the board's files.";

/// The answer to `Command::ShowBoard`.
pub(crate) struct BoardReply {
    /// Printed only: the files the board left out, and how it went.
    pub(crate) printed: Vec<Notice>,
    /// Printed and said: why there is no board.
    pub(crate) said: Option<Notice>,
}

/// Runs `Command::ShowBoard`: reads the ticket files under `dir` and puts them on
/// the screen. With no ticket to show nothing opens. No model is involved.
pub(crate) async fn show_board(panels: &PanelHandle, dir: &Path) -> BoardReply {
    let mut printed = Vec::new();
    let read = match board::read(dir.to_owned()).await {
        Ok(read) => read,
        Err(error) => {
            printed.push(Notice::Warning(format!(
                "reading the board's files did not finish: {error}"
            )));
            return not_found(printed);
        }
    };
    printed.extend(read.unread.iter().map(left_out));
    let Some(panel) = read.panel else {
        printed.push(Notice::Warning(format!(
            "no ticket could be read in {}",
            dir.display()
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
