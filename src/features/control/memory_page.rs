//! The memory page (memory-quality 11), without the model: opening it, and the
//! deletes and undos tapped on it. It is about the facts list alone. The facts
//! go from storage to this Pi's screen: no line this module writes to the
//! terminal, and no span or model request, carries one.

use jiff::{Timestamp, Zoned, tz::TimeZone};
use orb_protocol::{
    MAX_MEMORY_FACT_CHARS, MAX_MEMORY_FACTS, MemoryFact, MemoryOrigin, MemoryPanel, RemovedFact,
};
use tokio::sync::{mpsc, watch};

use super::Notice;
use crate::error_chain::error_chain;
use crate::features::panel::{PanelHandle, Showing};
use crate::storage::{Fact, FactError, FactId, FactOrigin, FactsRepository};

const UNREADABLE: &str = "I cannot read what I remember.";
pub(super) const NOT_SAVED: &str = "I cannot save that right now.";
const LIST_FULL: &str = "The list is full. Tell me to forget something first.";
const NOTHING: &str = "Nothing yet, sir.";
/// The counts that are said as words, from two up.
const COUNT_WORDS: [&str; 11] = [
    "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve",
];
/// The day of a fact, as "29 December".
const DAY_FORMAT: &str = "%-d %B";

/// A tap on the memory page. Untrusted input: the id is whatever the screen sent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MemoryTouch {
    Forget(u64),
    Restore(u64),
}

/// The fact that can be put back, and the opening of the page it was deleted on.
struct Undo {
    opening: u64,
    fact: Fact,
}

/// Opens the memory page with the facts as they are, and gives what is then said.
/// `None` when no screen is connected, so nothing opened. With no facts the page
/// opens empty. No model is involved.
///
/// The error is what the terminal is warned of.
pub(crate) async fn show_memory(
    panels: &PanelHandle,
    facts: Option<&FactsRepository>,
) -> Result<Option<Notice>, String> {
    let Some(facts) = facts else {
        return Err("there are no facts: local memory storage is unavailable".to_owned());
    };
    // Followed from before the read, so that a change made before the page shows,
    // which `serve_memory` cannot send yet, is not missed.
    let changes = facts.changes();
    let listed = read(facts).await?;
    let page = memory_panel(&listed, None, &TimeZone::system());
    match panels.show_memory(page).await {
        Ok(Showing::OnScreen) => {}
        Ok(Showing::NoScreen) => return Ok(None),
        Err(error) => return Err(format!("could not show the memory page: {error}")),
    }
    if changes.has_changed().unwrap_or(false) {
        let page = memory_panel(&read(facts).await?, None, &TimeZone::system());
        panels
            .update_memory(page)
            .await
            .map_err(|error| format!("could not show the memory page: {error}"))?;
    }
    Ok(Some(Notice::Info(said_of(listed.len()))))
}

/// What the menu is told of a page that did not open.
pub(super) fn unreadable() -> Notice {
    Notice::Info(UNREADABLE.to_owned())
}

/// Takes the screen's deletes and undos until the screen's server is gone, and
/// keeps the list on an open page up to date, whoever changes the facts. It
/// never opens the page.
///
/// What can be undone is one value here, in memory only: the fact deleted last
/// on the page, for as long as that opening of the page lasts.
///
/// Safe to drop at any `.await`: each change of the facts is one transaction.
pub(crate) async fn serve_memory(
    mut touches: mpsc::Receiver<MemoryTouch>,
    panels: &PanelHandle,
    facts: Option<&FactsRepository>,
) {
    // Without the archive the page never opens, so there is nothing to tap.
    let Some(facts) = facts else { return };
    let mut changes = facts.changes();
    let mut shown = panels.watch_shown();
    let mut undo = None;
    loop {
        tokio::select! {
            biased;
            // Also told when a page that shows is asked for again.
            Ok(()) = shown.changed() => {
                match &undo {
                    // It was sent without the fact that can be put back.
                    Some(Undo { opening, .. }) if panels.memory_opening() == Some(*opening) => {
                        refresh(panels, facts, &mut changes, &mut undo).await;
                    }
                    Some(_) | None => undo = None,
                }
            }
            touch = touches.recv() => match touch {
                Some(touch) => touched(touch, panels, facts, &mut changes, &mut undo).await,
                None => return,
            },
            // The repository keeps the sender, so this never fails.
            Ok(()) = changes.changed() => refresh(panels, facts, &mut changes, &mut undo).await,
        }
    }
}

