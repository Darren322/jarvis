//! The `calendar` tool: what is on Darren's primary Google Calendar. The model
//! says what was asked for, and Rust works out the dates and writes the answer.

mod answer;
mod dates;
mod screen;

use std::{future::Future, time::Duration};

use jiff::Zoned;
use orb_protocol::CalendarPanel;
use rig_agent::tool::{Tool, ToolContext, ToolExecutionError};
use rig_core::serde_json::{Value, json};

use crate::clients::google_calendar::{CalendarError, GoogleCalendar};
use crate::features::panel::{PanelHandle, Showing};
use answer::{About, Found, MAX_ABOUT_CHARS, Scope};
use dates::{Asked, DayPart, When};

/// The longest one call waits in all, over every read it makes. The client's own
/// limits are per request, and add up to far more than a spoken answer can wait.
const CALL_DEADLINE: Duration = Duration::from_secs(12);
/// Added to the answer once the events are on a connected screen.
const SCREEN_NOTE: &str = "The list is on the screen.";

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarArgs {
    pub when: When,
    #[serde(default)]
    pub part: Option<DayPart>,
    /// The main word of one named event.
    #[serde(default)]
    pub about: Option<String>,
}

/// Why the calendar cannot be read (calendar Q6).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CalendarFailure {
    SignIn,
    Unreachable,
}

impl CalendarFailure {
    /// What the model is told to say.
    const fn to_say(self) -> &'static str {
        match self {
            Self::SignIn => "Tell the user: \"Calendar needs signing in again.\"",
            Self::Unreachable => "Tell the user: \"I can't reach your calendar.\"",
        }
    }
}

impl From<&CalendarError> for CalendarFailure {
    fn from(error: &CalendarError) -> Self {
        if error.needs_sign_in() {
            Self::SignIn
        } else {
            Self::Unreachable
        }
    }
}

/// What one call found.
struct Answer {
    /// What the model reads.
    text: String,
    /// `None` when there is too little to show.
    screen: Option<CalendarPanel>,
}

impl Answer {
    fn new(asked: &Asked, found: &Found<'_>, now: &Zoned) -> Self {
        Self {
            text: answer::answer(asked, found, now.time_zone()),
            screen: screen::panel(asked, found, now),
        }
    }
}

/// The calendar as it was found at startup.
pub(crate) enum CalendarAccess {
    Ready(Box<GoogleCalendar>),
    /// The login could not be used. The tool is still there, to say so.
    Unusable(CalendarFailure),
}

/// Each message is what the model is told, and holds nothing of the source's.
#[derive(Debug, thiserror::Error)]
pub(crate) enum CalendarToolError {
    #[error("{}", CalendarFailure::from(.0).to_say())]
    Client(#[from] CalendarError),
    #[error("{}", .0.to_say())]
    Unusable(CalendarFailure),
    #[error("{}", CalendarFailure::Unreachable.to_say())]
    TimedOut,
}

/// Reads the calendar. It changes nothing, so it needs no approval.
pub(crate) struct CalendarTool {
    access: CalendarAccess,
    panels: PanelHandle,
}

impl CalendarTool {
    pub(crate) fn new(access: CalendarAccess, panels: PanelHandle) -> Self {
        Self { access, panels }
    }

    /// The answer at `now`, with the list shown when there is one.
    async fn answer_at(
        &self,
        now: &Zoned,
        args: CalendarArgs,
    ) -> Result<String, CalendarToolError> {
        let client = match &self.access {
            CalendarAccess::Ready(client) => client,
            CalendarAccess::Unusable(failure) => {
                return Err(CalendarToolError::Unusable(*failure));
            }
        };
        within_call_deadline(async {
            let asked = dates::asked(args.when, args.part, now);
            let answer = read_answer(client, &args, &asked, now).await?;
            Ok(self.with_screen(answer).await)
        })
        .await
    }

