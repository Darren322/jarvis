//! Deleting a conversation on the conversations page (sessions 05), without the
//! model: the bin, its undo, and the erase once the undo has passed. No line
//! written to the terminal carries a word of a conversation.

use orb_protocol::MAX_CONVERSATIONS;
use tokio::sync::{mpsc, oneshot, watch};

use super::conversations_page::{GONE, UNREADABLE, conversations_panel, session_id};
use super::memory_page::NOT_SAVED;
use crate::error_chain::error_chain;
use crate::features::panel::PanelHandle;
use crate::storage::{ConversationsRepository, Marking, MemoryRepository, SessionId};

/// A tap on the bin or on "Undo". Untrusted input: the id is whatever the screen
/// sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConversationTouch {
    Delete(u64),
    Restore(u64),
}

/// What the page asks of the loop that holds the conversation.
#[derive(Debug)]
pub(crate) enum ConversationPress {
    /// "Continue" was tapped: end what runs, then carry this one on.
    Continue(SessionId),
    End(EndConversation),
}

/// Asks the loop to start a new conversation, so that the one going on can be
/// deleted.
#[derive(Debug)]
pub(crate) struct EndConversation {
    id: SessionId,
    present: watch::Receiver<Option<SessionId>>,
    ended: oneshot::Sender<bool>,
}

impl EndConversation {
    /// Whether it is still going on. When it is not, nothing may be ended for it.
    pub(crate) fn is_wanted(&self) -> bool {
        *self.present.borrow() == Some(self.id)
    }

    /// `has_ended` is false when no new conversation could be started: then it
    /// goes on, and is not deleted.
    pub(crate) fn answer(self, has_ended: bool) {
        let _ = self.ended.send(has_ended);
    }
}

/// The conversation that can be put back.
struct Undo {
    id: SessionId,
    title: String,
    /// The opening of the page it was deleted on, or `None` when the page had
    /// closed by then. The undo lasts as long as that opening.
    opening: Option<u64>,
}

/// Takes the screen's deletes and undos until the screen's server is gone. It never
/// opens the page.
///
/// What can be undone is one value here, in memory only: the conversation deleted
/// last. This is the only task that marks, restores or erases while Jarvis runs,
/// and it does one thing at a time, so an erase never meets an undo that is live.
///
/// Safe to drop at any `.await`: each step in storage is safe to stop, and what is
/// still marked is erased at the next start.
pub(crate) async fn serve_conversations(
    mut touches: mpsc::Receiver<ConversationTouch>,
    panels: &PanelHandle,
    conversations: Option<&ConversationsRepository>,
    memories: Option<&MemoryRepository>,
    presses: mpsc::Sender<ConversationPress>,
) {
    // Without the archive the page never opens, so there is nothing to tap.
    let (Some(conversations), Some(memories)) = (conversations, memories) else {
        return;
    };
    let mut bin = Bin {
        panels,
        conversations,
        memories,
        presses,
        undo: None,
    };
    let mut shown = panels.watch_shown();
    loop {
        if bin.undo_has_passed() {
            // Looked at after the page: an "Undo" tapped just before the page was
            // closed is in the queue by now, and what is erased cannot come back.
            match touches.try_recv() {
                Ok(touch) => bin.touched(touch).await,
                Err(_) => {
                    bin.undo = None;
                    bin.erase().await;
                }
            }
            continue;
        }
        tokio::select! {
            biased;
            touch = touches.recv() => match touch {
                Some(touch) => {
                    // Answered with the list, which is all an earlier change calls for.
                    shown.mark_unchanged();
                    bin.touched(touch).await;
                }
                None => return,
            },
            // Asked for again while it shows, it was sent without the undo.
            Ok(()) = shown.changed() => {
                if bin.undo.is_some() && !bin.undo_has_passed() {
                    bin.refresh().await;
                }
            }
        }
    }
}

struct Bin<'a> {
    panels: &'a PanelHandle,
    conversations: &'a ConversationsRepository,
    memories: &'a MemoryRepository,
    presses: mpsc::Sender<ConversationPress>,
    undo: Option<Undo>,
}

