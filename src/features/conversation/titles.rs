//! Titling past conversations while idle (sessions 04): the newest ended one
//! without a title goes to the title run, and what comes back is checked and
//! stored.
//!
//! The work is split where cancellation matters, as noting facts is.
//! `write_next_title` reads a conversation and asks the model: it stores nothing,
//! so the idle loop may drop it at any `.await` when input arrives. `commit` then
//! stores the title, or counts the run that made none, and the idle loop awaits it
//! outside its race with input.
//!
//! Only an answer counts against a conversation. A run that ends in an error (the
//! model unreachable, too slow, or its stream broken) says nothing about it: it
//! is left as it was and asked about again in a later idle.

use std::sync::Arc;

use crate::features::assistant::{AssistantError, TitleWriter};
use crate::storage::{SessionId, StorageError, TitlesRepository};

/// The longest title kept. A longer answer is refused, not cut.
const MAX_TITLE_CHARS: usize = 60;
/// The cue the prompt ends with, which the model may repeat before its title.
const LABEL: &str = "title:";
/// What the prompt asks for when nothing is worth a title, compared without case.
const NO_TITLE: &str = "NONE";
/// Quotes that are trimmed from either end of a title.
const DOUBLE_QUOTES: [char; 6] = ['"', '\u{201c}', '\u{201d}', '\u{201e}', '\u{ab}', '\u{bb}'];
/// Quotes that are trimmed only as a pair: alone, one is likely an apostrophe.
const SINGLE_QUOTES: [(char, char); 2] = [('\'', '\''), ('\u{2018}', '\u{2019}')];

/// Why titling did not finish. The messages are fixed: they are printed, and
/// must not carry what Darren said or what the model answered.
#[derive(Debug, thiserror::Error)]
pub(crate) enum TitlingError {
    #[error("the model did not answer in time")]
    TimedOut,
    #[error("the model run failed")]
    Model(#[source] AssistantError),
    #[error(transparent)]
    Storage(#[from] StorageError),
}

impl From<AssistantError> for TitlingError {
    fn from(error: AssistantError) -> Self {
        match error {
            AssistantError::RunTimeout => Self::TimedOut,
            other => Self::Model(other),
        }
    }
}

/// What one title run made, not yet stored.
#[derive(Debug)]
pub(crate) struct WrittenTitle {
    id: SessionId,
    /// `None` when the answer was not a usable title.
    title: Option<String>,
}

/// Titles conversations. Owns the title run and the titles' repository.
pub(crate) struct ConversationTitler {
    writer: TitleWriter,
    repository: TitlesRepository,
}

/// What an idle wait needs to title conversations.
pub(crate) struct Titling {
    pub(crate) titler: Arc<ConversationTitler>,
    /// The conversation going on, which has not ended.
    pub(crate) current: SessionId,
}

impl ConversationTitler {
    pub(crate) fn new(writer: TitleWriter, repository: TitlesRepository) -> Self {
        Self { writer, repository }
    }

    /// Reads the newest ended conversation without a title and asks the model for
    /// one. `None` when none is waiting. Safe to drop at any `.await`.
    pub(crate) async fn write_next_title(
        &self,
        current: SessionId,
    ) -> Result<Option<WrittenTitle>, TitlingError> {
        let Some(conversation) = self.repository.next_untitled(current).await? else {
            return Ok(None);
        };
        let answer = self.writer.write(&conversation.said).await?;
        Ok(Some(WrittenTitle {
            id: conversation.id,
            title: title_from(&answer),
        }))
    }

    /// Stores the title, or counts the run that made none.
    pub(crate) async fn commit(&self, written: WrittenTitle) -> Result<(), TitlingError> {
        match written.title {
            Some(title) => self.repository.save_title(written.id, title).await?,
            None => self.repository.count_title_failure(written.id).await?,
        }
        Ok(())
    }
}

/// The title in a model answer, which is untrusted: one line of 1 to
/// [`MAX_TITLE_CHARS`] characters without control characters, after quotes, a
/// last full stop and a repeated "Title:" are trimmed. `None` for anything else,
/// and for "NONE".
fn title_from(answer: &str) -> Option<String> {
    let mut title = trimmed(answer);
    // Trimmed again only then: a title without a label keeps all but one stop.
    if let Some(rest) = after_label(title) {
        title = trimmed(rest);
    }
    let refused = title.is_empty()
        || title.eq_ignore_ascii_case(NO_TITLE)
        || title.chars().count() > MAX_TITLE_CHARS
        // A newline is a control character; the two Unicode separators are not.
        || title
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'));
    (!refused).then(|| title.to_owned())
}

/// What follows the [`LABEL`] that `title` starts with, if it starts with one.
fn after_label(title: &str) -> Option<&str> {
    let start = title.get(..LABEL.len())?;
    start
        .eq_ignore_ascii_case(LABEL)
        .then(|| &title[LABEL.len()..])
}

/// `answer` without the spaces, quotes and one last full stop around it, however
/// they are nested.
fn trimmed(answer: &str) -> &str {
    let mut title = answer.trim();
    let mut full_stop_seen = false;
    loop {
        let mut next = title.trim_matches(DOUBLE_QUOTES).trim();
        for (open, close) in SINGLE_QUOTES {
            if let Some(inner) = next
                .strip_prefix(open)
                .and_then(|rest| rest.strip_suffix(close))
            {
                next = inner.trim();
            }
        }
        if !full_stop_seen && let Some(rest) = next.strip_suffix('.') {
            full_stop_seen = true;
            next = rest.trim_end();
        }
        if next == title {
            return title;
        }
        title = next;
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/conversation/titles_tests.rs"]
mod tests;
