//! Interface-neutral commands. Any input (the terminal now, push-to-talk
//! later) is parsed here into a `Command`; memory commands run here and
//! return `Notice`s for the interface to print or speak.
//!
//! Adding a command: add a variant and `parse` arm plus one `COMMANDS` row in
//! `command.rs`, and handle it in `memory.rs` (or a sibling file). Interfaces
//! only need to change when the command controls the interface itself, such
//! as `/stop` or `/exit`.

mod abilities;
mod activity;
mod alerts_page;
mod backup;
mod board;
mod code_question;
mod command;
mod continue_conversation;
mod conversations_page;
mod delete_all;
mod delete_conversation;
mod fact_match;
mod memory;
mod memory_page;
mod menu;
mod name;
mod online;
mod panel;
mod report;
mod search_question;
mod search_request;
mod tap;
mod timer;
mod tool_request;

pub(crate) use abilities::{SwitchedOn, show_abilities};
pub(crate) use activity::show_activity;
pub(crate) use alerts_page::{serve_alerts, show_alerts};
pub(crate) use backup::backup;
pub(crate) use board::{serve_board, show_board};
pub(crate) use code_question::{asks_about_the_code, code_model};
pub(crate) use command::{Command, MemoryCommand, after_the_name, from_the_name, help_text, parse};
pub(crate) use continue_conversation::continue_conversation;
pub(crate) use conversations_page::{answer_continue, session_id, show_conversations};
pub(crate) use delete_all::{
    DeleteAllReply, WaitingDeleteAll, answer_delete_all, ask_to_delete_all,
};
pub(crate) use delete_conversation::{
    ConversationPress, ConversationTouch, DeleteAllHandle, EndConversation, delete_all_channel,
    serve_conversations,
};
pub(crate) use fact_match::words;
pub(crate) use memory::MemoryControl;
pub(crate) use memory_page::{MemoryTouch, serve_memory, show_memory};
pub(crate) use menu::{MenuTap, NewConversation, serve_menu};
pub(crate) use name::listen_for_name;
pub(crate) use online::{CloudFeatures, online};
pub(crate) use panel::{close_panel, show_panel, what_is_shown};
pub(crate) use report::show_report;
pub(crate) use search_question::{
    NO_SEARCH_LINE, SEARCH_QUESTION, SearchConsent, WaitingSearch, promises_a_search,
    search_consent,
};
pub(crate) use search_request::{asks_to_search, needs_the_web, only_the_web_knows};
pub(crate) use tap::{Tap, TapAction, tap_action};
pub(crate) use timer::{
    AnswerOutcome, TimerAnswer, TimerReaction, TimerTap, alert_of_timer, answer_tap, answer_timer,
    proposal_line, react_to,
};
pub(crate) use tool_request::{
    asked_when, asks_the_calendar, is_a_kind_of_event, is_time_remark, must_call_tool,
};

/// One user-facing line produced by a command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Notice {
    Info(String),
    Warning(String),
}

impl Notice {
    /// The line itself, for an interface that shows or speaks it its own way.
    pub(crate) fn text(&self) -> &str {
        match self {
            Self::Info(text) | Self::Warning(text) => text,
        }
    }
}
