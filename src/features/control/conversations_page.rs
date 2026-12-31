//! The conversations page (sessions 02), without the model: "show my
//! conversations", `/conversations`, the menu's button, and a tap on one of them.
//! It only reads: a delete is `delete_conversation`. What was said goes from the
//! archive to this Pi's screen and nowhere else: not to the terminal, a log, a span
//! or a model request.

use std::num::NonZeroU32;

use jiff::Zoned;
use orb_protocol::{
    Conversation, ConversationsPanel, Exchange, MAX_CONVERSATION_EXCHANGES,
    MAX_CONVERSATION_TITLE_CHARS, MAX_CONVERSATIONS, MAX_EXCHANGE_ASKED_CHARS,
    MAX_EXCHANGE_REPLIED_CHARS, OpenedConversation, RemovedConversations,
};

use super::{
    Notice,
    activity::{LineBreaks, shown, when},
    delete_conversation::Removed,
    memory_page::counted,
};
use crate::features::panel::{PanelError, PanelHandle, Showing};
use crate::storage::{
    ConversationsRepository, PastConversation, PastConversations, PastExchange, SessionId,
};

pub(super) const UNREADABLE: &str = "I cannot read our conversations.";
const NOTHING: &str = "Nothing yet, sir.";
const NO_SCREEN: &str = "No screen is connected to show them on.";
/// Why one conversation did not open, or was not carried on.
pub(super) const GONE: &str = "That conversation is gone.";
pub(super) const NOT_READ: &str = "I cannot read that conversation.";

/// What is said of conversations that could not be read, and what the terminal is
/// warned of.
#[derive(Debug, Eq, PartialEq)]
pub(crate) struct ConversationsUnread {
    pub(crate) said: Notice,
    pub(crate) warning: String,
}

impl ConversationsUnread {
    fn new(warning: String) -> Self {
        Self {
            said: Notice::Info(UNREADABLE.to_owned()),
            warning,
        }
    }
}

/// Opens the conversations page with the list as it is now, and gives what is then
/// said: how many there are, and never what was said in one. With none yet the
/// page still opens. No model is involved.
pub(crate) async fn show_conversations(
    panels: &PanelHandle,
    conversations: Option<&ConversationsRepository>,
) -> Result<Notice, ConversationsUnread> {
    let Some(conversations) = conversations else {
        return Err(ConversationsUnread::new(
            "there are no conversations: local memory storage is unavailable".to_owned(),
        ));
    };
    let read = conversations
        .newest(MAX_CONVERSATIONS)
        .await
        // The message of a `StorageError` already names its cause.
        .map_err(|error| {
            ConversationsUnread::new(format!("the conversations could not be read: {error}"))
        })?;
    let showing = open_list(panels, &read).await.map_err(|error| {
        ConversationsUnread::new(format!("could not show the conversations: {error}"))
    })?;
    Ok(Notice::Info(said_of(&read, showing)))
}

/// Opens the conversations page with `read`, and nothing to put back.
pub(super) async fn open_list(
    panels: &PanelHandle,
    read: &PastConversations,
) -> Result<Showing, PanelError> {
    panels
        .show_conversations(conversations_panel(read, None, &Zoned::now()))
        .await
}

/// Opens one conversation on the page that shows, or tells it why not. It never
/// opens the page, and says nothing aloud.
pub(super) async fn open_conversation(
    id: u64,
    panels: &PanelHandle,
    conversations: Option<&ConversationsRepository>,
) {
    // Without the archive the page never opens, so there is nothing to tap.
    let Some(conversations) = conversations else {
        return;
    };
    let session = session_id(id);
    // One more than is shown, to know whether older ones are left out.
    let read = conversations
        .exchanges(session, MAX_CONVERSATION_EXCHANGES + 1)
        .await;
    let answered = match read {
        Ok(exchanges) if exchanges.is_empty() => {
            panels.refuse_conversation(Some(id), GONE.to_owned()).await
        }
        Ok(exchanges) => panels.show_conversation(opened(id, &exchanges)).await,
        Err(error) => {
            eprintln!("Warning: a conversation could not be read: {error}");
            panels
                .refuse_conversation(Some(id), NOT_READ.to_owned())
                .await
        }
    };
    if let Err(error) = answered {
        eprintln!("Warning: could not answer the conversations page: {error}");
    }
}

