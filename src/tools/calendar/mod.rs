//! The `calendar` tool: what is on Darren's primary Google Calendar. The model
//! says what was asked for, and Rust works out the dates and writes the answer.

mod answer;
mod dates;
mod first;
mod last_read;
mod said_date;
mod screen;

use std::{future::Future, sync::Arc, time::Duration};

use jiff::Zoned;
use orb_protocol::{CalendarMonth, CalendarPanel, MonthPanel};
use rig_agent::tool::{Tool, ToolContext, ToolExecutionError};
use rig_core::serde_json::{Value, json};
use tokio::sync::watch;

use crate::clients::google_calendar::{CalendarError, CalendarEvents, GoogleCalendar};
use crate::error_chain::error_chain;
use crate::features::event_warnings::LastRead;
use crate::features::panel::{PanelHandle, Showing};
pub(crate) use answer::About;
pub(crate) use answer::one_line;
use answer::{Found, MAX_ABOUT_CHARS, Scope};
use dates::{Asked, DayPart, When};
use first::Missing;
pub(crate) use first::{CalendarFirst, Told};
pub(crate) use said_date::SaidDate;
use screen::Screen;

/// The longest one call waits in all, over every read it makes. The client's own
/// limits are per request, and add up to far more than a spoken answer can wait.
const CALL_DEADLINE: Duration = Duration::from_secs(12);
/// Added to the answer once two events or more are on a connected screen.
const SCREEN_NOTE: &str = "The list is on the screen.";
/// Added to the answer once a month's page is on a connected screen.
const MONTH_NOTE: &str = "The month is on the screen.";
/// The answer about a time that is not on the list, such as last week.
const UNLISTED_WHEN: &str = "Tell the user: \"I can only look ahead: today and the coming days, \
                             weeks and months.\"";
/// The answer about a day and a month that make no date.
const NO_SUCH_DATE: &str = "Tell the user: \"There is no such date.\"";

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarArgs {
    /// `None` when the model wrote a time that is not on the list.
    #[serde(deserialize_with = "dates::listed_when")]
    pub when: Option<When>,
    #[serde(default, deserialize_with = "dates::listed_part")]
    pub part: Option<DayPart>,
    /// The day of the month of a date. Never from the model: see [`SaidDate`].
    #[serde(skip)]
    pub day: Option<i8>,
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
    /// What Jarvis says by itself, when no model is asked.
    pub(crate) const fn line(self) -> &'static str {
        match self {
            Self::SignIn => "Calendar needs signing in again.",
            Self::Unreachable => "I can't reach your calendar.",
        }
    }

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
    /// `None` when there is nothing to open.
    screen: Option<Screen>,
}

impl Answer {
    fn new(asked: &Asked, found: &Found<'_>, held: Option<&CalendarEvents>, now: &Zoned) -> Self {
        Self {
            text: answer::answer(asked, found, held, now.time_zone()),
            screen: screen::panel(asked, found, now),
        }
    }
}

/// The calendar as it was found at startup. A clone uses the same login.
#[derive(Clone)]
pub(crate) enum CalendarAccess {
    Ready(Arc<GoogleCalendar>),
    /// The login could not be used. The tool is still there, to say so.
    Unusable(CalendarFailure),
}

impl CalendarAccess {
    fn client(&self) -> Result<&GoogleCalendar, CalendarToolError> {
        match self {
            Self::Ready(client) => Ok(client),
            Self::Unusable(failure) => Err(CalendarToolError::Unusable(*failure)),
        }
    }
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
    /// A failed read in a run that asks the calendar first: the model reads what
    /// Darren said in its place.
    #[error("{feedback}")]
    ToldInstead {
        failure: CalendarFailure,
        feedback: String,
    },
}

/// The line printed for a failed read, with the reason the model is not told.
/// `None` for a login that could not be used, which startup warned about.
fn warning(error: &CalendarToolError) -> Option<String> {
    let cause = match error {
        // Holds no token, address or event: see each variant.
        CalendarToolError::Client(source) => error_chain(source),
        CalendarToolError::TimedOut => {
            format!("no answer within {} s", CALL_DEADLINE.as_secs())
        }
        // Printed where the read failed.
        CalendarToolError::Unusable(_) | CalendarToolError::ToldInstead { .. } => return None,
    };
    Some(format!("Warning: the calendar could not be read: {cause}"))
}

