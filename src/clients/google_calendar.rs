//! Client for Darren's primary Google Calendar. It is Jarvis's only request to
//! the internet, so what it sends is fixed here: the login, the word `primary`
//! and the two times (calendar Q2). The LAN rule in `local_endpoint.rs` does not
//! apply to it and is not changed for it.
//!
//! No error or `Debug` output holds a token, the client secret or an event.

use std::{
    fmt,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::PermissionsExt,
    path::Path,
    sync::Mutex,
    time::Duration,
};

use jiff::{Timestamp, civil::Date};
use reqwest::{RequestBuilder, Response, StatusCode, Url, header::CONTENT_TYPE, redirect::Policy};
use serde::{Deserialize, de::DeserializeOwned};
use tokio::time::Instant;

use crate::config::CalendarConfig;

const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const EVENTS_URL: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";
/// Bounds opening one connection.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Bounds one request, including reading the reply.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// An access token is replaced this long before Google says it ends.
const EXPIRY_MARGIN: Duration = Duration::from_secs(60);
/// The most events a listing returns (calendar Q3).
const MAX_EVENTS: usize = 8;
/// The most events a search reads, to find one by its title here (calendar P5),
/// and the most read of a month (calendar 08).
const MAX_SEARCH_EVENTS: usize = 100;
/// Any permission bit for the group or others.
const OTHER_USERS_MODE: u32 = 0o077;
/// The refusals that only a new login ends: it was revoked or unused for six
/// months, or the app it belongs to is gone.
const LOGIN_ENDED: &[&str] = &["invalid_grant", "invalid_client", "deleted_client"];
/// A login file holds three short strings.
const MAX_LOGIN_BYTES: usize = 4 * 1024;
/// The token reply and a listing.
const MAX_RESPONSE_BYTES: usize = 64 * 1024;
/// A search reply holds up to [`MAX_SEARCH_EVENTS`] events, each with a title
/// and a place that Google does not keep short.
const MAX_SEARCH_RESPONSE_BYTES: usize = 512 * 1024;
/// A longer title or place is cut at the last character boundary that fits.
const MAX_TEXT_BYTES: usize = 200;
/// Descriptions and guests are never asked for (calendar P3). Of an invitation,
/// only Darren's own answer is (P6): no name or address, and `maxAttendees` leaves
/// the other guests out. The page token is only checked for presence, to know
/// that the list is not complete.
const EVENT_FIELDS: &str =
    "items(summary,location,start,end,attendees(self,responseStatus)),nextPageToken";

#[derive(Debug, thiserror::Error)]
pub(crate) enum CalendarError {
    #[error("could not read the Google Calendar login file")]
    LoginUnreadable(#[source] io::Error),
    #[error("Google Calendar login file is not a regular file")]
    LoginNotAFile,
    #[error("Google Calendar login file is open to other users; set its mode to 600")]
    LoginExposed,
    #[error("Google Calendar login file is over {MAX_LOGIN_BYTES} bytes")]
    LoginTooLarge,
    /// The position only: a parse error would quote the file.
    #[error("Google Calendar login file is not the expected JSON (line {line}, column {column})")]
    LoginMalformed { line: usize, column: usize },
    #[error("Google Calendar login file has an empty value")]
    LoginIncomplete,
    #[error("Google has ended the Calendar login; sign in again")]
    LoginExpired,
    #[error("Google Calendar refused a new access token; sign in again")]
    Unauthorized,
    #[error("could not build the Google Calendar HTTP client")]
    HttpClient(#[source] reqwest::Error),
    /// Carries no URL: it would name the dates asked about.
    #[error("could not reach Google Calendar")]
    Http(#[source] reqwest::Error),
    #[error("Google Calendar returned {0}")]
    Status(StatusCode),
    #[error("Google Calendar reply was too large")]
    TooLarge,
    /// The position only: a parse error would quote the reply.
    #[error("Google Calendar reply was not the expected JSON (line {line}, column {column})")]
    MalformedReply { line: usize, column: usize },
    #[error("Google Calendar sent an event without a usable start and end")]
    UnusableEvent,
}

impl CalendarError {
    /// True when only signing in again can help. Otherwise the calendar just
    /// could not be reached (calendar Q6).
    pub(crate) fn needs_sign_in(&self) -> bool {
        match self {
            Self::LoginUnreadable(_)
            | Self::LoginNotAFile
            | Self::LoginExposed
            | Self::LoginTooLarge
            | Self::LoginMalformed { .. }
            | Self::LoginIncomplete
            | Self::LoginExpired
            | Self::Unauthorized => true,
            Self::HttpClient(_)
            | Self::Http(_)
            | Self::Status(_)
            | Self::TooLarge
            | Self::MalformedReply { .. }
            | Self::UnusableEvent => false,
        }
    }

    /// Every request error passes through here, so none keeps its URL.
    fn http(source: reqwest::Error) -> Self {
        Self::Http(source.without_url())
    }
}

/// A value that must never be printed.
#[derive(Clone, Deserialize)]
#[serde(transparent)]
struct Secret(String);

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[redacted]")
    }
}

/// The login file of calendar P1.
#[derive(Deserialize)]
struct Login {
    client_id: String,
    client_secret: Secret,
    refresh_token: Secret,
}

struct AccessToken {
    value: Secret,
    requested_at: Instant,
    /// How long after `requested_at` the token is still used.
    usable_for: Duration,
}

impl AccessToken {
    fn is_usable_at(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.requested_at) < self.usable_for
    }
}

