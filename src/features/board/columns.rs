//! Read files sorted into the board's columns, every text and list cut to what
//! the message holds (work-board B1, B4).

use jiff::{Timestamp, tz::TimeZone};
use orb_protocol::{
    BoardCard, BoardCheck, BoardColumn, BoardPanel, MAX_BOARD_AREA_CHARS, MAX_BOARD_CARDS,
    MAX_BOARD_CHECK_CHARS, MAX_BOARD_CHECKS, MAX_BOARD_GOAL_CHARS, MAX_BOARD_NOTE_CHARS,
    MAX_BOARD_TITLE_CHARS,
};

use super::{
    parse::{Spec, Ticket, TicketStatus},
    text::cut,
};

const PLANNED_AREA: &str = "Planned";
const PLANNED_NOTE: &str = "Not planned in detail yet";

/// One directory under the board's: a spec and its ticket files.
#[derive(Debug)]
pub(super) struct Epic {
    /// The directory's name: the order of the epics.
    pub(super) slug: String,
    pub(super) spec: Spec,
    /// The tickets that could be read.
    pub(super) tickets: Vec<TicketFile>,
    /// Whether there are ticket files at all, readable or not.
    pub(super) has_ticket_files: bool,
}

#[derive(Debug)]
pub(super) struct TicketFile {
    /// The file's name without `.md`, "04-calendar-panel".
    pub(super) name: String,
    pub(super) ticket: Ticket,
}

impl TicketFile {
    /// The digits the name begins with; empty when it begins with none.
    fn number(&self) -> &str {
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

/// Where a ticket goes on the board.
#[derive(Clone, Copy)]
enum Place {
    Todo,
    Doing,
    Waiting,
    /// Counted, with no card.
    Done,
    Nowhere,
}

impl Place {
    /// B4: whatever waits for Darren is in "For you".
    fn of(status: TicketStatus) -> Self {
        match status {
            TicketStatus::NeedsTriage | TicketStatus::ReadyForAgent => Self::Todo,
            TicketStatus::InProgress => Self::Doing,
            TicketStatus::ReadyForHuman | TicketStatus::NeedsInfo | TicketStatus::InReview => {
                Self::Waiting
            }
            TicketStatus::Done => Self::Done,
            TicketStatus::Wontfix => Self::Nowhere,
        }
    }
}

/// The board of `epics`: in each column by epic, then by number, and in "To do"
/// the planned specs after the tickets.
pub(super) fn sort(mut epics: Vec<Epic>, as_of: String) -> BoardPanel {
    epics.sort_by(|a, b| a.slug.cmp(&b.slug));
    let (mut todo, mut doing, mut waiting) = (Vec::new(), Vec::new(), Vec::new());
    let mut planned = Vec::new();
    let mut done = 0_u32;
    for mut epic in epics {
        let title = epic.spec.title.take().unwrap_or_else(|| epic.slug.clone());
        if epic.spec.is_parked && !epic.has_ticket_files {
            planned.push(planned_card(&title, epic.spec.problem.take()));
        }
        epic.tickets.sort_by(|a, b| a.order().cmp(&b.order()));
        for file in epic.tickets {
            let cards = match Place::of(file.ticket.status) {
                Place::Todo => &mut todo,
                Place::Doing => &mut doing,
                Place::Waiting => &mut waiting,
                Place::Done => {
                    done = done.saturating_add(1);
                    continue;
                }
                Place::Nowhere => continue,
            };
            cards.push(card(&title, file));
        }
    }
    todo.append(&mut planned);
    BoardPanel::new(as_of, column(todo), column(doing), column(waiting), done)
        .expect("every text and list was cut to its limit")
}

/// "Files of 29 December": the day of the newest change, where the Pi is.
pub(super) fn as_of(newest: Option<Timestamp>, zone: TimeZone) -> String {
    match newest {
        Some(changed) => changed
            .to_zoned(zone)
            .strftime("Files of %-d %B")
            .to_string(),
        None => "Files of an unknown day".to_owned(),
    }
}

/// How many of `count` there are, as the message counts.
fn count(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

fn column(mut cards: Vec<BoardCard>) -> BoardColumn {
    let total = count(cards.len());
    cards.truncate(MAX_BOARD_CARDS);
    BoardColumn { total, cards }
}

/// The epic's title and the ticket's number. A long title gives way, so that
/// the number stays.
fn area(epic: &str, number: &str) -> String {
    if number.is_empty() {
        return cut(epic, MAX_BOARD_AREA_CHARS);
    }
    let room = MAX_BOARD_AREA_CHARS.saturating_sub(number.len() + 1);
    cut(
        &format!("{} {number}", cut(epic, room)),
        MAX_BOARD_AREA_CHARS,
    )
}

fn card(epic: &str, file: TicketFile) -> BoardCard {
    let area = area(epic, file.number());
    let TicketFile { name, ticket } = file;
    let mut checks = ticket.checks;
    let total = count(checks.len());
    let met = count(checks.iter().filter(|check| check.met).count());
    // Open ones first, each group in the order of the file.
    checks.sort_by_key(|check| check.met);
    checks.truncate(MAX_BOARD_CHECKS);
    BoardCard {
        area,
        title: cut(&ticket.title.unwrap_or(name), MAX_BOARD_TITLE_CHARS),
        note: ticket.note.map(|note| cut(&note, MAX_BOARD_NOTE_CHARS)),
        goal: ticket.goal.map(|goal| cut(&goal, MAX_BOARD_GOAL_CHARS)),
        checks: checks
            .into_iter()
            .map(|check| BoardCheck {
                text: cut(&check.text, MAX_BOARD_CHECK_CHARS),
                met: check.met,
            })
            .collect(),
        met,
        total,
    }
}

/// The one card of a spec that is parked and not yet split into tickets (B1).
fn planned_card(title: &str, problem: Option<String>) -> BoardCard {
    BoardCard {
        area: PLANNED_AREA.to_owned(),
        title: cut(title, MAX_BOARD_TITLE_CHARS),
        note: Some(PLANNED_NOTE.to_owned()),
        goal: problem.map(|problem| cut(&problem, MAX_BOARD_GOAL_CHARS)),
        checks: Vec::new(),
        met: 0,
        total: 0,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/board/columns_tests.rs"]
mod tests;