/// Makes one tap's change and answers the page that shows: with the list as it
/// now is, or with why the change was not made.
async fn touched(
    touch: MemoryTouch,
    panels: &PanelHandle,
    facts: &FactsRepository,
    changes: &mut watch::Receiver<()>,
    undo: &mut Option<Undo>,
) {
    // `None` when the page has closed meanwhile.
    let opening = panels.memory_opening();
    undo.take_if(|undo| Some(undo.opening) != opening);
    let refused = match touch {
        MemoryTouch::Forget(id) => match facts.remove(fact_id(id)).await {
            // Deleted even when the page has closed: the tap and the close travel
            // apart, and he tapped before he closed. Only the undo goes with the
            // page.
            Ok(Some(fact)) => {
                *undo = opening.map(|opening| Undo { opening, fact });
                None
            }
            // Already gone, or never there: what can be undone stays.
            Ok(None) => None,
            Err(error) => {
                warn_not_changed(&error);
                Some(NOT_SAVED)
            }
        },
        MemoryTouch::Restore(id) => match undo {
            Some(kept) if kept.fact.id == fact_id(id) => {
                match facts.restore(kept.fact.clone()).await {
                    Ok(()) => {
                        *undo = None;
                        None
                    }
                    Err(FactError::ListFull) => Some(LIST_FULL),
                    Err(error) => {
                        warn_not_changed(&error);
                        Some(NOT_SAVED)
                    }
                }
            }
            Some(_) | None => None,
        },
    };
    match refused {
        None => refresh(panels, facts, changes, undo).await,
        Some(reason) => refuse(panels, reason).await,
    }
}

/// Sends the list as it is now to the page that shows it.
async fn refresh(
    panels: &PanelHandle,
    facts: &FactsRepository,
    changes: &mut watch::Receiver<()>,
    undo: &mut Option<Undo>,
) {
    // What is read now holds every change told so far.
    changes.mark_unchanged();
    let Some(opening) = panels.memory_opening() else {
        *undo = None;
        return;
    };
    undo.take_if(|undo| undo.opening != opening);
    match read(facts).await {
        Ok(listed) => {
            let removed = undo.as_ref().map(|undo| &undo.fact);
            let page = memory_panel(&listed, removed, &TimeZone::system());
            if let Err(error) = panels.update_memory(page).await {
                eprintln!("Warning: could not answer the memory page: {error}");
            }
        }
        Err(warning) => {
            eprintln!("Warning: {warning}");
            refuse(panels, UNREADABLE).await;
        }
    }
}

async fn refuse(panels: &PanelHandle, reason: &str) {
    if let Err(error) = panels.refuse_memory(reason.to_owned()).await {
        eprintln!("Warning: could not answer the memory page: {error}");
    }
}

async fn read(facts: &FactsRepository) -> Result<Vec<Fact>, String> {
    facts
        .list()
        .await
        .map_err(|error| format!("the facts could not be read: {error}"))
}

fn warn_not_changed(error: &(dyn std::error::Error + 'static)) {
    eprintln!(
        "Warning: a tap on the memory page was lost: {}",
        error_chain(error)
    );
}

/// The id the screen sent, as storage keeps them. One too large for storage
/// names no fact, like any other unknown id.
fn fact_id(id: u64) -> FactId {
    FactId(i64::try_from(id).unwrap_or(i64::MAX))
}

/// The page of `listed`, which is oldest first, with `removed` as the fact that
/// can be put back.
fn memory_panel(listed: &[Fact], removed: Option<&Fact>, zone: &TimeZone) -> MemoryPanel {
    let facts = listed
        .iter()
        .rev()
        .take(MAX_MEMORY_FACTS)
        .map(|fact| MemoryFact {
            id: wire_id(fact.id),
            text: cut(&fact.text),
            origin: match fact.origin {
                FactOrigin::Stated => MemoryOrigin::Told,
                FactOrigin::Noted => MemoryOrigin::Noted,
            },
            day: day(fact.created_at_unix_ms, zone),
        })
        .collect();
    let removed = removed.map(|fact| RemovedFact {
        id: wire_id(fact.id),
        text: cut(&fact.text),
    });
    MemoryPanel::new(facts, removed)
        .expect("the list and each text are cut to their limits, and a day is short")
}

/// Storage gives ids from 1 up.
fn wire_id(id: FactId) -> u64 {
    u64::try_from(id.0).unwrap_or_default()
}

/// A stored fact is far within the limit; a database changed by hand must not
/// stop Jarvis.
fn cut(text: &str) -> String {
    text.chars().take(MAX_MEMORY_FACT_CHARS).collect()
}

fn day(at_unix_ms: i64, zone: &TimeZone) -> String {
    Timestamp::from_millisecond(at_unix_ms).map_or_else(
        |_| "Unknown day".to_owned(),
        |at| {
            Zoned::new(at, zone.clone())
                .strftime(DAY_FORMAT)
                .to_string()
        },
    )
}

/// What is said of a page that opened with `facts` facts.
fn said_of(facts: usize) -> String {
    match facts {
        0 => NOTHING.to_owned(),
        1 => format!("{}, sir. It is on the screen.", things(facts)),
        _ => format!("{}, sir. They are on the screen.", things(facts)),
    }
}

/// "One thing", "Two things" and so on, for one or more.
pub(super) fn things(count: usize) -> String {
    counted(count, "thing")
}

/// As [`things`], of whatever `one` of them is called.
pub(super) fn counted(count: usize, one: &str) -> String {
    if count == 1 {
        return format!("One {one}");
    }
    let word = count
        .checked_sub(2)
        .and_then(|index| COUNT_WORDS.get(index));
    let count = word.map_or_else(|| count.to_string(), |word| (*word).to_owned());
    format!("{count} {one}s")
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/memory_page_tests.rs"]
mod tests;
