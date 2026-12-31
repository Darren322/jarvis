//! The two places where the model server at home keeps what it has read.

use serde_json::{Value, json};

/// Which of the server's two slots a request goes to. The conversation has one of its
/// own, so nothing else pushes out what was read of it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum ServerSlot {
    Conversation,
    /// Noting facts, titles, limits, and reading a conversation ahead.
    Side,
}

impl ServerSlot {
    /// What llama-server reads it from.
    pub(super) fn params(self) -> Value {
        json!({ "id_slot": self.id() })
    }

    pub(super) fn id(self) -> u8 {
        match self {
            Self::Conversation => 0,
            Self::Side => 1,
        }
    }
}
