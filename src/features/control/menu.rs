//! The menu on the screen (panel-touch 01): a tap opens a Panel at once, without
//! the model and without a word said.

use orb_protocol::{CalendarMonth, MenuPanel, PanelName};
use tokio::sync::mpsc;

use super::{
    Notice, alerts_page, conversations_page::open_conversation, memory_page, show_activity,
    show_alerts, show_board, show_conversations, show_memory, show_panel,
};
use crate::features::{board::Board, panel::PanelHandle, unasked::Alerts};
use crate::storage::{ActivityRepository, ConversationsRepository, FactsRepository};
use crate::tools::calendar::{
    CalendarAccess, CalendarFailure, month_can_be_opened, open_calendar_month, open_calendar_week,
    turn_calendar_month,
};

const NO_CALENDAR: &str = "The calendar is not set up.";

/// One tap on the menu, a turn of the calendar, or a tap on a conversation.
/// Untrusted input: it can only open, turn or leave a Panel.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MenuTap {
    Open(MenuPanel),
    /// Another month of the calendar that shows (calendar 08).
    Month(CalendarMonth),
    /// One of the conversations on their page (sessions 02).
    Conversation(u64),
    /// The screen closed the Panel, so one still being read must not open.
    Left,
}

/// A tap on the menu's "New conversation". The loop that holds the conversation
/// takes it, not [`serve_menu`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct NewConversation;

/// Opens what is tapped until the screen's server is gone. A later tap drops an
/// opening that is still reading, so the last one wins. Why a Panel did not open
/// goes to `said`, for the loop to say once it is idle; a full queue drops it.
///
/// Safe to drop at any `.await`: opening a Panel stores nothing but the removal
/// of the board's finished rows and the marking of the alerts as seen, one
/// transaction each. Dropped between showing the alerts and marking them, they
/// count as new once more.
#[expect(
    clippy::too_many_arguments,
    reason = "one for each Panel it can fill, and the two queues"
)]
pub(crate) async fn serve_menu(
    mut taps: mpsc::Receiver<MenuTap>,
    panels: &PanelHandle,
    calendar: Option<&CalendarAccess>,
    board: &Board,
    activity: Option<&ActivityRepository>,
    facts: Option<&FactsRepository>,
    alerts: &Alerts,
    conversations: Option<&ConversationsRepository>,
    said: mpsc::Sender<Notice>,
) {
    let mut next = next_tap(&mut taps).await;
    while let Some(tap) = next {
        next = tokio::select! {
            biased;
            newer = next_tap(&mut taps) => newer,
            () = open(tap, panels, calendar, board, activity, facts, alerts, conversations, &said) => {
                next_tap(&mut taps).await
            }
        };
    }
}

/// The next tap that asks for something. A month too far away is ignored here,
/// so that it does not drop what is being read.
///
/// Safe to drop at any `.await`: what it drops itself asks for nothing.
async fn next_tap(taps: &mut mpsc::Receiver<MenuTap>) -> Option<MenuTap> {
    loop {
        match taps.recv().await {
            Some(MenuTap::Month(month)) if !month_can_be_opened(month) => {}
            tap => return tap,
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "one for each Panel it can fill")]
async fn open(
    tap: MenuTap,
    panels: &PanelHandle,
    calendar: Option<&CalendarAccess>,
    board: &Board,
    activity: Option<&ActivityRepository>,
    facts: Option<&FactsRepository>,
    alerts: &Alerts,
    conversations: Option<&ConversationsRepository>,
    said: &mpsc::Sender<Notice>,
) {
    let panel = match tap {
        MenuTap::Open(panel) => panel,
        MenuTap::Month(month) => return turn_to(month, panels, calendar).await,
        MenuTap::Conversation(id) => return open_conversation(id, panels, conversations).await,
        MenuTap::Left => return,
    };
    let failure = match panel {
        MenuPanel::Stats => refused(show_panel(panels, PanelName::Stats).await),
        MenuPanel::Camera => refused(show_panel(panels, PanelName::Camera).await),
        MenuPanel::Board => {
            let reply = show_board(panels, board).await;
            for notice in reply.printed {
                if let Notice::Warning(warning) = notice {
                    eprintln!("Warning: {warning}");
                }
            }
            reply.said
        }
        MenuPanel::Activity => {
            let shown = show_activity(panels, activity).await;
            shown.warning().map(|warning| {
                eprintln!("Warning: {warning}");
                shown.said()
            })
        }
        MenuPanel::Memory => match show_memory(panels, facts).await {
            Ok(_) => None,
            Err(warning) => {
                eprintln!("Warning: {warning}");
                Some(memory_page::unreadable())
            }
        },
        MenuPanel::Alerts => match show_alerts(panels, alerts).await {
            Ok(_) => None,
            Err(unread) => {
                eprintln!("Warning: {}", unread.warning);
                Some(alerts_page::unreadable())
            }
        },
        MenuPanel::Conversations => match show_conversations(panels, conversations).await {
            Ok(_) => None,
            Err(unread) => {
                eprintln!("Warning: {}", unread.warning);
                Some(unread.said)
            }
        },
        MenuPanel::Calendar => match calendar {
            Some(access) => unopened(open_calendar_month(access, panels).await),
            None => Some(Notice::Info(NO_CALENDAR.to_owned())),
        },
        MenuPanel::CalendarWeek => match calendar {
            Some(access) => unopened(open_calendar_week(access, panels).await),
            None => Some(Notice::Info(NO_CALENDAR.to_owned())),
        },
    };
    if let Some(notice) = failure {
        let _ = said.try_send(notice);
    }
}

/// Another month is shown, or why not, without a word said.
async fn turn_to(month: CalendarMonth, panels: &PanelHandle, calendar: Option<&CalendarAccess>) {
    match calendar {
        Some(access) => turn_calendar_month(access, panels, month).await,
        None => {
            if let Err(error) = panels.refuse_month(month, NO_CALENDAR.to_owned()).await {
                eprintln!("Warning: could not answer the calendar: {error}");
            }
        }
    }
}

/// Why the calendar did not open, to be said.
fn unopened(opened: Result<(), CalendarFailure>) -> Option<Notice> {
    opened
        .err()
        .map(|failure| Notice::Warning(failure.line().to_owned()))
}

/// What is left to say of a Panel opened by name: that it opened can be seen.
fn refused(notice: Notice) -> Option<Notice> {
    match notice {
        Notice::Info(_) => None,
        Notice::Warning(_) => Some(notice),
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/menu_tests.rs"]
mod tests;
