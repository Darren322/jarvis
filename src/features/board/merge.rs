//! The ticket files and what Darren changed on the screen, put together
//! (work-board 03). Pure: it works on the whole parsed files, before anything is
//! sorted into columns or cut to the message.

use orb_protocol::{BoardCardId, BoardColumnName};

use super::parse::{Spec, Ticket, TicketStatus};
use crate::storage::{FinishedRows, KeptChanges, KeptMove, KeptPlace, KeptTick, MoveId, TickId};

/// What a planned spec's kept move says of its file: it has no ticket status.
const PLANNED_SAYS: &str = "planned";

/// One directory under the board's: a spec and its ticket files.
#[derive(Debug)]
pub(super) struct Epic {
    /// The directory's name: the order of the epics.
    pub(super) slug: String,
    /// The id of its planned card; `None` when the name cannot be one.
    pub(super) id: Option<BoardCardId>,
    /// `None` when there is no `spec.md` or it could not be read.
    pub(super) spec: Option<Spec>,
    /// The tickets that could be read.
    pub(super) tickets: Vec<TicketFile>,
    /// Whether there are ticket files at all, readable or not.
    pub(super) has_ticket_files: bool,
}

impl Epic {
    /// The spec, when it is a card of its own: parked and not yet split into
    /// tickets (B1).
    pub(super) fn planned(&self) -> Option<&Spec> {
        self.spec
            .as_ref()
            .filter(|spec| spec.is_parked && !self.has_ticket_files)
    }

    /// The spec's title, or the directory's name.
    fn title(&self) -> &str {
        let title = self.spec.as_ref().and_then(|spec| spec.title.as_deref());
        title.unwrap_or(&self.slug)
    }
}

#[derive(Debug)]
pub(super) struct TicketFile {
    pub(super) id: BoardCardId,
    /// The file's name without `.md`, "04-calendar-panel".
    pub(super) name: String,
    pub(super) ticket: Ticket,
}

impl TicketFile {
    /// The digits the name begins with; empty when it begins with none.
    pub(super) fn number(&self) -> &str {
        let end = self
            .name
            .find(|character: char| !character.is_ascii_digit())
            .unwrap_or(self.name.len());
        &self.name[..end]
    }

    /// By number, so that 9 comes before 10; a file without one comes last.
    fn order(&self) -> (u64, &str) {
        (self.number().parse().unwrap_or(u64::MAX), &self.name)
    }
}

/// A card of the board as it is now.
pub(super) struct Card<'a> {
    pub(super) id: &'a BoardCardId,
    pub(super) source: Source<'a>,
    /// In the order of the file: a check's number is its place here, from 1.
    pub(super) checks: Vec<MergedCheck<'a>>,
    /// Where its file puts it.
    pub(super) home: BoardColumnName,
    /// Where it is: `home`, or where Darren moved it.
    pub(super) column: BoardColumnName,
    /// The kept move that has it away from `home`.
    pub(super) moved: Option<MoveId>,
}

#[derive(Clone, Copy)]
pub(super) enum Source<'a> {
    Ticket {
        epic: &'a str,
        file: &'a TicketFile,
    },
    /// A spec that is planned and has no tickets yet.
    Planned {
        title: &'a str,
        problem: Option<&'a str>,
    },
}

pub(super) struct MergedCheck<'a> {
    pub(super) text: &'a str,
    /// With Darren's tick.
    pub(super) met: bool,
    pub(super) met_in_file: bool,
}

impl Card<'_> {
    pub(super) fn open_checks(&self) -> usize {
        self.checks.iter().filter(|check| !check.met).count()
    }

    /// What its file says now, as a kept move words it.
    pub(super) fn file_says(&self) -> &'static str {
        match self.source {
            Source::Ticket { file, .. } => file.ticket.status.word(),
            Source::Planned { .. } => PLANNED_SAYS,
        }
    }
}

pub(super) struct Merged<'a> {
    /// The tickets by epic and then by number, and after them the planned specs.
    pub(super) cards: Vec<Card<'a>>,
    /// Kept rows the files have overtaken. Only a file that was read can finish a
    /// row: the rows of one that is missing or unreadable stay.
    pub(super) finished: FinishedRows,
}

/// B4: whatever waits for Darren is in "For you". `None` is off the board.
fn column_of(status: TicketStatus) -> Option<BoardColumnName> {
    match status {
        TicketStatus::NeedsTriage | TicketStatus::ReadyForAgent => Some(BoardColumnName::Todo),
        TicketStatus::InProgress => Some(BoardColumnName::Doing),
        TicketStatus::ReadyForHuman | TicketStatus::NeedsInfo | TicketStatus::InReview => {
            Some(BoardColumnName::Waiting)
        }
        TicketStatus::Done => Some(BoardColumnName::Done),
        TicketStatus::Wontfix => None,
    }
}