impl From<&CalendarToolError> for CalendarFailure {
    fn from(error: &CalendarToolError) -> Self {
        match error {
            CalendarToolError::Client(source) => Self::from(source),
            CalendarToolError::Unusable(failure) => *failure,
            CalendarToolError::TimedOut => Self::Unreachable,
            CalendarToolError::ToldInstead { failure, .. } => *failure,
        }
    }
}

/// Opens this month on the screen, for the menu (calendar 08). No model is
/// involved.
pub(crate) async fn open_calendar_month(
    access: &CalendarAccess,
    panels: &PanelHandle,
) -> Result<(), CalendarFailure> {
    open_month_at(&Zoned::now(), access, panels).await
}

/// Turns the calendar that shows to `month`. A failed read is told to that
/// screen and never said. A calendar that has been left hears neither.
pub(crate) async fn turn_calendar_month(
    access: &CalendarAccess,
    panels: &PanelHandle,
    month: CalendarMonth,
) {
    turn_month_at(&Zoned::now(), access, panels, month).await;
}

/// Whether `month` is near enough to today's to be read (calendar 08).
pub(crate) fn month_can_be_opened(month: CalendarMonth) -> bool {
    dates::is_openable(month, Zoned::now().date())
}

/// Opens the coming seven days on the screen, for the menu (panel-touch 01). No
/// model is involved.
pub(crate) async fn open_calendar_week(
    access: &CalendarAccess,
    panels: &PanelHandle,
) -> Result<(), CalendarFailure> {
    open_week_at(&Zoned::now(), access, panels).await
}

async fn open_month_at(
    now: &Zoned,
    access: &CalendarAccess,
    panels: &PanelHandle,
) -> Result<(), CalendarFailure> {
    let month = dates::month_of(now.date()).ok_or(CalendarFailure::Unreachable)?;
    let panel = read_month(access, month, now).await?;
    // A screen that left meanwhile has nothing to be told.
    if let Err(error) = panels.show_month(panel).await {
        eprintln!("Warning: could not show the calendar: {error}");
    }
    Ok(())
}

async fn turn_month_at(
    now: &Zoned,
    access: &CalendarAccess,
    panels: &PanelHandle,
    month: CalendarMonth,
) {
    let answered = match read_month(access, month, now).await {
        Ok(panel) => panels.update_month(panel).await,
        Err(failure) => panels.refuse_month(month, failure.line().to_owned()).await,
    };
    if let Err(error) = answered {
        eprintln!("Warning: could not answer the calendar: {error}");
    }
}

/// `month` as its Panel, from one read of its first moment to its last.
async fn read_month(
    access: &CalendarAccess,
    month: CalendarMonth,
    now: &Zoned,
) -> Result<MonthPanel, CalendarFailure> {
    let range = dates::month_range(month, now.time_zone());
    let read = within_call_deadline(async {
        let client = access.client()?;
        Ok(client.events_to_search(range.from, range.to).await?)
    })
    .await
    .map_err(reported)?;
    screen::month_panel(month, &read.events, read.has_more, now).ok_or(CalendarFailure::Unreachable)
}

async fn open_week_at(
    now: &Zoned,
    access: &CalendarAccess,
    panels: &PanelHandle,
) -> Result<(), CalendarFailure> {
    let calendar = within_call_deadline(async { Ok(read_week(access.client()?, now).await?) })
        .await
        .map_err(reported)?
        .ok_or(CalendarFailure::Unreachable)?;
    // A screen that left meanwhile has nothing to be told.
    if let Err(error) = panels.show_calendar(calendar).await {
        eprintln!("Warning: could not show the calendar: {error}");
    }
    Ok(())
}

/// Why a read for the screen failed, after the reason is printed.
fn reported(error: CalendarToolError) -> CalendarFailure {
    if let Some(warning) = warning(&error) {
        eprintln!("{warning}");
    }
    (&error).into()
}

/// `None` when Google said there is more but gave no event.
async fn read_week(
    client: &GoogleCalendar,
    now: &Zoned,
) -> Result<Option<CalendarPanel>, CalendarError> {
    let asked = dates::coming_week(now);
    let read = client.events(asked.range.from, asked.range.to).await?;
    let found = Found {
        scope: Scope::Range,
        about: None,
        events: read.events.iter().collect(),
        has_more: read.has_more,
    };
    Ok(screen::panel(&asked, &found, now).and_then(Screen::into_calendar))
}

