//! What a touch screen asks of the loop.

use futures_util::FutureExt;
use tokio::sync::mpsc;

use crate::features::control::NewConversation;
use crate::interfaces::cli::input::Taps;

/// One thing pressed on the screen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Pressed {
    /// The Orb: what it means depends on the state (`control::tap_action`).
    Orb,
    /// The menu's "New conversation": in every state it ends what runs, then the
    /// conversation.
    NewConversation,
}

/// The taps on the Orb, with the menu's "New conversation" beside them, so that
/// every place that waits for the one also hears the other.
pub(crate) struct ScreenTaps {
    orb: Taps,
    new_conversations: Option<mpsc::Receiver<NewConversation>>,
}

impl From<Taps> for ScreenTaps {
    /// A screen without that button.
    fn from(orb: Taps) -> Self {
        Self {
            orb,
            new_conversations: None,
        }
    }
}

impl ScreenTaps {
    pub(crate) fn new(orb: Taps, new_conversations: mpsc::Receiver<NewConversation>) -> Self {
        Self {
            orb,
            new_conversations: Some(new_conversations),
        }
    }

    /// The next press. Never completes without a screen or once it is gone. Safe
    /// to drop at any `.await`: a press is only taken when this returns.
    pub(super) async fn next(&mut self) -> Pressed {
        tokio::select! {
            biased;
            () = next_new_conversation(&mut self.new_conversations) => Pressed::NewConversation,
            _tap = self.orb.next() => Pressed::Orb,
        }
    }

    /// Forgets the taps on the Orb that wait; a new conversation is still wanted.
    pub(super) fn forget_orb_taps(&mut self) {
        while self.orb.next().now_or_never().is_some() {}
    }
}

async fn next_new_conversation(asked: &mut Option<mpsc::Receiver<NewConversation>>) {
    if let Some(receiver) = asked.as_mut() {
        if receiver.recv().await.is_some() {
            return;
        }
        *asked = None;
    }
    std::future::pending().await
}
