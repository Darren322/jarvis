//! Deleting conversations on the conversations page (sessions 05), and all of
//! them there or after a spoken yes (sessions 08), without the model: the bin,
//! its undo, and the erase once the undo has passed. No line written to the
//! terminal carries a word of a conversation.

use orb_protocol::MAX_CONVERSATIONS;
use tokio::sync::{mpsc, oneshot, watch};

use super::conversations_page::{GONE, UNREADABLE, conversations_panel, session_id};
use super::memory_page::NOT_SAVED;
use crate::error_chain::error_chain;
use crate::features::panel::PanelHandle;
use crate::storage::{
    ConversationsRepository, Marking, MarkingAll, MemoryRepository, SessionId, StorageError,
};

/// Why a delete of all of them on the page did nothing.
const NONE_TO_DELETE: &str = "There are no conversations to delete.";
/// Spoken deletes waiting for the task: the loop waits for each one's answer.
const DELETE_ALL_QUEUE: usize = 1;

/// A tap on the bin, on "Delete all" or on "Undo". Untrusted input: the id is
/// whatever the screen sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConversationTouch {
    Delete(u64),
    Restore(u64),
    DeleteAll,
    /// "Undo" after a delete of all of them.
    RestoreAll,
}

/// How what a spoken yes deletes can be undone, as the question he answered put
/// it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Keeping {
    /// While this opening of the page shows; `None` when it has closed already.
    Undoable { opening: Option<u64> },
    /// Not at all: it is erased at once.
    ForGood,
}

/// What came of a spoken "delete all".
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SpokenDelete {
    Done,
    /// None of those asked for was still listed.
    Nothing,
    /// Nothing is deleted.
    Failed,
}

/// A spoken yes to "delete all", for the task that deletes.
pub(crate) struct DeleteAll {
    ids: Vec<SessionId>,
    keeping: Keeping,
    answer: oneshot::Sender<SpokenDelete>,
}

/// How the loop has conversations deleted after a spoken yes. Cheap to clone.
#[derive(Clone)]
pub(crate) struct DeleteAllHandle {
    requests: mpsc::Sender<DeleteAll>,
}

impl DeleteAllHandle {
    /// Deletes those of `ids` that are still listed, and waits for that to be
    /// done. The conversation that is going on must have been left before: the
    /// task cannot have the loop end it while the loop waits here.
    pub(super) async fn delete(&self, ids: Vec<SessionId>, keeping: Keeping) -> SpokenDelete {
        let (answer, done) = oneshot::channel();
        let request = DeleteAll {
            ids,
            keeping,
            answer,
        };
        if self.requests.send(request).await.is_err() {
            return SpokenDelete::Failed;
        }
        done.await.unwrap_or(SpokenDelete::Failed)
    }
}

