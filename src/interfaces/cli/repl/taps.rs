//! What a touch screen asks of the loop.

use futures_util::FutureExt;
use tokio::sync::mpsc;

use crate::features::control::{ConversationPress, EndConversation, NewConversation};
use crate::interfaces::cli::input::Taps;
use crate::storage::SessionId;

/// One thing pressed on the screen.
#[derive(Debug)]
pub(super) enum Pressed {
    /// The Orb: what it means depends on the state (`control::tap_action`).
    Orb,
    /// Another conversation is wanted: in every state it ends what runs, and then
    /// the conversation.
    Conversation(ConversationChange),
}

/// How the conversation changes.
#[derive(Debug)]
pub(super) enum ConversationChange {
    /// The menu's "New conversation".
    New,
    /// "Continue" on the conversations page.
    Continue(SessionId),
    /// The bin there, for the conversation that is going on.
    End(EndConversation),
}

/// The taps on the Orb, with the menu's "New conversation" and what the
/// conversations page asks beside them, so that every place that waits for the one
/// also hears the others.
pub(crate) struct ScreenTaps {
    orb: Taps,
    new_conversations: Option<mpsc::Receiver<NewConversation>>,
    conversations: Option<mpsc::Receiver<ConversationPress>>,
}

impl From<Taps> for ScreenTaps {
    /// A screen without those buttons.
    fn from(orb: Taps) -> Self {
        Self {
            orb,
            new_conversations: None,
            conversations: None,
        }
    }
}

impl ScreenTaps {
    pub(crate) fn new(
        orb: Taps,
        new_conversations: mpsc::Receiver<NewConversation>,
        conversations: mpsc::Receiver<ConversationPress>,
    ) -> Self {
        Self {
            orb,
            new_conversations: Some(new_conversations),
            conversations: Some(conversations),
        }
    }

    /// The next press. Never completes without a screen or once it is gone. Safe
    /// to drop at any `.await`: a press is only taken when this returns.
    pub(super) async fn next(&mut self) -> Pressed {
        loop {
            let change = tokio::select! {
                biased;
                _new = next_of(&mut self.new_conversations) => ConversationChange::New,
                press = next_of(&mut self.conversations) => match press {
                    ConversationPress::Continue(id) => ConversationChange::Continue(id),
                    ConversationPress::End(end) if end.is_wanted() => ConversationChange::End(end),
                    // It has ended by itself: nothing may be interrupted for it.
                    ConversationPress::End(end) => {
                        end.answer(true);
                        continue;
                    }
                },
                _tap = self.orb.next() => return Pressed::Orb,
            };
            return Pressed::Conversation(change);
        }
    }

    /// Forgets the taps on the Orb that wait; another conversation is still wanted.
    pub(super) fn forget_orb_taps(&mut self) {
        while self.orb.next().now_or_never().is_some() {}
    }
}

/// The next of `asked`, or never without a sender.
async fn next_of<T>(asked: &mut Option<mpsc::Receiver<T>>) -> T {
    if let Some(receiver) = asked.as_mut() {
        if let Some(press) = receiver.recv().await {
            return press;
        }
        *asked = None;
    }
    std::future::pending().await
}
