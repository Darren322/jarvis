//! A question about when something is that an old chat answers too
//! (memory-quality 16). The calendar is asked first and wins: what Darren said
//! reaches the model only when the calendar did not give the event. The program
//! chooses that, not the model.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use jiff::civil::Date;

use super::CalendarFailure;
use super::answer::{About, one_line};
use super::dates::DAY_FORMAT;

/// The most of one statement the model reads; a look back brings up 1,024 bytes
/// at most.
const MAX_TOLD_CHARS: usize = 1024;
/// How a statement is introduced when its day is not known.
const UNDATED: &str = "You told me before";

/// One thing Darren said in an earlier conversation.
pub(crate) struct Told {
    /// `On 19 December you told me`, `None` when the day is not known.
    pub(crate) start: Option<String>,
    /// His words. Untrusted text.
    pub(crate) words: String,
}

impl Told {
    fn start(&self) -> &str {
        self.start.as_deref().unwrap_or(UNDATED)
    }

    /// [`Self::start`] as it goes on inside a sentence.
    fn start_inside(&self) -> String {
        let mut letters = self.start().chars();
        let first = letters.next().map(|first| first.to_ascii_lowercase());
        first.into_iter().chain(letters).collect()
    }

    fn quoted(&self) -> String {
        format!("\"{}\"", one_line(&self.words, MAX_TOLD_CHARS))
    }
}

/// Why the calendar gave no event.
#[derive(Clone, Copy, Debug)]
pub(super) enum Missing {
    /// The whole year was read.
    InTheNextYear,
    /// There are more events than one read holds: only those before this day.
    Before(Date),
    /// There are more events than one read holds, and none came back.
    Unread,
    Failed(CalendarFailure),
}

impl Missing {
    /// What the model reads first, and how its answer opens, up to "but".
    fn said(self, event: &str) -> (String, String) {
        match self {
            Self::InTheNextYear => (
                format!("Calendar, \"{event}\": no event in the next year."),
                "It is not in your calendar for the next year, sir, but".to_owned(),
            ),
            Self::Before(day) => {
                let day = day.strftime(DAY_FORMAT);
                (
                    format!(
                        "Calendar, \"{event}\": no event before {day}. Later events were not read."
                    ),
                    format!("It is not in your calendar before {day}, sir, but"),
                )
            }
            Self::Unread => (
                "Calendar: too much is in it to search.".to_owned(),
                "I could not look for it in your calendar, sir, but".to_owned(),
            ),
            Self::Failed(CalendarFailure::Unreachable) => (
                "Calendar: it cannot be reached.".to_owned(),
                "I cannot check your calendar now, sir, but".to_owned(),
            ),
            Self::Failed(CalendarFailure::SignIn) => (
                "Calendar: it needs signing in again.".to_owned(),
                "Your calendar needs signing in again, sir, but".to_owned(),
            ),
        }
    }
}

/// What one run asks the calendar first, handed to `calendar` in its
/// `ToolContext`. A clone shares [`Self::was_told`].
#[derive(Clone)]
pub(crate) struct CalendarFirst {
    /// The event, as Darren's own question names it.
    event: Arc<About>,
    /// Oldest first, never empty.
    told: Arc<[Told]>,
    was_told: Arc<AtomicBool>,
}

impl CalendarFirst {
    /// `None` when `told` is empty: there is nothing to fall back on.
    pub(crate) fn new(event: About, told: Vec<Told>) -> Option<Self> {
        (!told.is_empty()).then(|| Self {
            event: Arc::new(event),
            told: told.into(),
            was_told: Arc::default(),
        })
    }

    /// Whether the model was given what Darren said.
    pub(crate) fn was_told(&self) -> bool {
        self.was_told.load(Ordering::Relaxed)
    }

    pub(super) fn event(&self) -> &About {
        &self.event
    }

    /// What the model reads in place of a calendar answer.
    pub(super) fn instead(&self, missing: Missing) -> String {
        self.was_told.store(true, Ordering::Relaxed);
        let (header, opening) = missing.said(&self.event.said());
        let rest = match &*self.told {
            [only] => format!(
                "What the user told you before: {}\n\
                 Start your answer with \"{opening} {}\", then say what they told you. If that \
                 does not say when, tell the user you do not know when.",
                only.quoted(),
                only.start_inside(),
            ),
            several => format!(
                "What the user told you before, oldest first:\n{}\n\
                 Start your answer with \"{opening}\", then the words before the one you use, then \
                 say what it says. If two disagree, use only the last one. If they do not say when, \
                 tell the user you do not know when.",
                dated(several),
            ),
        };
        format!("{header}\n{rest}")
    }

    /// Added to the result of another tool, had the model called one in place
    /// of `calendar`: what he said is then all there is to answer from.
    pub(crate) fn beside_another_tool(&self) -> String {
        self.was_told.store(true, Ordering::Relaxed);
        match &*self.told {
            [only] => format!(
                "What the user told you before: {}\n\
                 If that answers the question, start your answer with \"{}\", then say what they \
                 told you.",
                only.quoted(),
                only.start(),
            ),
            several => format!(
                "What the user told you before, oldest first:\n{}\n\
                 If one answers the question, start your answer with the words before it, then say \
                 what it says. If two disagree, use only the last one.",
                dated(several),
            ),
        }
    }
}

/// One line for each, its day before it.
fn dated(told: &[Told]) -> String {
    told.iter()
        .map(|told| format!("{}: {}", told.start_inside(), told.quoted()))
        .collect::<Vec<_>>()
        .join("\n")
}