/// A handle for the loop and what [`serve_conversations`] serves it from.
pub(crate) fn delete_all_channel() -> (DeleteAllHandle, mpsc::Receiver<DeleteAll>) {
    let (requests, queue) = mpsc::channel(DELETE_ALL_QUEUE);
    (DeleteAllHandle { requests }, queue)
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

/// What the one undo puts back.
pub(super) enum Removed {
    /// The conversation the bin took, listed by `title`.
    One { id: SessionId, title: String },
    /// Those one "delete all" marked. He knows of the `listed`, never none.
    All { ids: Vec<SessionId>, listed: usize },
}

struct Undo {
    removed: Removed,
    /// The opening of the page it was deleted on, or `None` when the page had
    /// closed by then. The undo lasts as long as that opening.
    opening: Option<u64>,
}

/// Takes the screen's deletes and undos, and the spoken yes to "delete all", for
/// as long as Jarvis runs. It never opens the page.
///
/// What can be undone is one value here, in memory only: what was deleted last.
/// This is the only task that marks, restores or erases while Jarvis runs, and it
/// does one thing at a time, so an erase never meets an undo that is live.
///
/// Safe to drop at any `.await`: each step in storage is safe to stop, and what is
/// still marked is erased at the next start.
pub(crate) async fn serve_conversations(
    mut touches: mpsc::Receiver<ConversationTouch>,
    mut spoken: mpsc::Receiver<DeleteAll>,
    panels: &PanelHandle,
    conversations: Option<&ConversationsRepository>,
    memories: Option<&MemoryRepository>,
    presses: mpsc::Sender<ConversationPress>,
) {
    // Without the archive the page never opens, and there is nothing to delete.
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
            Some(touch) = touches.recv() => {
                // Answered with the list, which is all an earlier change calls for.
                shown.mark_unchanged();
                bin.touched(touch).await;
            }
            Some(request) = spoken.recv() => {
                shown.mark_unchanged();
                bin.delete_all_said(request).await;
            }
            // Asked for again while it shows, it was sent without the undo.
            Ok(()) = shown.changed() => {
                if bin.undo.is_some() && !bin.undo_has_passed() {
                    bin.refresh().await;
                }
            }
            else => return,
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
            ConversationTouch::Delete(id) => (Some(id), self.delete(session_id(id)).await),
            ConversationTouch::Restore(id) => (Some(id), self.restore(Some(session_id(id))).await),
            ConversationTouch::DeleteAll => (None, self.delete_all_tapped().await),
            ConversationTouch::RestoreAll => (None, self.restore(None).await),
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
            self.erase_the_one_before().await;
            let marking = self
                .memories
                .mark_conversation_deleted(id, present.clone())
                .await;
            match marking {
                Ok(Marking::Marked { title }) => {
                    self.undo = Some(Undo {
                        removed: Removed::One { id, title },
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

    /// Deletes every conversation that is listed as the tap arrives, or gives why
    /// not. One that starts while the present one ends is not among them.
    async fn delete_all_tapped(&mut self) -> Option<&'static str> {
        let ids = match self.conversations.listed_ids().await {
            Ok(ids) => ids,
            Err(error) => return Some(not_saved(&error)),
        };
        let present = self.conversations.present();
        loop {
            let going_on = (*present.borrow()).filter(|id| ids.contains(id));
            if let Some(id) = going_on
                && !self.end(id).await
            {
                return Some(NOT_SAVED);
            }
            match self.mark_all(&ids).await {
                Ok(MarkingAll::Marked { listed: 0, .. }) => return Some(NONE_TO_DELETE),
                Ok(MarkingAll::Marked { ids, listed }) => {
                    self.undo = Some(Undo {
                        removed: Removed::All { ids, listed },
                        opening: self.panels.conversations_opening(),
                    });
                    return None;
                }
                // He went back to one meanwhile.
                Ok(MarkingAll::Present) => {}
                Err(error) => return Some(not_saved(&error)),
            }
        }
    }

    /// Deletes what a spoken yes asked for, and answers the loop, which has left
    /// the present conversation and waits.
    async fn delete_all_said(&mut self, request: DeleteAll) {
        let DeleteAll {
            ids,
            keeping,
            answer,
        } = request;
        let outcome = match self.mark_all(&ids).await {
            Ok(MarkingAll::Marked { listed: 0, .. }) => SpokenDelete::Nothing,
            Ok(MarkingAll::Marked { ids, listed }) => {
                match keeping {
                    Keeping::Undoable { opening } => {
                        self.undo = Some(Undo {
                            removed: Removed::All { ids, listed },
                            opening,
                        });
                    }
                    Keeping::ForGood => {
                        self.undo = None;
                        self.erase().await;
                    }
                }
                SpokenDelete::Done
            }
            // Cannot be: the loop left the present one before it asked.
            Ok(MarkingAll::Present) => SpokenDelete::Failed,
            Err(error) => {
                eprintln!(
                    "Warning: the conversations could not be deleted: {}",
                    error_chain(&error)
                );
                SpokenDelete::Failed
            }
        };
        self.refresh().await;
        let _ = answer.send(outcome);
    }

    /// Marks those of `ids` still listed, as one delete. With none left to mark,
    /// the one deleted before keeps its undo, so that asking twice costs nothing.
    async fn mark_all(&mut self, ids: &[SessionId]) -> Result<MarkingAll, StorageError> {
        let listed = self.conversations.listed_ids().await?;
        if !ids.iter().any(|id| listed.contains(id)) {
            return Ok(MarkingAll::Marked {
                ids: Vec::new(),
                listed: 0,
            });
        }
        self.erase_the_one_before().await;
        self.memories
            .mark_conversations_deleted(ids.to_vec(), self.conversations.present())
            .await
    }

    /// The erase takes every marked one. So what was deleted before goes now,
    /// while the next is not marked. When that fails it stays marked for the next
    /// erase, and no undo reaches it once another has taken its place.
    async fn erase_the_one_before(&mut self) {
        if self.undo.is_some() && self.erase().await {
            self.undo = None;
        }
    }

    /// Puts back what was deleted last, or gives why not: the one conversation
    /// `tapped`, or all of them for `None`. For anything else there is nothing to
    /// do. The page may have closed since the tap.
    async fn restore(&mut self, tapped: Option<SessionId>) -> Option<&'static str> {
        let ids = match (&self.undo.as_ref()?.removed, tapped) {
            (Removed::One { id, .. }, Some(tapped)) if *id == tapped => vec![tapped],
            (Removed::All { ids, .. }, None) => ids.clone(),
            (Removed::One { .. } | Removed::All { .. }, _) => return None,
        };
        match self.memories.restore_conversations(ids).await {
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
        let mut present = self.conversations.present();
        // For a spoken "delete all" the loop leaves it unasked, and then waits for
        // this task: it takes no press until it has its answer.
        let left = async {
            present
                .wait_for(|present| *present != Some(id))
                .await
                .map(drop)
        };
        let asked =
            async { self.presses.send(press).await.is_ok() && answer.await.unwrap_or(false) };
        tokio::select! {
            biased;
            Ok(()) = left => true,
            has_ended = asked => has_ended,
        }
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
                    .filter(|_| !self.undo_has_passed())
                    .map(|undo| &undo.removed);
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