/// Reads the calendar. It changes nothing, so it needs no approval.
pub(crate) struct CalendarTool {
    access: CalendarAccess,
    panels: PanelHandle,
    /// Answered from when Google cannot be reached.
    last_read: watch::Receiver<Option<LastRead>>,
}

impl CalendarTool {
    pub(crate) fn new(
        access: CalendarAccess,
        panels: PanelHandle,
        last_read: watch::Receiver<Option<LastRead>>,
    ) -> Self {
        Self {
            access,
            panels,
            last_read,
        }
    }

    /// The answer at `now`, with the list shown when there is one.
    async fn answer_at(
        &self,
        now: &Zoned,
        args: CalendarArgs,
    ) -> Result<String, CalendarToolError> {
        let client = self.access.client()?;
        let Some(when) = args.when else {
            return Ok(UNLISTED_WHEN.to_owned());
        };
        let Ok(asked) = dates::asked(when, args.part, args.day, now) else {
            return Ok(NO_SUCH_DATE.to_owned());
        };
        let answer = within_call_deadline(async {
            let answer = read_answer(client, &args, &asked, now).await?;
            Ok(self.with_screen(answer).await)
        })
        .await;
        let error = match answer {
            Ok(text) => return Ok(text),
            Err(error) => error,
        };
        if let Some(warning) = warning(&error) {
            eprintln!("{warning}");
        }
        self.answer_from_last_read(&error, args.about.as_deref(), &asked, now)
            .ok_or(error)
    }

    /// The answer for a question that an old chat answers too (memory-quality
    /// 16): the event named by the words of the question, in the coming year.
    /// The model's arguments are not read.
    async fn answer_first_at(
        &self,
        now: &Zoned,
        first: &CalendarFirst,
    ) -> Result<String, CalendarToolError> {
        let answer = match self.access.client() {
            Ok(client) => within_call_deadline(self.search_year(client, first, now)).await,
            Err(error) => Err(error),
        };
        let error = match answer {
            Ok(text) => return Ok(text),
            Err(error) => error,
        };
        if let Some(warning) = warning(&error) {
            eprintln!("{warning}");
        }
        let failure = CalendarFailure::from(&error);
        // The calendar wins with its last list too.
        let held = match failure {
            CalendarFailure::Unreachable => self
                .last_read
                .borrow()
                .as_ref()
                .and_then(|read| last_read::next_named(read, first.event(), now)),
            CalendarFailure::SignIn => None,
        };
        held.ok_or_else(|| CalendarToolError::ToldInstead {
            failure,
            feedback: first.instead(Missing::Failed(failure)),
        })
    }

    async fn search_year(
        &self,
        client: &GoogleCalendar,
        first: &CalendarFirst,
        now: &Zoned,
    ) -> Result<String, CalendarToolError> {
        let about = first.event();
        let asked = dates::year_ahead(now);
        let read = client
            .events_to_search(asked.range.from, asked.range.to)
            .await?;
        let events = answer::named_in_part(&read.events, about);
        if events.is_empty() {
            let missing = match read.events.last() {
                _ if !read.has_more => Missing::InTheNextYear,
                // In order of start, so all that starts before it was read.
                Some(last) => Missing::Before(answer::first_day(last.when, now.time_zone())),
                None => Missing::Unread,
            };
            return Ok(first.instead(missing));
        }
        // The next one, as `next_event` answers: one event opens no Panel.
        let found = Found {
            scope: Scope::NextEvent,
            about: Some(about),
            events: events.into_iter().take(1).collect(),
            has_more: read.has_more,
        };
        Ok(Answer::new(&asked, &found, None, now).text)
    }

    /// The answer from the last list read, for a calendar that cannot be
    /// reached. `None` for any other failure, so a login that needs signing in
    /// is never hidden behind old events, and for a time the list does not
    /// cover. It opens no Panel, which could not be told from a new one.
    fn answer_from_last_read(
        &self,
        error: &CalendarToolError,
        about: Option<&str>,
        asked: &Asked,
        now: &Zoned,
    ) -> Option<String> {
        match CalendarFailure::from(error) {
            CalendarFailure::Unreachable => {
                last_read::answer(self.last_read.borrow().as_ref()?, about, asked, now)
            }
            CalendarFailure::SignIn => None,
        }
    }