/// Tells the page that shows what came of carrying on `id`: it closes, so that he
/// sees the Orb, or it says why not. Whether it said why not: then nothing is said
/// aloud.
pub(crate) async fn answer_continue(
    id: SessionId,
    refused: Option<&'static str>,
    panels: &PanelHandle,
) -> bool {
    if panels.conversations_opening().is_none() {
        return false;
    }
    let answered = match refused {
        None => panels.close().await,
        Some(reason) => {
            panels
                .refuse_conversation(Some(wire_id(id)), reason.to_owned())
                .await
        }
    };
    if let Err(error) = answered {
        eprintln!("Warning: could not answer the conversations page: {error}");
    }
    refused.is_some()
}

/// The id the screen sent, as storage keeps them. One too large for storage names
/// no conversation, like any other unknown id.
pub(crate) fn session_id(id: u64) -> SessionId {
    SessionId(i64::try_from(id).unwrap_or(i64::MAX))
}

/// Storage gives ids from 1 up.
fn wire_id(id: SessionId) -> u64 {
    u64::try_from(id.0).unwrap_or_default()
}

/// How many there are, and where to see them.
fn said_of(read: &PastConversations, showing: Showing) -> String {
    let total = usize::try_from(read.total).unwrap_or(usize::MAX);
    if total == 0 {
        return NOTHING.to_owned();
    }
    let count = counted(total, "conversation");
    let place = match showing {
        Showing::NoScreen => NO_SCREEN.to_owned(),
        Showing::OnScreen if total == 1 => "It is on the screen.".to_owned(),
        Showing::OnScreen if total > read.newest.len() => {
            format!("The newest {} are on the screen.", read.newest.len())
        }
        Showing::OnScreen => "They are on the screen.".to_owned(),
    };
    format!("{count}, sir. {place}")
}

/// The page of `read`, its days named as seen at `now`, with `removed` as what
/// can be put back.
pub(super) fn conversations_panel(
    read: &PastConversations,
    removed: Option<&Removed>,
    now: &Zoned,
) -> ConversationsPanel {
    let conversations: Vec<Conversation> = read
        .newest
        .iter()
        .take(MAX_CONVERSATIONS)
        .map(|past| row(past, now))
        .collect();
    let removed = removed.and_then(|removed| match removed {
        Removed::One { id, title } => Some(RemovedConversations::One {
            id: wire_id(*id),
            title: title_line(title),
        }),
        Removed::All { listed, .. } => NonZeroU32::new(u32::try_from(*listed).unwrap_or(u32::MAX))
            .map(|count| RemovedConversations::All { count }),
    });
    ConversationsPanel::new(conversations, read.total, removed)
        .expect("the list and each title are cut to their limits, and a day is short")
}

fn title_line(title: &str) -> String {
    shown(
        title.trim(),
        MAX_CONVERSATION_TITLE_CHARS,
        LineBreaks::Spaces,
    )
}

fn row(past: &PastConversation, now: &Zoned) -> Conversation {
    let (day, time) = when(past.at_unix_ms, now);
    Conversation {
        id: wire_id(past.id),
        title: title_line(&past.title),
        day,
        time,
        present: past.is_present,
    }
}

/// The conversation of `exchanges`, oldest first, without the oldest beyond the limit.
fn opened(id: u64, exchanges: &[PastExchange]) -> OpenedConversation {
    let left_out = exchanges.len().saturating_sub(MAX_CONVERSATION_EXCHANGES);
    let cut = |text: &Option<String>, limit| {
        text.as_deref()
            .map(|text| shown(text.trim(), limit, LineBreaks::Kept))
    };
    let said = exchanges
        .iter()
        .skip(left_out)
        .map(|exchange| Exchange {
            asked: cut(&exchange.asked, MAX_EXCHANGE_ASKED_CHARS),
            replied: cut(&exchange.replied, MAX_EXCHANGE_REPLIED_CHARS),
        })
        .collect();
    OpenedConversation::new(id, said, left_out > 0)
        .expect("the exchanges and each text are cut to their limits")
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/conversations_page_tests.rs"]
mod tests;
