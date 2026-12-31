//! Going back to an earlier conversation, and the one line said of it (sessions 03).

use std::time::Duration;

use super::{
    Notice,
    conversations_page::{GONE, NOT_READ},
};
use crate::features::assistant::CacheWarmup;
use crate::features::conversation::{ConversationSession, Resumed, WhichConversation};

/// The longest title that is said. A longer one is left out.
const MAX_SAID_TITLE_CHARS: usize = 60;

const BACK_TO_THE_LAST: &str = "Back to our last conversation, sir.";
const BACK_TO_THE_CHOSEN: &str = "Back to that conversation, sir.";
const ALREADY_THERE: &str = "We are already in that conversation, sir.";
const NONE_EARLIER: &str = "I have no earlier conversation to go back to, sir.";
const NOT_FOUND: &str = "I can't find that conversation, sir.";
const UNREACHABLE: &str = "I can't reach our past conversations, sir.";

/// What asking to carry on a conversation came to.
pub(crate) struct Continued {
    pub(crate) said: Notice,
    /// For the terminal and the log, never said.
    pub(crate) warning: Option<String>,
    /// Why it was not carried on, as the conversations page says it.
    pub(crate) refused: Option<&'static str>,
    /// Set when the conversation changed, and only then: the start of the next
    /// request, to send ahead.
    pub(crate) cache_warmup: Option<CacheWarmup>,
}

/// Carries on an earlier conversation. `over_after` of quiet ends one, as
/// `ConversationSession::resume` has it.
pub(crate) async fn continue_conversation(
    session: &mut ConversationSession,
    which: WhichConversation,
    over_after: Duration,
) -> Continued {
    let unchanged = |said: &str, refused, warning| Continued {
        said: Notice::Info(said.to_owned()),
        warning,
        refused,
        cache_warmup: None,
    };
    match session.resume(which, over_after).await {
        Ok(Resumed::Back {
            title,
            cache_warmup,
        }) => Continued {
            said: Notice::Info(back_to(which, title.as_deref())),
            warning: None,
            refused: None,
            cache_warmup: Some(cache_warmup),
        },
        Ok(Resumed::AlreadyThere) => unchanged(ALREADY_THERE, None, None),
        Ok(Resumed::NotFound) => {
            let said = match which {
                WhichConversation::Last => NONE_EARLIER,
                WhichConversation::Chosen(_) => NOT_FOUND,
            };
            unchanged(said, Some(GONE), None)
        }
        Ok(Resumed::NoArchive) => unchanged(UNREACHABLE, Some(NOT_READ), None),
        Err(error) => {
            let warning = format!("the earlier conversation could not be read: {error}");
            unchanged(UNREACHABLE, Some(NOT_READ), Some(warning))
        }
    }
}

/// Names the conversation by its title when that can be said: one line of at
/// most [`MAX_SAID_TITLE_CHARS`].
fn back_to(which: WhichConversation, title: Option<&str>) -> String {
    let title = title.map(str::trim).filter(|title| {
        !title.is_empty()
            && title.chars().count() <= MAX_SAID_TITLE_CHARS
            && !title.contains(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    });
    match (title, which) {
        (Some(title), _) => format!("Back to {title}, sir."),
        (None, WhichConversation::Last) => BACK_TO_THE_LAST.to_owned(),
        (None, WhichConversation::Chosen(_)) => BACK_TO_THE_CHOSEN.to_owned(),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/continue_conversation_tests.rs"]
mod tests;
