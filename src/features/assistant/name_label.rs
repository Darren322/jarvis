//! Takes "Jarvis:" off the start of an answer. Gemma sometimes begins with her own
//! name as in a script (seen on the Pi on 2026-12-30), and once one answer in the
//! conversation does, the next ones copy it.

use std::mem;

use rig_core::message::{AssistantContent, Message};

const LABEL: &str = "Jarvis:";

/// `text` without the label, and without the space around it.
fn without_label(text: &str) -> &str {
    text.trim_start()
        .strip_prefix(LABEL)
        .map_or(text, str::trim_start)
}

pub(super) fn remove_from_text(text: &mut String) {
    let kept = without_label(text);
    if kept.len() != text.len() {
        *text = kept.to_owned();
    }
}

/// Takes it off every answer in `messages`, so the conversation does not repeat it.
pub(super) fn remove_from_messages(messages: &mut [Message]) {
    for message in messages {
        if let Message::Assistant { content, .. } = message
            && let Some(AssistantContent::Text(text)) = content.first_mut()
        {
            remove_from_text(&mut text.text);
        }
    }
}

/// One model turn's text as it streams. The start is held only while it can still
/// become the label, so any other answer passes at once.
pub(super) enum TurnText {
    Start(String),
    Passing,
}

impl Default for TurnText {
    fn default() -> Self {
        Self::Start(String::new())
    }
}

impl TurnText {
    /// What may be shown now that `text` came.
    pub(super) fn push(&mut self, text: String) -> Option<String> {
        let Self::Start(held) = self else {
            return Some(text);
        };
        held.push_str(&text);
        let visible = without_label(held);
        if visible.is_empty() || LABEL.starts_with(visible.trim_start()) {
            return None;
        }
        let visible = visible.to_owned();
        *self = Self::Passing;
        Some(visible)
    }

    /// Ends the turn: what was still held, if it was no label after all.
    pub(super) fn end(&mut self) -> Option<String> {
        match mem::take(self) {
            Self::Start(held) => {
                Some(without_label(&held).to_owned()).filter(|text| !text.is_empty())
            }
            Self::Passing => None,
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/assistant/name_label_tests.rs"]
mod tests;