impl Bin<'_> {
    fn undo_has_passed(&self) -> bool {
        self.undo.as_ref().is_some_and(|undo| {
            undo.opening.is_none() || undo.opening != self.panels.conversations_opening()
        })
    }

    /// Makes one tap's change and answers the page that shows: with the list as it
    /// now is, or with why the change was not made.
    async fn touched(&mut self, touch: ConversationTouch) {
        let (id, refused) = match touch {
            ConversationTouch::Delete(id) => (id, self.delete(session_id(id)).await),
            ConversationTouch::Restore(id) => (id, self.restore(session_id(id)).await),
        };
        // Before the reason, which ends the wait on the screen: what can be undone
        // may have changed though the delete failed.
        let is_listed = self.refresh().await;
        if let Some(reason) = refused.or((!is_listed).then_some(UNREADABLE)) {
            let answered = self.panels.refuse_conversation(id, reason.to_owned());
            if let Err(error) = answered.await {
                eprintln!("Warning: could not answer the conversations page: {error}");
            }
        }
    }

    /// Deletes a conversation, or gives why it was not.
    async fn delete(&mut self, id: SessionId) -> Option<&'static str> {
        // Asked first: an id that names nothing must not cost him the undo.
        match self.conversations.is_listed(id).await {
            Ok(true) => {}
            Ok(false) => return Some(GONE),
            Err(error) => return Some(not_saved(&error)),
        }
        let present = self.conversations.present();
        loop {
            let is_present = *present.borrow() == Some(id);
            if is_present && !self.end(id).await {
                return Some(NOT_SAVED);
            }
            // The erase takes every marked one. So the one deleted before goes now,
            // while this one is not marked. When that fails it stays marked for the
            // next erase.
            if self.undo.is_some() && self.erase().await {
                self.undo = None;
            }
            let marking = self
                .memories
                .mark_conversation_deleted(id, present.clone())
                .await;
            match marking {
                Ok(Marking::Marked { title }) => {
                    self.undo = Some(Undo {
                        id,
                        title,
                        opening: self.panels.conversations_opening(),
                    });
                    return None;
                }
                // He went back to it meanwhile.
                Ok(Marking::Present) => {}
                Ok(Marking::Gone) => return Some(GONE),
                Err(error) => return Some(not_saved(&error)),
            }
        }
    }

    /// Puts the conversation deleted last back, or gives why not. For any other
    /// there is nothing to do. The page may have closed since the tap.
    async fn restore(&mut self, id: SessionId) -> Option<&'static str> {
        self.undo.as_ref().filter(|undo| undo.id == id)?;
        match self.memories.restore_conversation(id).await {
            Ok(is_back) => {
                self.undo = None;
                (!is_back).then_some(GONE)
            }
            Err(error) => Some(not_saved(&error)),
        }
    }

    /// Has the loop end the conversation that is going on. Whether it did.
    async fn end(&self, id: SessionId) -> bool {
        let (ended, answer) = oneshot::channel();
        let press = ConversationPress::End(EndConversation {
            id,
            present: self.conversations.present(),
            ended,
        });
        self.presses.send(press).await.is_ok() && answer.await.unwrap_or(false)
    }

    /// Erases every marked conversation. Whether it did: one that failed is tried
    /// again by the next erase, or at the next start.
    async fn erase(&self) -> bool {
        let erased = self.memories.erase_deleted_conversations().await;
        if let Err(error) = &erased {
            eprintln!(
                "Warning: a deleted conversation is not erased yet: {}",
                error_chain(error)
            );
        }
        erased.is_ok()
    }

    /// Sends the list as it is now to the page that shows it. Whether it could be
    /// read.
    async fn refresh(&self) -> bool {
        match self.conversations.newest(MAX_CONVERSATIONS).await {
            Ok(read) => {
                let removed = self
                    .undo
                    .as_ref()
                    .map(|undo| (undo.id, undo.title.as_str()));
                let page = conversations_panel(&read, removed, &jiff::Zoned::now());
                if let Err(error) = self.panels.update_conversations(page).await {
                    eprintln!("Warning: could not answer the conversations page: {error}");
                }
                true
            }
            Err(error) => {
                eprintln!("Warning: the conversations could not be read: {error}");
                false
            }
        }
    }
}

/// Warns the terminal of a tap that was lost, and gives what the page is told.
fn not_saved(error: &(dyn std::error::Error + 'static)) -> &'static str {
    eprintln!(
        "Warning: a tap on the conversations page was lost: {}",
        error_chain(error)
    );
    NOT_SAVED
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/delete_conversation_tests.rs"]
mod tests;
