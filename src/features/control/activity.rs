//! The activity page (observability 02), without the model: "show the activity",
//! `/activity` and the menu's button. What was said goes from the archive to this
//! Pi's screen and nowhere else: not to a log, a span or a model request.

use std::time::Duration;

use jiff::{Timestamp, Zoned};
use orb_protocol::{
    ActivityAnswer, ActivityCode, ActivityKind, ActivityOutcome, ActivityPanel, ActivityStep,
    ActivityToday, ActivityToolOutcome, MAX_ACTIVITY_ANSWERS, MAX_ACTIVITY_ASKED_CHARS,
    MAX_ACTIVITY_FILE_CHARS, MAX_ACTIVITY_FILES, MAX_ACTIVITY_LABEL_CHARS,
    MAX_ACTIVITY_REPLIED_CHARS, MAX_ACTIVITY_STEPS,
};
use rig_agent::tool::Tool;

use super::Notice;
use crate::features::{
    panel::{PanelHandle, Showing},
    stats::machine::SystemMachine,
};
use crate::storage::{
    Activity, ActivityRepository, CodeRunReport, Ending, PastAnswer, PastAnswerId, PastRun,
    TodayAnswers, ToolOutcome, ToolReport, TurnKind, TurnReport,
};
use crate::tools::{
    build_panel::BuildPanelTool,
    calendar::CalendarTool,
    close_panel::ClosePanelTool,
    current_time::CurrentTimeTool,
    show_panel::ShowPanelTool,
    system_status_tool::SystemStatusTool,
    timers::{cancel_timer::CancelTimerTool, list_timers::ListTimersTool, set_timer::SetTimerTool},
    web_search::WebSearchTool,
};

const SHOWING: &str = "Showing the activity.";
const NO_SCREEN: &str = "No screen is connected to show it on.";
const UNREADABLE: &str = "I cannot read the activity.";

const DAY_FORMAT: &str = "%A %-d %B";
const TIME_FORMAT: &str = "%-I:%M %p";

/// Where the ids of stopped code questions, which have no turn, begin: above
/// every turn's, and below 2^53, up to which the screen counts exactly.
const UNARCHIVED_IDS_FROM: u64 = 1 << 52;

/// What asking for the activity came to.
pub(crate) enum ActivityShown {
    Opened,
    NoScreen,
    /// Nothing opened; holds what the terminal is warned of.
    Failed(String),
}

impl ActivityShown {
    /// The one sentence that answers the request.
    pub(crate) fn said(&self) -> Notice {
        Notice::Info(
            match self {
                Self::Opened => SHOWING,
                Self::NoScreen => NO_SCREEN,
                Self::Failed(_) => UNREADABLE,
            }
            .to_owned(),
        )
    }

    pub(crate) fn warning(&self) -> Option<&str> {
        match self {
            Self::Opened | Self::NoScreen => None,
            Self::Failed(warning) => Some(warning),
        }
    }
}

/// Runs `Command::ShowActivity`: reads the latest answers and puts them on the
/// screen, as they are now. With none yet the page still opens. No model is
/// involved.
pub(crate) async fn show_activity(
    panels: &PanelHandle,
    activity: Option<&ActivityRepository>,
) -> ActivityShown {
    let Some(activity) = activity else {
        return ActivityShown::Failed(
            "there is no activity: local memory storage is unavailable".to_owned(),
        );
    };
    let now = Zoned::now();
    // A day that cannot be found begins now, so it counts nothing wrong.
    let today = now
        .start_of_day()
        .map_or_else(|_| now.timestamp(), |start| start.timestamp());
    let read = activity
        .activity(today.as_millisecond(), MAX_ACTIVITY_ANSWERS)
        .await;
    let panel = match read {
        Ok(read) => activity_panel(&read, &now),
        // The message of a `StorageError` already names its cause.
        Err(error) => {
            return ActivityShown::Failed(format!("the activity could not be read: {error}"));
        }
    };
    match panels.show_activity(panel).await {
        Ok(Showing::OnScreen) => ActivityShown::Opened,
        Ok(Showing::NoScreen) => ActivityShown::NoScreen,
        Err(error) => ActivityShown::Failed(format!("could not show the activity: {error}")),
    }
}

/// The page of `activity`, its days named as seen at `now`. A value that was not
/// observed is left out, never zero.
fn activity_panel(activity: &Activity, now: &Zoned) -> ActivityPanel {
    let today = today_totals(&activity.today);
    let answers = activity
        .newest
        .iter()
        .take(MAX_ACTIVITY_ANSWERS)
        .map(|past| answer(past, now))
        .collect();
    ActivityPanel::new(today, answers)
        .expect("every text and list was cut to its limit, and the failed are among today's")
}

fn today_totals(today: &TodayAnswers) -> ActivityToday {
    ActivityToday {
        answers: today.answers,
        failed: today.failed,
        average_ms: today.average.map(millis),
    }
}