#[derive(Debug)]
pub(crate) struct CalendarEvents {
    /// In order of start, at most as many as the read asks for.
    pub(crate) events: Vec<CalendarEvent>,
    /// The range holds events that are not listed: there are more than the read
    /// asks for, or Google cut its page short. An empty list with this set does
    /// not mean the time is free.
    pub(crate) has_more: bool,
}

/// `title` and `place` are untrusted: an invitation can come from a stranger
/// (calendar Q5).
pub(crate) struct CalendarEvent {
    pub(crate) title: Option<String>,
    pub(crate) place: Option<String>,
    pub(crate) when: EventTime,
}

impl fmt::Debug for CalendarEvent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CalendarEvent")
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EventTime {
    Timed {
        start: Timestamp,
        end: Timestamp,
    },
    /// `last` is the last day of the event, not the day after it.
    WholeDays {
        first: Date,
        last: Date,
    },
}

/// How much one read asks for.
#[derive(Clone, Copy)]
enum ReadSize {
    Listing,
    Search,
}

impl ReadSize {
    /// The most events returned.
    fn max_events(self) -> usize {
        match self {
            Self::Listing => MAX_EVENTS,
            Self::Search => MAX_SEARCH_EVENTS,
        }
    }

    /// What Google is asked for. A listing asks for one more than it returns,
    /// which shows that there are more. A search never reads past its limit.
    fn requested_events(self) -> usize {
        match self {
            Self::Listing => MAX_EVENTS + 1,
            Self::Search => MAX_SEARCH_EVENTS,
        }
    }

    fn max_response_bytes(self) -> usize {
        match self {
            Self::Listing => MAX_RESPONSE_BYTES,
            Self::Search => MAX_SEARCH_RESPONSE_BYTES,
        }
    }
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: Secret,
    /// Seconds.
    expires_in: u64,
}

/// The token endpoint's error body. Only the code is read.
#[derive(Deserialize)]
struct TokenRefusal {
    error: String,
}

#[derive(Deserialize)]
struct EventsReply {
    #[serde(default)]
    items: Vec<WireEvent>,
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct WireEvent {
    summary: Option<String>,
    location: Option<String>,
    #[serde(default)]
    start: WireTime,
    #[serde(default)]
    end: WireTime,
    #[serde(default)]
    attendees: Vec<WireAnswer>,
}

impl WireEvent {
    /// Whether Darren answered No to this invitation. Google still lists it.
    fn is_declined(&self) -> bool {
        self.attendees
            .iter()
            .any(|answer| answer.is_own && answer.status.as_deref() == Some("declined"))
    }
}

/// One answer to an invitation.
#[derive(Deserialize)]
struct WireAnswer {
    /// Whether it is the calendar's owner's.
    #[serde(default, rename = "self")]
    is_own: bool,
    #[serde(rename = "responseStatus")]
    status: Option<String>,
}

/// A `date` for a whole day, a `dateTime` with an offset otherwise.
#[derive(Default, Deserialize)]
struct WireTime {
    date: Option<String>,
    #[serde(rename = "dateTime")]
    date_time: Option<String>,
}

/// Holds the login and the current access token. Two reads at once may each
/// fetch a token, which is harmless.
pub(crate) struct GoogleCalendar {
    http: reqwest::Client,
    token_url: Url,
    events_url: Url,
    login: Login,
    access: Mutex<Option<AccessToken>>,
}

impl GoogleCalendar {
    /// Reads the login file. An error here concerns Calendar only, and the
    /// caller must not let it stop Jarvis.
    pub(crate) fn new(config: &CalendarConfig) -> Result<Self, CalendarError> {
        let constant = |url| Url::parse(url).expect("a constant URL parses");
        Self::with_endpoints(config, constant(TOKEN_URL), constant(EVENTS_URL), true)
    }