fn column_kept(place: KeptPlace) -> BoardColumnName {
    match place {
        KeptPlace::Todo => BoardColumnName::Todo,
        KeptPlace::Doing => BoardColumnName::Doing,
        KeptPlace::Waiting => BoardColumnName::Waiting,
        KeptPlace::Done => BoardColumnName::Done,
        KeptPlace::Bin => BoardColumnName::Bin,
    }
}

pub(super) fn merge<'a>(epics: &'a [Epic], kept: &KeptChanges) -> Merged<'a> {
    let mut epics: Vec<&Epic> = epics.iter().collect();
    epics.sort_by(|a, b| a.slug.cmp(&b.slug));
    let (mut cards, mut planned) = (Vec::new(), Vec::new());
    let mut finished = FinishedRows::default();
    for epic in epics {
        if let Some(id) = &epic.id {
            if let Some(spec) = epic.planned() {
                let source = Source::Planned {
                    title: epic.title(),
                    problem: spec.problem.as_deref(),
                };
                let home = BoardColumnName::Todo;
                let kept_move = standing_move(kept, id, PLANNED_SAYS, Some(home), &mut finished);
                planned.push(card(id, source, Vec::new(), home, kept_move));
            } else if epic.spec.is_some() {
                // The spec was read and is no longer a planned card.
                let rows = kept.moves.iter().filter(|row| row.card == id.as_str());
                finished.moves.extend(rows.map(|row| row.id));
            }
        }
        let mut files: Vec<&TicketFile> = epic.tickets.iter().collect();
        files.sort_by(|a, b| a.order().cmp(&b.order()));
        for file in files {
            let status = file.ticket.status;
            let home = column_of(status);
            let kept_move = standing_move(kept, &file.id, status.word(), home, &mut finished);
            let checks = merged_checks(file, kept, &mut finished);
            if let Some(home) = home {
                let source = Source::Ticket {
                    epic: epic.title(),
                    file,
                };
                cards.push(card(&file.id, source, checks, home, kept_move));
            }
        }
    }
    cards.append(&mut planned);
    Merged { cards, finished }
}

fn card<'a>(
    id: &'a BoardCardId,
    source: Source<'a>,
    checks: Vec<MergedCheck<'a>>,
    home: BoardColumnName,
    kept_move: Option<&KeptMove>,
) -> Card<'a> {
    Card {
        id,
        source,
        checks,
        home,
        column: kept_move.map_or(home, |row| column_kept(row.to)),
        moved: kept_move.map(|row| row.id),
    }
}

/// The kept move of the card `id`, whose file says `says` and puts it in `home`.
/// A move holds only while the file says what it said then, and until the file
/// puts the card there itself.
fn standing_move<'k>(
    kept: &'k KeptChanges,
    id: &BoardCardId,
    says: &str,
    home: Option<BoardColumnName>,
    finished: &mut FinishedRows,
) -> Option<&'k KeptMove> {
    let row = kept.moves.iter().find(|row| row.card == id.as_str())?;
    if row.file_said != says || home == Some(column_kept(row.to)) {
        finished.moves.push(row.id);
        return None;
    }
    Some(row)
}

/// The checks of `file` with Darren's ticks. A tick is found by the check's whole
/// text, so checks that read the same are ticked together.
fn merged_checks<'a>(
    file: &'a TicketFile,
    kept: &KeptChanges,
    finished: &mut FinishedRows,
) -> Vec<MergedCheck<'a>> {
    let mut checks: Vec<MergedCheck<'a>> = file
        .ticket
        .checks
        .iter()
        .map(|check| MergedCheck {
            text: &check.text,
            met: check.met,
            met_in_file: check.met,
        })
        .collect();
    for row in kept.ticks.iter().filter(|row| row.card == file.id.as_str()) {
        finished.ticks.extend(apply_tick(&mut checks, row));
    }
    checks
}

/// Puts `row` on the checks that read as it does. Its id, when the file has
/// nothing left to learn from it: it has them all so, or has none of them.
fn apply_tick(checks: &mut [MergedCheck<'_>], row: &KeptTick) -> Option<TickId> {
    let mut is_ahead_of_the_file = false;
    for check in checks
        .iter_mut()
        .filter(|check| check.text == row.check_text)
    {
        is_ahead_of_the_file |= check.met_in_file != row.met;
        check.met = row.met;
    }
    (!is_ahead_of_the_file).then_some(row.id)
}

#[cfg(test)]
#[path = "../../../tests/unit/features/board/merge_tests.rs"]
mod tests;