    /// Opens the calendar, and says so only when a list of events or a month's
    /// page is on a screen. A panel that cannot be shown does not fail the call.
    async fn with_screen(&self, answer: Answer) -> String {
        let Answer { mut text, screen } = answer;
        let (showing, note) = match screen {
            Some(Screen::Told(calendar)) => {
                (self.panels.show_calendar(calendar).await, Some(SCREEN_NOTE))
            }
            Some(Screen::Quiet(calendar)) => (self.panels.show_calendar(calendar).await, None),
            Some(Screen::Month(page)) => (self.panels.show_month(page).await, Some(MONTH_NOTE)),
            None => return text,
        };
        if let Some(note) = note
            && matches!(showing, Ok(Showing::OnScreen))
        {
            text.push('\n');
            text.push_str(note);
        }
        text
    }
}

/// Reads what `args` needs and writes the answer. A search by name, the next
/// event and a month read more than a listing does, and filter here (calendar P2).
async fn read_answer(
    client: &GoogleCalendar,
    args: &CalendarArgs,
    asked: &Asked,
    now: &Zoned,
) -> Result<Answer, CalendarError> {
    let about = args.about.as_deref().and_then(About::new);
    let about = about.as_ref();
    let range = asked.range;

    if args.when == Some(When::NextEvent) {
        let read = client.events_to_search(range.from, range.to).await?;
        let found = Found {
            scope: Scope::NextEvent,
            about,
            events: answer::upcoming(&read.events, about, now)
                .into_iter()
                .collect(),
            has_more: read.has_more,
        };
        return Ok(Answer::new(asked, &found, None, now));
    }

    let Some(named) = about else {
        if let Some(month) = asked.month {
            return month_answer(client, asked, month, now).await;
        }
        let read = client.events(range.from, range.to).await?;
        let found = Found {
            scope: Scope::Range,
            about,
            events: read.events.iter().collect(),
            has_more: read.has_more,
        };
        return Ok(Answer::new(asked, &found, None, now));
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
        return Ok(Answer::new(asked, &found, None, now));
    }

    let ahead = dates::ahead(now);
    let later = client.events_to_search(ahead.from, ahead.to).await?;
    let found = Found {
        scope: Scope::SearchedAhead,
        about,
        events: answer::named(&later.events, named),
        // The name may also be in what was not read of the range.
        has_more: later.has_more || read.has_more,
    };
    Ok(Answer::new(asked, &found, Some(&read), now))
}

/// The answer about a whole month, up to 100 events so the count is true. The
/// whole month is read for its page; the answer is about what `asked` covers,
/// which for the month that is on starts now.
async fn month_answer(
    client: &GoogleCalendar,
    asked: &Asked,
    month: CalendarMonth,
    now: &Zoned,
) -> Result<Answer, CalendarError> {
    let zone = now.time_zone();
    let whole = dates::month_range(month, zone);
    let read = client.events_to_search(whole.from, whole.to).await?;
    let found = Found {
        scope: Scope::Range,
        about: None,
        events: read
            .events
            .iter()
            .filter(|event| answer::overlaps(event.when, asked.range, zone))
            .collect(),
        has_more: read.has_more,
    };
    Ok(Answer {
        text: answer::answer(asked, &found, None, zone),
        screen: screen::month_panel(month, &read.events, read.has_more, now).map(Screen::Month),
    })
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
        // Measured on the real model (calendar 03), but for the last two
        // sentences; do not reword without measuring again.
        "Reads the user's calendar. Use it for any question about events, meetings, \
         appointments, plans, the schedule or being free or busy, such as \"what's on today?\" \
         or \"am I free on Friday?\". Give `when`: the day or week asked about, or `next_event` \
         for what comes next or when one named event is. Give `part` only when the user names a \
         part of the day. Give `about` only when the user names one event, with its main word. \
         `when` may also be a month."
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
                        "next_weekend", "this_week", "next_week", "this_month", "next_month",
                        "january", "february", "march", "april", "may", "june", "july",
                        "august", "september", "october", "november", "december", "next_event"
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
        context: &mut ToolContext,
        mut args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        if let Some(first) = context.get::<CalendarFirst>() {
            return self.answer_first_at(&Zoned::now(), first).await;
        }
        if let Some(date) = context.get::<SaidDate>() {
            date.put_in(&mut args);
        }
        self.answer_at(&Zoned::now(), args).await
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/tools/calendar/calendar_tests.rs"]
mod tests;