    /// Only `new` and the tests choose the addresses: no setting can.
    fn with_endpoints(
        config: &CalendarConfig,
        token_url: Url,
        events_url: Url,
        https_only: bool,
    ) -> Result<Self, CalendarError> {
        let login = read_login(&config.token_file)?;
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .https_only(https_only)
            .retry(reqwest::retry::never())
            .no_proxy()
            .redirect(Policy::none())
            .build()
            .map_err(CalendarError::HttpClient)?;
        Ok(Self {
            http,
            token_url,
            events_url,
            login,
            access: Mutex::new(None),
        })
    }

    /// The first events that overlap `from` to `to`, at most `MAX_EVENTS`,
    /// recurring ones expanded. The times are sent in whole seconds.
    pub(crate) async fn events(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<CalendarEvents, CalendarError> {
        self.read_events(from, to, ReadSize::Listing).await
    }

    /// As [`Self::events`], but up to `MAX_SEARCH_EVENTS`, to search their
    /// titles here or to fill a month. What is sent differs only in the limit
    /// (calendar P2).
    pub(crate) async fn events_to_search(
        &self,
        from: Timestamp,
        to: Timestamp,
    ) -> Result<CalendarEvents, CalendarError> {
        self.read_events(from, to, ReadSize::Search).await
    }

    async fn read_events(
        &self,
        from: Timestamp,
        to: Timestamp,
        size: ReadSize,
    ) -> Result<CalendarEvents, CalendarError> {
        let mut url = self.events_url.clone();
        url.query_pairs_mut()
            .append_pair("timeMin", &format!("{from:.0}"))
            .append_pair("timeMax", &format!("{to:.0}"))
            .append_pair("singleEvents", "true")
            .append_pair("orderBy", "startTime")
            .append_pair("maxResults", &size.requested_events().to_string())
            .append_pair("maxAttendees", "1")
            .append_pair("fields", EVENT_FIELDS);

        let token = match self.cached_token() {
            Some(token) => token,
            None => self.new_token().await?,
        };
        let mut response = self.read(&url, &token).await?;
        if response.status() == StatusCode::UNAUTHORIZED {
            let token = self.new_token().await?;
            response = self.read(&url, &token).await?;
            if response.status() == StatusCode::UNAUTHORIZED {
                return Err(CalendarError::Unauthorized);
            }
        }
        if !response.status().is_success() {
            return Err(CalendarError::Status(response.status()));
        }
        let body = bounded_body(response, size.max_response_bytes()).await?;
        listed(parsed(&body)?, size.max_events())
    }

    async fn read(&self, url: &Url, token: &Secret) -> Result<Response, CalendarError> {
        send(self.http.get(url.clone()).bearer_auth(&token.0)).await
    }

    fn cached_token(&self) -> Option<Secret> {
        let access = self.access.lock().ok()?;
        access
            .as_ref()
            .filter(|token| token.is_usable_at(Instant::now()))
            .map(|token| token.value.clone())
    }

    /// Exchanges the refresh token for an access token and keeps it.
    async fn new_token(&self) -> Result<Secret, CalendarError> {
        // `Url` does the form encoding; the body never goes into an address.
        let mut form = self.token_url.clone();
        form.query_pairs_mut()
            .clear()
            .append_pair("client_id", &self.login.client_id)
            .append_pair("client_secret", &self.login.client_secret.0)
            .append_pair("refresh_token", &self.login.refresh_token.0)
            .append_pair("grant_type", "refresh_token");
        let request = self
            .http
            .post(self.token_url.clone())
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form.query().unwrap_or_default().to_owned());

        let requested_at = Instant::now();
        let response = send(request).await?;
        let status = response.status();
        let body = bounded_body(response, MAX_RESPONSE_BYTES).await?;
        if !status.is_success() {
            let ended = serde_json::from_slice::<TokenRefusal>(&body)
                .is_ok_and(|refusal| LOGIN_ENDED.contains(&refusal.error.as_str()));
            return Err(if ended {
                CalendarError::LoginExpired
            } else {
                CalendarError::Status(status)
            });
        }
        let reply: TokenReply = parsed(&body)?;
        if let Ok(mut access) = self.access.lock() {
            *access = Some(AccessToken {
                value: reply.access_token.clone(),
                requested_at,
                usable_for: Duration::from_secs(reply.expires_in).saturating_sub(EXPIRY_MARGIN),
            });
        }
        Ok(reply.access_token)
    }
}

async fn send(request: RequestBuilder) -> Result<Response, CalendarError> {
    request.send().await.map_err(CalendarError::http)
}

/// Reads the body in chunks so a reply cannot be buffered without bound.
async fn bounded_body(mut response: Response, limit: usize) -> Result<Vec<u8>, CalendarError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(CalendarError::http)? {
        if body.len() + chunk.len() > limit {
            return Err(CalendarError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn parsed<T: DeserializeOwned>(body: &[u8]) -> Result<T, CalendarError> {
    serde_json::from_slice(body).map_err(|error| CalendarError::MalformedReply {
        line: error.line(),
        column: error.column(),
    })
}

/// Declined events are left out before anything is counted.
fn listed(mut reply: EventsReply, max_events: usize) -> Result<CalendarEvents, CalendarError> {
    reply.items.retain(|event| !event.is_declined());
    let has_more = reply.items.len() > max_events || reply.next_page_token.is_some();
    let events = reply
        .items
        .into_iter()
        .take(max_events)
        .map(|event| {
            Ok(CalendarEvent {
                title: shortened(event.summary),
                place: shortened(event.location),
                when: event_time(event.start, event.end)?,
            })
        })
        .collect::<Result<_, CalendarError>>()?;
    Ok(CalendarEvents { events, has_more })
}

fn event_time(start: WireTime, end: WireTime) -> Result<EventTime, CalendarError> {
    let unusable = |_| CalendarError::UnusableEvent;
    match (start, end) {
        (
            WireTime {
                date: None,
                date_time: Some(start),
            },
            WireTime {
                date: None,
                date_time: Some(end),
            },
        ) => Ok(EventTime::Timed {
            start: start.parse().map_err(unusable)?,
            end: end.parse().map_err(unusable)?,
        }),
        (
            WireTime {
                date: Some(start),
                date_time: None,
            },
            WireTime {
                date: Some(end),
                date_time: None,
            },
        ) => {
            let first: Date = start.parse().map_err(unusable)?;
            let after: Date = end.parse().map_err(unusable)?;
            // Google's end date is the day after the event.
            let last = after.yesterday().map_err(unusable)?.max(first);
            Ok(EventTime::WholeDays { first, last })
        }
        _ => Err(CalendarError::UnusableEvent),
    }
}

/// The permissions are checked on the open file, so it cannot be swapped
/// between that check and the read.
fn read_login(path: &Path) -> Result<Login, CalendarError> {
    // Asked before opening: opening a pipe would wait for a writer.
    let metadata = fs::metadata(path).map_err(CalendarError::LoginUnreadable)?;
    if !metadata.is_file() {
        return Err(CalendarError::LoginNotAFile);
    }
    let file = File::open(path).map_err(CalendarError::LoginUnreadable)?;
    let metadata = file.metadata().map_err(CalendarError::LoginUnreadable)?;
    if metadata.permissions().mode() & OTHER_USERS_MODE != 0 {
        return Err(CalendarError::LoginExposed);
    }

    let mut contents = Vec::new();
    // One byte past the limit shows that the file is over it. The cast is
    // lossless: the limit is a small constant.
    file.take(MAX_LOGIN_BYTES as u64 + 1)
        .read_to_end(&mut contents)
        .map_err(CalendarError::LoginUnreadable)?;
    if contents.len() > MAX_LOGIN_BYTES {
        return Err(CalendarError::LoginTooLarge);
    }
    let login: Login =
        serde_json::from_slice(&contents).map_err(|error| CalendarError::LoginMalformed {
            line: error.line(),
            column: error.column(),
        })?;
    if [
        &login.client_id,
        &login.client_secret.0,
        &login.refresh_token.0,
    ]
    .iter()
    .any(|value| value.is_empty())
    {
        return Err(CalendarError::LoginIncomplete);
    }
    Ok(login)
}

/// Trimmed and cut to `MAX_TEXT_BYTES`; blank text is no text.
fn shortened(text: Option<String>) -> Option<String> {
    let text = text?;
    let text = text.trim();
    let text = text[..text.floor_char_boundary(MAX_TEXT_BYTES)].trim_end();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
#[path = "../../tests/unit/clients/google_calendar_tests.rs"]
mod tests;