fn answer(past: &PastAnswer, now: &Zoned) -> ActivityAnswer {
    let (kind, total, first_sound, steps, sent) = match &past.run {
        PastRun::Home {
            report,
            first_audio,
        } => {
            let kind = match report.kind {
                TurnKind::Prompt => ActivityKind::Question,
                TurnKind::Reminder => ActivityKind::Reminder,
            };
            let total = Some(report.total);
            (kind, total, *first_audio, steps(report), None)
        }
        PastRun::Cloud(run) => {
            let total = run.as_ref().map(|run| run.elapsed);
            let sent = run.as_ref().map(code);
            (ActivityKind::Code, total, None, Vec::new(), sent)
        }
        PastRun::CutOff => (ActivityKind::Question, None, None, Vec::new(), None),
    };
    let (day, time) = when(past.at_unix_ms, now);
    ActivityAnswer {
        id: match past.id {
            PastAnswerId::Turn(turn) => u64::try_from(turn.0).unwrap_or_default(),
            PastAnswerId::Unarchived(run) => {
                UNARCHIVED_IDS_FROM.saturating_add(u64::try_from(run).unwrap_or_default())
            }
        },
        day,
        time,
        kind,
        outcome: match past.ending {
            Ending::Answered => ActivityOutcome::Answered,
            Ending::Failed => ActivityOutcome::Failed,
            Ending::Stopped => ActivityOutcome::Stopped,
        },
        asked: past
            .asked
            .as_deref()
            .map(|asked| shown(asked, MAX_ACTIVITY_ASKED_CHARS, LineBreaks::Spaces)),
        replied: past
            .replied
            .as_deref()
            .map(|replied| shown(replied, MAX_ACTIVITY_REPLIED_CHARS, LineBreaks::Kept)),
        total_ms: total.map(millis),
        first_sound_ms: first_sound.map(millis),
        steps,
        code: sent,
    }
}

/// The day and the time of an answer, an alert or a conversation, in Jarvis's words.
pub(super) fn when(at_unix_ms: i64, now: &Zoned) -> (String, String) {
    let Ok(at) = Timestamp::from_millisecond(at_unix_ms) else {
        return ("Unknown day".to_owned(), "Unknown time".to_owned());
    };
    let at = at.to_zoned(now.time_zone().clone());
    let day = if at.date() == now.date() {
        "Today".to_owned()
    } else if at.date().tomorrow().is_ok_and(|next| next == now.date()) {
        "Yesterday".to_owned()
    } else {
        at.strftime(DAY_FORMAT).to_string()
    };
    (day, at.strftime(TIME_FORMAT).to_string())
}

/// The steps in the order they happened. The policy allows a tool only on the
/// first model call, so it ran between the first call and the second.
fn steps(report: &TurnReport) -> Vec<ActivityStep> {
    let mut calls = report.stages.iter().map(|stage| ActivityStep::Model {
        ms: stage.elapsed.map(millis),
    });
    let mut steps = Vec::new();
    // A search is not timed.
    if report.searched_memory {
        steps.push(ActivityStep::Memory { ms: None });
    }
    steps.extend(calls.next());
    steps.extend(report.tool.as_ref().map(tool_step));
    steps.extend(calls);
    steps.truncate(MAX_ACTIVITY_STEPS);
    steps
}

fn tool_step(tool: &ToolReport) -> ActivityStep {
    ActivityStep::Tool {
        name: tool_word(&tool.name).to_owned(),
        ms: tool.elapsed.map(millis),
        outcome: match tool.outcome {
            ToolOutcome::Success => ActivityToolOutcome::Done,
            ToolOutcome::Error => ActivityToolOutcome::Failed,
            // Neither was run.
            ToolOutcome::Refused | ToolOutcome::Skipped => ActivityToolOutcome::Refused,
            ToolOutcome::Incomplete => ActivityToolOutcome::NotFinished,
        },
    }
}

/// What Darren calls a tool. A name the model made up is not repeated.
fn tool_word(name: &str) -> &'static str {
    const WORDS: [(&str, &str); 10] = [
        (CurrentTimeTool::NAME, "Clock"),
        (SystemStatusTool::<SystemMachine>::NAME, "Pi status"),
        (ShowPanelTool::NAME, "Open panel"),
        (ClosePanelTool::NAME, "Close panel"),
        (BuildPanelTool::NAME, "New panel"),
        (SetTimerTool::NAME, "Set timer"),
        (CancelTimerTool::NAME, "Cancel timer"),
        (ListTimersTool::NAME, "Timers"),
        (CalendarTool::NAME, "Calendar"),
        (WebSearchTool::NAME, "Web search"),
    ];
    WORDS
        .iter()
        .find(|(tool, _)| *tool == name)
        .map_or("Unknown tool", |(_, word)| word)
}

/// What a code question sent: the first files by name, the rest counted.
fn code(run: &CodeRunReport) -> ActivityCode {
    let files: Vec<String> = run
        .files
        .iter()
        .take(MAX_ACTIVITY_FILES)
        .map(|path| shown(path, MAX_ACTIVITY_FILE_CHARS, LineBreaks::Spaces))
        .collect();
    ActivityCode {
        model: shown(&run.model, MAX_ACTIVITY_LABEL_CHARS, LineBreaks::Spaces),
        requests: u32::try_from(run.requests).unwrap_or(u32::MAX),
        input_tokens: run.tokens.map(|tokens| tokens.input),
        output_tokens: run.tokens.map(|tokens| tokens.output),
        more_files: u32::try_from(run.files.len() - files.len()).unwrap_or(u32::MAX),
        files,
    }
}

/// What becomes of a line break.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum LineBreaks {
    Kept,
    Spaces,
}

/// `text` as the screen gets it: control characters as spaces, and at most
/// `max_chars` characters, a longer one ending in an ellipsis within the limit.
pub(super) fn shown(text: &str, max_chars: usize, line_breaks: LineBreaks) -> String {
    let mut kept: String = text
        .chars()
        .take(max_chars)
        .map(|c| {
            let is_break = c == '\n' && line_breaks == LineBreaks::Kept;
            if c.is_control() && !is_break { ' ' } else { c }
        })
        .collect();
    if text.chars().nth(max_chars).is_some() {
        kept.pop();
        kept.push('…');
    }
    kept
}

/// A duration as whole milliseconds.
fn millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "../../../tests/unit/features/control/activity_tests.rs"]
mod tests;
