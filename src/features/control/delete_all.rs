//! "Delete all our conversations" (sessions 08), without the model: the question
//! that names how many there are, the wait for Darren's yes, and what a yes
//! does. The deleting itself is `delete_conversation`'s. No line here has a word
//! of a conversation.

use orb_protocol::MAX_CONVERSATIONS;
use tokio::time::Instant;

use super::conversations_page::open_list;
use super::delete_conversation::{DeleteAllHandle, Keeping, SpokenDelete};
use super::search_question::ANSWER_WINDOW;
use super::timer::TimerAnswer;
use crate::error_chain::error_chain;
use crate::features::conversation::ConversationSession;
use crate::features::panel::{PanelHandle, Showing};
use crate::storage::{ConversationsRepository, SessionId};

const NONE_TO_DELETE: &str = "There are no conversations to delete, sir.";
/// Said to a "no".
const KEPT: &str = "Okay, nothing is deleted, sir.";
const UNREAD: &str = "I cannot read our conversations, sir, so nothing is deleted.";
const NOT_DELETED: &str = "I cannot save that right now, sir. Nothing is deleted.";
const DONE: &str = "Done, sir.";
const DONE_WITH_AN_UNDO: &str = "Done, sir. You can undo it on the screen.";

/// What the question says can be done about it afterwards.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Promise {
    /// "You can undo it while the page is open."
    Undo,
    /// "for good", with no screen to undo it on.
    ForGood,
}

/// The question "Delete all ...?", until its yes or no. It holds what was listed
/// as it was asked: one that starts since is not deleted.
pub(crate) struct WaitingDeleteAll {
    ids: Vec<SessionId>,
    promise: Promise,
    until: Instant,
}

impl WaitingDeleteAll {
    fn new(ids: Vec<SessionId>, promise: Promise) -> Self {
        Self {
            ids,
            promise,
            until: Instant::now() + ANSWER_WINDOW,
        }
    }

    /// Whether a yes still counts.
    pub(crate) fn is_in_time(&self) -> bool {
        Instant::now() < self.until
    }

    fn question(&self) -> String {
        let which = match self.ids.len() {
            1 => "the one conversation".to_owned(),
            count => format!("all {count} conversations"),
        };
        match self.promise {
            Promise::Undo => {
                format!("Delete {which}, sir? You can undo it while the page is open.")
            }
            Promise::ForGood => format!("Delete {which} for good, sir?"),
        }
    }
}

/// What the loop says, and what follows from it.
pub(crate) struct DeleteAllReply {
    pub(crate) said: String,
    pub(crate) warning: Option<String>,
    /// The question, when `said` asks it.
    pub(crate) asks: Option<WaitingDeleteAll>,
    /// The conversation that was going on has ended: what was kept for it goes.
    pub(crate) has_left: bool,
}

impl DeleteAllReply {
    fn say(said: &str) -> Self {
        Self {
            said: said.to_owned(),
            warning: None,
            asks: None,
            has_left: false,
        }
    }

    fn ask(question: WaitingDeleteAll) -> Self {
        Self {
            said: question.question(),
            warning: None,
            asks: Some(question),
            has_left: false,
        }
    }

    fn warning(said: &str, warning: String) -> Self {
        Self {
            warning: Some(warning),
            ..Self::say(said)
        }
    }
}

/// Asks whether to delete every listed conversation, naming how many, and that it
/// is for good when no screen is there to undo it on.
pub(crate) async fn ask_to_delete_all(
    conversations: Option<&ConversationsRepository>,
    panels: &PanelHandle,
) -> DeleteAllReply {
    let Some(conversations) = conversations else {
        return DeleteAllReply::warning(
            UNREAD,
            "there are no conversations: local memory storage is unavailable".to_owned(),
        );
    };
    let ids = match conversations.listed_ids().await {
        Ok(ids) => ids,
        Err(error) => return unread(&error),
    };
    if ids.is_empty() {
        return DeleteAllReply::say(NONE_TO_DELETE);
    }
    let promise = if panels.has_screen().await {
        Promise::Undo
    } else {
        Promise::ForGood
    };
    DeleteAllReply::ask(WaitingDeleteAll::new(ids, promise))
}

/// Acts on the yes or no to `question`. After a yes the page opens first: with an
/// undo promised and no screen left, nothing is deleted and he is asked again.
/// Then the present conversation ends, so that what he says next is in a new one,
/// and the rest is deleted.
pub(crate) async fn answer_delete_all(
    question: WaitingDeleteAll,
    answer: TimerAnswer,
    session: &mut ConversationSession,
    panels: &PanelHandle,
    delete_all: Option<&DeleteAllHandle>,
) -> DeleteAllReply {
    match answer {
        TimerAnswer::No => return DeleteAllReply::say(KEPT),
        TimerAnswer::Yes => {}
    }
    let Some(delete_all) = delete_all else {
        return DeleteAllReply::say(NOT_DELETED);
    };
    let keeping = match question.promise {
        Promise::ForGood => Keeping::ForGood,
        Promise::Undo => {
            let Some(conversations) = session.conversations_repository() else {
                return DeleteAllReply::say(UNREAD);
            };
            let read = match conversations.newest(MAX_CONVERSATIONS).await {
                Ok(read) => read,
                Err(error) => return unread(&error),
            };
            match open_list(panels, &read).await {
                Ok(Showing::OnScreen) => Keeping::Undoable {
                    opening: panels.conversations_opening(),
                },
                Ok(Showing::NoScreen) | Err(_) => {
                    let again = WaitingDeleteAll::new(question.ids, Promise::ForGood);
                    return DeleteAllReply::ask(again);
                }
            }
        }
    };
    if let Err(error) = session.leave().await {
        return DeleteAllReply::warning(
            NOT_DELETED,
            format!(
                "no new conversation could be started: {}",
                error_chain(&error)
            ),
        );
    }
    let said = match delete_all.delete(question.ids, keeping).await {
        SpokenDelete::Done => match keeping {
            Keeping::Undoable { .. } => DONE_WITH_AN_UNDO,
            Keeping::ForGood => DONE,
        },
        SpokenDelete::Nothing => NONE_TO_DELETE,
        SpokenDelete::Failed => NOT_DELETED,
    };
    DeleteAllReply {
        has_left: true,
        ..DeleteAllReply::say(said)
    }
}

fn unread(error: &crate::storage::StorageError) -> DeleteAllReply {
    DeleteAllReply::warning(
        UNREAD,
        format!("the conversations could not be read: {error}"),
    )
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/delete_all_tests.rs"]
mod tests;