    /// Shows the events, and says so only when they are on a screen. A panel
    /// that cannot be shown does not fail the call.
    async fn with_screen(&self, answer: Answer) -> String {
        let Answer { mut text, screen } = answer;
        if let Some(calendar) = screen
            && let Ok(Showing::OnScreen) = self.panels.show_calendar(calendar).await
        {
            text.push('\n');
            text.push_str(SCREEN_NOTE);
        }
        text
    }
}

/// Reads what `args` needs and writes the answer. A search by name, and the
/// next event, read more than a listing does, and filter here (calendar P2).
async fn read_answer(
    client: &GoogleCalendar,
    args: &CalendarArgs,
    asked: &Asked,
    now: &Zoned,
) -> Result<Answer, CalendarError> {
    let about = args.about.as_deref().and_then(About::new);
    let about = about.as_ref();
    let range = asked.range;

    if args.when == When::NextEvent {
        let read = client.events_to_search(range.from, range.to).await?;
        let found = Found {
            scope: Scope::NextEvent,
            about,
            events: answer::upcoming(&read.events, about, now)
                .into_iter()
                .collect(),
            has_more: read.has_more,
        };
        return Ok(Answer::new(asked, &found, now));
    }

    let Some(named) = about else {
        let read = client.events(range.from, range.to).await?;
        let found = Found {
            scope: Scope::Range,
            about,
            events: read.events.iter().collect(),
            has_more: read.has_more,
        };
        return Ok(Answer::new(asked, &found, now));
    };

    let read = client.events_to_search(range.from, range.to).await?;
    let events = answer::named(&read.events, named);
    if !events.is_empty() {
        let found = Found {
            scope: Scope::Range,
            about,
            events,
            has_more: read.has_more,
        };
        return Ok(Answer::new(asked, &found, now));
    }

    let ahead = dates::ahead(now);
    let read = client.events_to_search(ahead.from, ahead.to).await?;
    let found = Found {
        scope: Scope::SearchedAhead,
        about,
        events: answer::named(&read.events, named),
        has_more: read.has_more,
    };
    Ok(Answer::new(asked, &found, now))
}

async fn within_call_deadline<T>(
    call: impl Future<Output = Result<T, CalendarToolError>>,
) -> Result<T, CalendarToolError> {
    tokio::time::timeout(CALL_DEADLINE, call)
        .await
        .unwrap_or(Err(CalendarToolError::TimedOut))
}

impl Tool for CalendarTool {
    const NAME: &'static str = "calendar";

    type Args = CalendarArgs;
    type Output = String;
    type Error = CalendarToolError;

    fn description(&self) -> String {
        // Measured on the real model (calendar 03); do not reword without
        // measuring again.
        "Reads the user's calendar. Use it for any question about events, meetings, \
         appointments, plans, the schedule or being free or busy, such as \"what's on today?\" \
         or \"am I free on Friday?\". Give `when`: the day or week asked about, or `next_event` \
         for what comes next or when one named event is. Give `part` only when the user names a \
         part of the day. Give `about` only when the user names one event, with its main word."
            .to_string()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "when": {
                    "type": "string",
                    "enum": [
                        "today", "tonight", "tomorrow", "monday", "tuesday", "wednesday",
                        "thursday", "friday", "saturday", "sunday", "this_weekend",
                        "this_week", "next_week", "next_event"
                    ],
                    "description": "The day or week asked about, or next_event."
                },
                "part": {
                    "type": "string",
                    "enum": ["morning", "afternoon", "evening"],
                    "description": "The part of the day, if one is named."
                },
                "about": {
                    "type": "string",
                    "maxLength": MAX_ABOUT_CHARS,
                    "description": "The main word of one named event, such as \"dentist\"."
                }
            },
            "required": ["when"],
            "additionalProperties": false
        })
    }

    fn map_error(&self, error: Self::Error) -> ToolExecutionError {
        let feedback = error.to_string();
        ToolExecutionError::from_error(error).with_model_feedback(feedback)
    }

    async fn call(
        &self,
        _context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        self.answer_at(&Zoned::now(), args).await
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/tools/calendar/calendar_tests.rs"]
mod tests;
