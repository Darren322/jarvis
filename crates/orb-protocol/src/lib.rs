//! The messages Jarvis and the screen UI (`ui/`) exchange over their WebSocket.
//!
//! One JSON object per message. Jarvis sends [`ToOrb`]; the UI sends [`FromOrb`].
//! This crate knows nothing about Jarvis or about drawing: each side maps its own
//! types to these.

use std::num::NonZeroU32;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thiserror::Error;

/// The longest line Jarvis reads from the orb (a [`FromOrb`]), in bytes, not
/// counting the newline. It is also the WebSocket's read limit.
///
/// Every `FromOrb` is far shorter. The value is the size of the widest
/// [`ToOrb::Stats`] as it was before it told of the backup: the widest message
/// before built Panels, kept so the transport's read limit did not change. It
/// is a `Stats` with no `backup` and no `disk`: `u64::MAX` for both RAM fields and
/// both storage fields, both services down, and the widest `f32` text for CPU
/// and temperature. `serde_json` prints the shortest text that reads back as the
/// same `f32`: at most 9 significant digits, written without an exponent from
/// `1e-5` up to `1e16`. That makes the widest CPU text `0.00000123456789` (16
/// bytes, CPU is 0 to 100) and the widest temperature `-1234567890000000.0` (19
/// bytes). A test builds that line and checks it equals this constant. The limit
/// also bounds how much a reader buffers from a peer that never sends a newline.
pub const MAX_LINE_BYTES: usize = 274;

/// The most characters in a built Panel's title (jarvis-ui 12, G4).
pub const MAX_PANEL_TITLE_CHARS: usize = 40;
/// The fewest parts a built Panel has.
pub const MIN_PANEL_PARTS: usize = 1;
/// The most parts a built Panel has (G4; P5's 8 became 4).
pub const MAX_PANEL_PARTS: usize = 4;
/// The fewest items in a list part.
pub const MIN_LIST_ITEMS: usize = 1;
/// The most items in a list part.
pub const MAX_LIST_ITEMS: usize = 8;
/// The most characters in a card's title or text, a list's title, or one list item.
pub const MAX_PART_TEXT_CHARS: usize = 120;

/// The most bytes `serde_json` writes for one character inside a string: a
/// control character such as U+0001 becomes `\u0001`. Any other character takes
/// at most 4 (UTF-8 is never escaped).
const MAX_ESCAPED_CHAR_BYTES: usize = 6;

/// The bytes of a JSON string of at most `chars` characters, quotes included.
const fn widest_string(chars: usize) -> usize {
    2 + chars * MAX_ESCAPED_CHAR_BYTES
}

/// The widest part: a list of the most items, every text at its limit. A card
/// holds two texts and a gauge none, so a list is always wider.
const WIDEST_PART_BYTES: usize = r#"{"kind":"list","title":"#.len()
    + widest_string(MAX_PART_TEXT_CHARS)
    + r#","items":["#.len()
    + MAX_LIST_ITEMS * widest_string(MAX_PART_TEXT_CHARS)
    + (MAX_LIST_ITEMS - 1)
    + "]}".len();

/// The most characters in a timer's label (timers 05). Labels are short spoken
/// names ("Time to sleep" is 13); 60 fits a strip row on the screen and keeps the
/// widest `timers` line (5 timers, every character escaped to six bytes, about
/// 2.3 KB, 2,283 bytes) far under [`MAX_TO_ORB_LINE_BYTES`].
pub const MAX_TIMER_LABEL_CHARS: usize = 60;
/// The most timers a `timers` message lists (timers D3, pending ones included).
pub const MAX_TIMERS: usize = 5;
/// The most characters in when the last copy was made (observability 03).
pub const MAX_BACKUP_LAST_CHARS: usize = 40;
/// The most copies of one thing that are counted: as many as are kept.
pub const MAX_BACKUP_COPIES: u8 = 30;

/// The widest timer: the largest id and `ends_at_ms` (`u64::MAX`, 20 digits), a
/// label of the most characters at six bytes each, and the longest state
/// (`"pending"` and `"running"`, 9 bytes with quotes).
const WIDEST_TIMER_BYTES: usize = r#"{"id":"#.len()
    + u64::MAX.ilog10() as usize
    + 1
    + r#","label":"#.len()
    + widest_string(MAX_TIMER_LABEL_CHARS)
    + r#","ends_at_ms":"#.len()
    + u64::MAX.ilog10() as usize
    + 1
    + r#","state":"pending"}"#.len();

/// The widest [`ToOrb::Timers`]: the most timers, each the widest timer.
const WIDEST_TIMERS_BYTES: usize = r#"{"type":"timers","timers":["#.len()
    + MAX_TIMERS * WIDEST_TIMER_BYTES
    + (MAX_TIMERS - 1)
    + "]}".len();

/// The most characters in a calendar Panel's title (calendar 04).
pub const MAX_CALENDAR_TITLE_CHARS: usize = 40;
/// The fewest days a calendar Panel has.
pub const MIN_CALENDAR_DAYS: usize = 1;
/// The most days a calendar Panel has.
pub const MAX_CALENDAR_DAYS: usize = 8;
/// The most events a calendar Panel shown as a list has, over all its days.
pub const MAX_CALENDAR_EVENTS: usize = 8;
/// The most events a calendar Panel shown as a ring has, over all its days. An
/// event over several days counts once on each (calendar 07).
pub const MAX_RING_EVENTS: usize = 16;
/// The most characters in a day's label or in an event's time.
pub const MAX_CALENDAR_LABEL_CHARS: usize = 40;
/// The most characters in an event's title or in its place.
pub const MAX_CALENDAR_TEXT_CHARS: usize = 120;

/// The widest event of a calendar Panel: every text at its limit.
const WIDEST_CALENDAR_EVENT_BYTES: usize = r#"{"time":"#.len()
    + widest_string(MAX_CALENDAR_LABEL_CHARS)
    + r#","title":"#.len()
    + widest_string(MAX_CALENDAR_TEXT_CHARS)
    + r#","place":"#.len()
    + widest_string(MAX_CALENDAR_TEXT_CHARS)
    + r#","next":false}"#.len();

/// The bytes of the widest [`ToOrb::ShowCalendar`]: a ring with the most days
/// and the most events, all of them on one day, which puts the most commas
/// between events.
const WIDEST_CALENDAR_LINE_BYTES: usize = r#"{"type":"show_calendar","view":"ring","title":"#.len()
    + widest_string(MAX_CALENDAR_TITLE_CHARS)
    + r#","days":["#.len()
    + MAX_CALENDAR_DAYS
        * (r#"{"label":"#.len()
            + widest_string(MAX_CALENDAR_LABEL_CHARS)
            + r#","events":[]}"#.len())
    + (MAX_CALENDAR_DAYS - 1)
    + MAX_RING_EVENTS * WIDEST_CALENDAR_EVENT_BYTES
    + (MAX_RING_EVENTS - 1)
    + r#"],"has_more":false}"#.len();

/// The first year a [`CalendarMonth`] can name.
pub const MIN_MONTH_YEAR: u16 = 1970;
/// The last year a [`CalendarMonth`] can name.
pub const MAX_MONTH_YEAR: u16 = 9999;
/// The fewest days a month Panel has (calendar 08).
pub const MIN_MONTH_DAYS: usize = 28;
/// The most days a month Panel has.
pub const MAX_MONTH_DAYS: usize = 31;
/// The most empty places before the 1st, when a week begins on Monday.
pub const MAX_MONTH_BLANKS: u8 = 6;
/// The most events one day of a month is sent.
pub const MAX_MONTH_DAY_EVENTS: usize = 8;
/// The most characters in why a month could not be shown.
pub const MAX_CALENDAR_REASON_CHARS: usize = 120;

/// The widest event of a month: an event of the calendar Panel without a place.
const WIDEST_MONTH_EVENT_BYTES: usize = r#"{"time":"#.len()
    + widest_string(MAX_CALENDAR_LABEL_CHARS)
    + r#","title":"#.len()
    + widest_string(MAX_CALENDAR_TEXT_CHARS)
    + r#","next":false}"#.len();

/// The widest day of a month: the widest total and the most events.
const WIDEST_MONTH_DAY_BYTES: usize = r#"{"label":"#.len()
    + widest_string(MAX_CALENDAR_LABEL_CHARS)
    + r#","today":false,"total":"#.len()
    + u32::MAX.ilog10() as usize
    + 1
    + r#","events":["#.len()
    + MAX_MONTH_DAY_EVENTS * WIDEST_MONTH_EVENT_BYTES
    + (MAX_MONTH_DAY_EVENTS - 1)
    + "]}".len();

/// The bytes of the widest [`ToOrb::ShowMonth`]: the most days, each the widest.
const WIDEST_MONTH_LINE_BYTES: usize = r#"{"type":"show_month","month":"YYYY-MM","title":"#.len()
    + widest_string(MAX_CALENDAR_TITLE_CHARS)
    + r#","previous":"YYYY-MM","next":"YYYY-MM","blanks":6,"known_days":31,"days":["#.len()
    + MAX_MONTH_DAYS * WIDEST_MONTH_DAY_BYTES
    + (MAX_MONTH_DAYS - 1)
    + "]}".len();

/// The most cards one column of the board is sent (work-board 01), "done" apart.
pub const MAX_BOARD_CARDS: usize = 12;
/// The most cards the board's "done" column is sent (work-board 03).
pub const MAX_BOARD_DONE_CARDS: usize = 100;
/// The most characters in a card's id, which are all ASCII.
pub const MAX_BOARD_CARD_ID_CHARS: usize = 120;
/// The most characters in why a change to the board was refused.
pub const MAX_BOARD_REASON_CHARS: usize = 120;
/// The most checks a card of the board is sent.
pub const MAX_BOARD_CHECKS: usize = 12;
/// The most characters in the board's day, "Files of 29 December".
pub const MAX_BOARD_AS_OF_CHARS: usize = 40;
/// The most characters in a card's area.
pub const MAX_BOARD_AREA_CHARS: usize = 40;
/// The most characters in a card's title.
pub const MAX_BOARD_TITLE_CHARS: usize = 90;
/// The most characters in a card's note.
pub const MAX_BOARD_NOTE_CHARS: usize = 160;
/// The most characters in a card's goal.
pub const MAX_BOARD_GOAL_CHARS: usize = 400;
/// The most characters in one check of a card.
pub const MAX_BOARD_CHECK_CHARS: usize = 160;

/// The digits of the widest count in a board message.
const WIDEST_COUNT_BYTES: usize = u32::MAX.ilog10() as usize + 1;

/// The widest check of a card: `false` is one byte longer than `true`.
const WIDEST_BOARD_CHECK_BYTES: usize = r#"{"number":"#.len()
    + WIDEST_COUNT_BYTES
    + r#","text":"#.len()
    + widest_string(MAX_BOARD_CHECK_CHARS)
    + r#","met":false}"#.len();

/// The widest card: every text at its limit, both optional ones present, and the
/// most checks.
/// An id's characters are never escaped, so each is one byte.
const WIDEST_BOARD_CARD_BYTES: usize = r#"{"id":""#.len()
    + MAX_BOARD_CARD_ID_CHARS
    + r#"","area":"#.len()
    + widest_string(MAX_BOARD_AREA_CHARS)
    + r#","title":"#.len()
    + widest_string(MAX_BOARD_TITLE_CHARS)
    + r#","note":"#.len()
    + widest_string(MAX_BOARD_NOTE_CHARS)
    + r#","goal":"#.len()
    + widest_string(MAX_BOARD_GOAL_CHARS)
    + r#","checks":["#.len()
    + MAX_BOARD_CHECKS * WIDEST_BOARD_CHECK_BYTES
    + (MAX_BOARD_CHECKS - 1)
    + r#"],"met":"#.len()
    + WIDEST_COUNT_BYTES
    + r#","total":"#.len()
    + WIDEST_COUNT_BYTES
    + "}".len();

const fn widest_column(cards: usize) -> usize {
    r#"{"total":"#.len()
        + WIDEST_COUNT_BYTES
        + r#","cards":["#.len()
        + cards * WIDEST_BOARD_CARD_BYTES
        + (cards - 1)
        + "]}".len()
}

/// The bytes of the widest [`ToOrb::ShowBoard`]: every column full of the widest
/// card. About 2 MB; a real board is a small part of that.
const WIDEST_BOARD_LINE_BYTES: usize = r#"{"type":"show_board","as_of":"#.len()
    + widest_string(MAX_BOARD_AS_OF_CHARS)
    + r#","todo":"#.len()
    + widest_column(MAX_BOARD_CARDS)
    + r#","doing":"#.len()
    + widest_column(MAX_BOARD_CARDS)
    + r#","waiting":"#.len()
    + widest_column(MAX_BOARD_CARDS)
    + r#","done":"#.len()
    + widest_column(MAX_BOARD_DONE_CARDS)
    + r#","bin":"#.len()
    + widest_column(MAX_BOARD_CARDS)
    + "}".len();

/// The most answers the activity page lists (observability 02).
pub const MAX_ACTIVITY_ANSWERS: usize = 20;
/// The most steps of one answer.
pub const MAX_ACTIVITY_STEPS: usize = 6;
/// The most files of one code question that are named; the rest are counted.
pub const MAX_ACTIVITY_FILES: usize = 12;
/// The most characters of what was asked.
pub const MAX_ACTIVITY_ASKED_CHARS: usize = 500;
/// The most characters of what was replied.
pub const MAX_ACTIVITY_REPLIED_CHARS: usize = 1_000;
/// The most characters in an answer's day or time, a tool's name or a model's.
pub const MAX_ACTIVITY_LABEL_CHARS: usize = 40;
/// The most characters in the path of a file.
pub const MAX_ACTIVITY_FILE_CHARS: usize = 120;

/// The most facts the Memory page lists (memory-quality 11). The facts list's
/// byte cap allows fewer.
pub const MAX_MEMORY_FACTS: usize = 400;
/// The most characters of a fact on the Memory page.
pub const MAX_MEMORY_FACT_CHARS: usize = 200;
/// The most characters in the day of a fact.
pub const MAX_MEMORY_DAY_CHARS: usize = 40;
/// The most characters of why a change to the facts was not made.
pub const MAX_MEMORY_REASON_CHARS: usize = 120;

/// The most alerts the Alerts page lists (speaks-first 07).
pub const MAX_ALERTS: usize = 50;
/// The most characters of an alert's text.
pub const MAX_ALERT_TEXT_CHARS: usize = 200;
/// The most characters in an alert's day or time.
pub const MAX_ALERT_WHEN_CHARS: usize = 40;
/// The most alerts the screen is told are not seen; more are counted as this.
pub const MAX_ALERTS_UNSEEN: u8 = 99;

/// The most conversations the conversations page lists (sessions 02).
pub const MAX_CONVERSATIONS: usize = 50;
/// The most exchanges of the conversation that is opened on it.
pub const MAX_CONVERSATION_EXCHANGES: usize = 30;
/// The most characters in a conversation's title.
pub const MAX_CONVERSATION_TITLE_CHARS: usize = 120;
/// The most characters in a conversation's day or time.
pub const MAX_CONVERSATION_WHEN_CHARS: usize = 40;
/// The most characters of what was asked in an exchange.
pub const MAX_EXCHANGE_ASKED_CHARS: usize = 1_000;
/// The most characters of what was replied in an exchange: about as long as the
/// model at home can answer.
pub const MAX_EXCHANGE_REPLIED_CHARS: usize = 4_000;
/// The most characters of why a conversation could not be opened.
pub const MAX_CONVERSATION_REASON_CHARS: usize = 120;

/// The fewest results a search Panel shows (web-search 04).
pub const MIN_SEARCH_RESULTS: usize = 1;
/// The most results a search Panel shows.
pub const MAX_SEARCH_RESULTS: usize = 8;
/// The most characters in a result's title.
pub const MAX_SEARCH_TITLE_CHARS: usize = 120;
/// The most characters in the site a result is on.
pub const MAX_SEARCH_SITE_CHARS: usize = 40;
/// The most characters in a result's text, which its opened card shows.
pub const MAX_SEARCH_TEXT_CHARS: usize = 300;

/// The digits of the widest time, token count or id.
const WIDEST_AMOUNT_BYTES: usize = u64::MAX.ilog10() as usize + 1;

/// The widest step: a tool with the longest name and outcome.
const WIDEST_ACTIVITY_STEP_BYTES: usize = r#"{"kind":"tool","name":"#.len()
    + widest_string(MAX_ACTIVITY_LABEL_CHARS)
    + r#","ms":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","outcome":"not_finished"}"#.len();

/// The widest record of what a code question sent.
const WIDEST_ACTIVITY_CODE_BYTES: usize = r#"{"model":"#.len()
    + widest_string(MAX_ACTIVITY_LABEL_CHARS)
    + r#","requests":"#.len()
    + WIDEST_COUNT_BYTES
    + r#","input_tokens":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","output_tokens":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","files":["#.len()
    + MAX_ACTIVITY_FILES * widest_string(MAX_ACTIVITY_FILE_CHARS)
    + (MAX_ACTIVITY_FILES - 1)
    + r#"],"more_files":"#.len()
    + WIDEST_COUNT_BYTES
    + "}".len();

/// The widest answer: a code question, which alone carries what was sent.
const WIDEST_ACTIVITY_ANSWER_BYTES: usize = r#"{"id":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","day":"#.len()
    + widest_string(MAX_ACTIVITY_LABEL_CHARS)
    + r#","time":"#.len()
    + widest_string(MAX_ACTIVITY_LABEL_CHARS)
    + r#","kind":"code","outcome":"answered","asked":"#.len()
    + widest_string(MAX_ACTIVITY_ASKED_CHARS)
    + r#","replied":"#.len()
    + widest_string(MAX_ACTIVITY_REPLIED_CHARS)
    + r#","total_ms":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","first_sound_ms":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","steps":["#.len()
    + MAX_ACTIVITY_STEPS * WIDEST_ACTIVITY_STEP_BYTES
    + (MAX_ACTIVITY_STEPS - 1)
    + r#"],"code":"#.len()
    + WIDEST_ACTIVITY_CODE_BYTES
    + "}".len();

/// The bytes of the widest [`ToOrb::ShowActivity`].
const WIDEST_ACTIVITY_LINE_BYTES: usize = r#"{"type":"show_activity","today":{"answers":"#.len()
    + WIDEST_COUNT_BYTES
    + r#","failed":"#.len()
    + WIDEST_COUNT_BYTES
    + r#","average_ms":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#"},"answers":["#.len()
    + MAX_ACTIVITY_ANSWERS * WIDEST_ACTIVITY_ANSWER_BYTES
    + (MAX_ACTIVITY_ANSWERS - 1)
    + "]}".len();

/// The widest fact of the Memory page.
const WIDEST_MEMORY_FACT_BYTES: usize = r#"{"id":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","text":"#.len()
    + widest_string(MAX_MEMORY_FACT_CHARS)
    + r#","origin":"noted","day":"#.len()
    + widest_string(MAX_MEMORY_DAY_CHARS)
    + "}".len();

/// The bytes of the widest [`ToOrb::ShowMemory`].
const WIDEST_MEMORY_LINE_BYTES: usize = r#"{"type":"show_memory","facts":["#.len()
    + MAX_MEMORY_FACTS * WIDEST_MEMORY_FACT_BYTES
    + (MAX_MEMORY_FACTS - 1)
    + r#"],"removed":{"id":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","text":"#.len()
    + widest_string(MAX_MEMORY_FACT_CHARS)
    + "}}".len();

/// The widest alert.
const WIDEST_ALERT_BYTES: usize = r#"{"kind":"summary","text":"#.len()
    + widest_string(MAX_ALERT_TEXT_CHARS)
    + r#","day":"#.len()
    + widest_string(MAX_ALERT_WHEN_CHARS)
    + r#","time":"#.len()
    + widest_string(MAX_ALERT_WHEN_CHARS)
    + r#","new":false}"#.len();

/// The bytes of the widest [`ToOrb::ShowAlerts`].
const WIDEST_ALERTS_LINE_BYTES: usize = r#"{"type":"show_alerts","alerts":["#.len()
    + MAX_ALERTS * WIDEST_ALERT_BYTES
    + (MAX_ALERTS - 1)
    + r#"],"has_more":false}"#.len();

/// The widest conversation of the list.
const WIDEST_CONVERSATION_BYTES: usize = r#"{"id":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","title":"#.len()
    + widest_string(MAX_CONVERSATION_TITLE_CHARS)
    + r#","day":"#.len()
    + widest_string(MAX_CONVERSATION_WHEN_CHARS)
    + r#","time":"#.len()
    + widest_string(MAX_CONVERSATION_WHEN_CHARS)
    + r#","present":false}"#.len();

/// The bytes of the widest [`ToOrb::ShowConversations`].
const WIDEST_CONVERSATIONS_LINE_BYTES: usize = r#"{"type":"show_conversations","conversations":["#
    .len()
    + MAX_CONVERSATIONS * WIDEST_CONVERSATION_BYTES
    + (MAX_CONVERSATIONS - 1)
    + r#"],"total":"#.len()
    + WIDEST_COUNT_BYTES
    // One that was removed is always wider than the count of all of them.
    + r#","removed":{"kind":"one","id":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","title":"#.len()
    + widest_string(MAX_CONVERSATION_TITLE_CHARS)
    + "}}".len();

/// The widest exchange.
const WIDEST_EXCHANGE_BYTES: usize = r#"{"asked":"#.len()
    + widest_string(MAX_EXCHANGE_ASKED_CHARS)
    + r#","replied":"#.len()
    + widest_string(MAX_EXCHANGE_REPLIED_CHARS)
    + "}".len();

/// The bytes of the widest [`ToOrb::ShowConversation`].
const WIDEST_CONVERSATION_LINE_BYTES: usize = r#"{"type":"show_conversation","id":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","exchanges":["#.len()
    + MAX_CONVERSATION_EXCHANGES * WIDEST_EXCHANGE_BYTES
    + (MAX_CONVERSATION_EXCHANGES - 1)
    + r#"],"has_more":false}"#.len();

/// The widest search result.
const WIDEST_SEARCH_RESULT_BYTES: usize = r#"{"title":"#.len()
    + widest_string(MAX_SEARCH_TITLE_CHARS)
    + r#","site":"#.len()
    + widest_string(MAX_SEARCH_SITE_CHARS)
    + r#","text":"#.len()
    + widest_string(MAX_SEARCH_TEXT_CHARS)
    + r#","picture":false}"#.len();

/// The bytes of the widest [`ToOrb::ShowSearch`].
const WIDEST_SEARCH_LINE_BYTES: usize = r#"{"type":"show_search","id":"#.len()
    + WIDEST_AMOUNT_BYTES
    + r#","results":["#.len()
    + MAX_SEARCH_RESULTS * WIDEST_SEARCH_RESULT_BYTES
    + (MAX_SEARCH_RESULTS - 1)
    + "]}".len();

/// The bytes of the widest [`ToOrb::ShowBuiltPanel`] the limits allow: the most
/// parts, each the widest part, and every character escaped to six bytes.
const WIDEST_BUILT_PANEL_LINE_BYTES: usize = r#"{"type":"show_built_panel","title":"#.len()
    + widest_string(MAX_PANEL_TITLE_CHARS)
    + r#","parts":["#.len()
    + MAX_PANEL_PARTS * WIDEST_PART_BYTES
    + (MAX_PANEL_PARTS - 1)
    + "]}".len();

/// The longest line Jarvis sends the orb (a [`ToOrb`]), in bytes, not counting
/// the newline: the widest of the widest [`ToOrb::ShowBoard`],
/// [`ToOrb::ShowBuiltPanel`], [`ToOrb::ShowCalendar`], [`ToOrb::ShowMonth`],
/// [`ToOrb::ShowActivity`], [`ToOrb::ShowMemory`], [`ToOrb::ShowAlerts`],
/// [`ToOrb::ShowConversations`], [`ToOrb::ShowConversation`],
/// [`ToOrb::ShowSearch`] and [`ToOrb::Timers`] the limits allow. A bound by construction; tests build the widest line and check
/// it equals this.
pub const MAX_TO_ORB_LINE_BYTES: usize = wider(
    WIDEST_BOARD_LINE_BYTES,
    wider(
        WIDEST_BUILT_PANEL_LINE_BYTES,
        wider(
            WIDEST_MONTH_LINE_BYTES,
            wider(
                WIDEST_CALENDAR_LINE_BYTES,
                wider(
                    WIDEST_ACTIVITY_LINE_BYTES,
                    wider(
                        WIDEST_MEMORY_LINE_BYTES,
                        wider(
                            WIDEST_ALERTS_LINE_BYTES,
                            wider(
                                wider(
                                    WIDEST_CONVERSATIONS_LINE_BYTES,
                                    WIDEST_CONVERSATION_LINE_BYTES,
                                ),
                                wider(WIDEST_SEARCH_LINE_BYTES, WIDEST_TIMERS_BYTES),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    ),
);

/// `usize::max`, which is not a `const fn`.
const fn wider(a: usize, b: usize) -> usize {
    if a > b { a } else { b }
}

/// What Jarvis is doing, as the orb shows it. On the wire: `"idle"`,
/// `"listening"`, `"transcribing"`, `"thinking"`, `"speaking"`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OrbState {
    Idle,
    Listening,
    Transcribing,
    Thinking,
    Speaking,
}

/// Whose loudness a level is. On the wire: `"speech"` (Jarvis's voice being
/// played) or `"mic"` (the microphone while listening).
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LevelSource {
    Speech,
    Mic,
}

/// A loudness from 0.0 to 1.0 inclusive, valid by construction.
///
/// A sender with a raw measurement uses [`Level::clamped`]. Decoding is strict:
/// a level outside the range (or a JSON `null`, which is how a NaN would arrive)
/// makes the whole message invalid, so the orb never draws from a bad value.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct Level(f32);

/// A level outside 0.0 to 1.0, or not a number.
#[derive(Clone, Copy, Debug, Error, PartialEq)]
#[error("level {0} is outside 0 to 1")]
pub struct LevelOutOfRange(pub f32);

impl Level {
    pub const SILENT: Self = Self(0.0);

    /// Accepts 0.0 to 1.0 inclusive and rejects everything else, including NaN.
    pub fn new(value: f32) -> Result<Self, LevelOutOfRange> {
        if (0.0..=1.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(LevelOutOfRange(value))
        }
    }

    /// Pulls a raw measurement into range: below 0 becomes 0, above 1 becomes 1,
    /// and NaN becomes 0.
    pub fn clamped(value: f32) -> Self {
        if value.is_nan() {
            Self::SILENT
        } else {
            Self(value.clamp(0.0, 1.0))
        }
    }

    pub fn value(self) -> f32 {
        self.0
    }
}

impl TryFrom<f32> for Level {
    type Error = LevelOutOfRange;

    fn try_from(value: f32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Level> for f32 {
    fn from(level: Level) -> Self {
        level.0
    }
}

/// A CPU load from 0.0 to 100.0 inclusive, valid by construction like [`Level`].
///
/// A sender with a raw measurement uses [`CpuPercent::clamped`]. Decoding is
/// strict: a value outside the range, or a JSON `null`, makes the message invalid.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct CpuPercent(f32);

/// A CPU percent outside 0 to 100, or not a number.
#[derive(Clone, Copy, Debug, Error, PartialEq)]
#[error("cpu percent {0} is outside 0 to 100")]
pub struct CpuPercentOutOfRange(pub f32);

impl CpuPercent {
    /// Accepts 0.0 to 100.0 inclusive and rejects everything else, including NaN.
    pub fn new(value: f32) -> Result<Self, CpuPercentOutOfRange> {
        if (0.0..=100.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(CpuPercentOutOfRange(value))
        }
    }

    /// Pulls a raw measurement into range; NaN becomes 0.
    pub fn clamped(value: f32) -> Self {
        if value.is_nan() {
            Self(0.0)
        } else {
            Self(value.clamp(0.0, 100.0))
        }
    }

    pub fn value(self) -> f32 {
        self.0
    }
}

impl TryFrom<f32> for CpuPercent {
    type Error = CpuPercentOutOfRange;

    fn try_from(value: f32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<CpuPercent> for f32 {
    fn from(cpu: CpuPercent) -> Self {
        cpu.0
    }
}

/// A panel the orb can show. On the wire: `"stats"`, `"camera"`, `"built"`,
/// `"calendar"`, `"board"`, `"activity"`, `"memory"`, `"alerts"`,
/// `"conversations"` or `"search"`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelName {
    Stats,
    /// The camera's live picture. Its frames do not travel in these messages:
    /// the UI fetches them from Jarvis's `/camera` route while this panel shows.
    Camera,
    /// A Panel the model built from the Catalog ([`BuiltPanel`]). It opens with
    /// [`ToOrb::ShowBuiltPanel`], which carries its parts, never by name: no
    /// message or tool argument reads `"built"` as a panel to show.
    #[serde(skip_deserializing)]
    Built,
    /// Calendar events. It opens with [`ToOrb::ShowCalendar`] ([`CalendarPanel`])
    /// or [`ToOrb::ShowMonth`] ([`MonthPanel`]), which carry them, and like
    /// `Built` never by name.
    #[serde(skip_deserializing)]
    Calendar,
    /// The work board ([`BoardPanel`]). It opens with [`ToOrb::ShowBoard`],
    /// which carries its cards, and like `Built` never by name.
    #[serde(skip_deserializing)]
    Board,
    /// The latest answers ([`ActivityPanel`]). It opens with
    /// [`ToOrb::ShowActivity`], which carries them, and like `Built` never by
    /// name.
    #[serde(skip_deserializing)]
    Activity,
    /// The facts Jarvis holds about Darren ([`MemoryPanel`]). It opens with
    /// [`ToOrb::ShowMemory`], which carries them, and like `Built` never by
    /// name.
    #[serde(skip_deserializing)]
    Memory,
    /// What Jarvis told Darren by himself ([`AlertsPanel`]). It opens with
    /// [`ToOrb::ShowAlerts`], which carries them, and like `Built` never by
    /// name.
    #[serde(skip_deserializing)]
    Alerts,
    /// The past conversations ([`ConversationsPanel`]). It opens with
    /// [`ToOrb::ShowConversations`], which carries them, and like `Built` never
    /// by name.
    #[serde(skip_deserializing)]
    Conversations,
    /// What a web search found ([`SearchPanel`]). It opens with
    /// [`ToOrb::ShowSearch`], which carries the results, and like `Built` never
    /// by name.
    #[serde(skip_deserializing)]
    Search,
}

/// A live figure a gauge shows. Jarvis fills in its value from the same
/// [`ToOrb::Stats`] the Dashboard reads; the model only names it. On the wire:
/// `"cpu"`, `"temperature"`, `"ram"`, `"storage"`, `"llama"`, `"bge"`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GaugeSource {
    Cpu,
    Temperature,
    Ram,
    Storage,
    /// Whether the language server on the 16 GB Pi is up.
    Llama,
    /// Whether the embedding server on the 16 GB Pi is up.
    Bge,
}

/// One part of a built Panel: the Catalog (jarvis-ui 12, G3). Text comes from
/// the model and is shown as text, never as markup. On the wire:
///
/// ```text
/// {"kind":"card","title":"Reminder","text":"Water the plants"}
/// {"kind":"list","title":"Shopping","items":["milk","eggs"]}
/// {"kind":"gauge","source":"cpu"}
/// ```
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PanelPart {
    Card { title: String, text: String },
    List { title: String, items: Vec<String> },
    Gauge { source: GaugeSource },
}

/// A Panel the model built, within every limit by construction. Decoding checks
/// the limits too, so a line over them is invalid.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedBuiltPanel")]
pub struct BuiltPanel {
    title: String,
    parts: Vec<PanelPart>,
}

/// A built Panel as it arrives, before its limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedBuiltPanel {
    title: String,
    parts: Vec<PanelPart>,
}

/// The first limit a built Panel breaks. Part and item numbers count from 1.
/// The message is what the model is told, so it names the limit.
#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum BuiltPanelError {
    #[error("a panel title has at most {MAX_PANEL_TITLE_CHARS} characters, not {chars}")]
    TitleTooLong { chars: usize },
    #[error("a panel has at least {MIN_PANEL_PARTS} part")]
    NoParts,
    #[error("a panel has at most {MAX_PANEL_PARTS} parts, not {parts}")]
    TooManyParts { parts: usize },
    #[error("part {part}: a card title has at most {MAX_PART_TEXT_CHARS} characters, not {chars}")]
    CardTitleTooLong { part: usize, chars: usize },
    #[error("part {part}: a card text has at most {MAX_PART_TEXT_CHARS} characters, not {chars}")]
    CardTextTooLong { part: usize, chars: usize },
    #[error("part {part}: a list title has at most {MAX_PART_TEXT_CHARS} characters, not {chars}")]
    ListTitleTooLong { part: usize, chars: usize },
    #[error("part {part}: a list has at least {MIN_LIST_ITEMS} item")]
    EmptyList { part: usize },
    #[error("part {part}: a list has at most {MAX_LIST_ITEMS} items, not {items}")]
    TooManyItems { part: usize, items: usize },
    #[error(
        "part {part}, item {item}: a list item has at most {MAX_PART_TEXT_CHARS} characters, not {chars}"
    )]
    ListItemTooLong {
        part: usize,
        item: usize,
        chars: usize,
    },
}

/// `Some(chars)` when `text` has more than `limit` characters (Unicode scalar
/// values, not bytes).
fn over_limit(text: &str, limit: usize) -> Option<usize> {
    let chars = text.chars().count();
    (chars > limit).then_some(chars)
}

/// Checks one part, numbered `part` from 1.
fn check_part(part: usize, content: &PanelPart) -> Result<(), BuiltPanelError> {
    match content {
        PanelPart::Card { title, text } => {
            if let Some(chars) = over_limit(title, MAX_PART_TEXT_CHARS) {
                return Err(BuiltPanelError::CardTitleTooLong { part, chars });
            }
            if let Some(chars) = over_limit(text, MAX_PART_TEXT_CHARS) {
                return Err(BuiltPanelError::CardTextTooLong { part, chars });
            }
        }
        PanelPart::List { title, items } => {
            if let Some(chars) = over_limit(title, MAX_PART_TEXT_CHARS) {
                return Err(BuiltPanelError::ListTitleTooLong { part, chars });
            }
            if items.len() < MIN_LIST_ITEMS {
                return Err(BuiltPanelError::EmptyList { part });
            }
            if items.len() > MAX_LIST_ITEMS {
                return Err(BuiltPanelError::TooManyItems {
                    part,
                    items: items.len(),
                });
            }
            for (index, item) in items.iter().enumerate() {
                if let Some(chars) = over_limit(item, MAX_PART_TEXT_CHARS) {
                    return Err(BuiltPanelError::ListItemTooLong {
                        part,
                        item: index + 1,
                        chars,
                    });
                }
            }
        }
        PanelPart::Gauge { .. } => {}
    }
    Ok(())
}

impl BuiltPanel {
    /// Checks every limit (G4), title first and then each part in order, and
    /// returns the first one broken.
    pub fn new(title: String, parts: Vec<PanelPart>) -> Result<Self, BuiltPanelError> {
        if let Some(chars) = over_limit(&title, MAX_PANEL_TITLE_CHARS) {
            return Err(BuiltPanelError::TitleTooLong { chars });
        }
        if parts.len() < MIN_PANEL_PARTS {
            return Err(BuiltPanelError::NoParts);
        }
        if parts.len() > MAX_PANEL_PARTS {
            return Err(BuiltPanelError::TooManyParts { parts: parts.len() });
        }
        for (index, part) in parts.iter().enumerate() {
            check_part(index + 1, part)?;
        }
        Ok(Self { title, parts })
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn parts(&self) -> &[PanelPart] {
        &self.parts
    }
}

impl TryFrom<UncheckedBuiltPanel> for BuiltPanel {
    type Error = BuiltPanelError;

    fn try_from(unchecked: UncheckedBuiltPanel) -> Result<Self, Self::Error> {
        Self::new(unchecked.title, unchecked.parts)
    }
}

/// One event of a calendar Panel. Jarvis words the time. The title and the place
/// come from the calendar, so a stranger may have written them: they are shown
/// as text, never as markup. On the wire, with `place` omitted when there is none:
///
/// ```text
/// {"time":"2:00 PM to 3:00 PM","title":"Dentist","place":"Gurney Plaza","next":true}
/// ```
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarEvent {
    pub time: String,
    pub title: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_text"
    )]
    pub place: Option<String>,
    /// Whether this is the event that comes next.
    pub next: bool,
}

/// How a calendar Panel is drawn. Jarvis decides; the UI never guesses. On the
/// wire: `"list"` or `"ring"`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CalendarView {
    /// The events under their days.
    List,
    /// Every day of a range on a ring that turns under a finger (calendar 07).
    Ring,
}

impl CalendarView {
    /// The most events the view holds, over all its days.
    pub const fn max_events(self) -> usize {
        match self {
            Self::List => MAX_CALENDAR_EVENTS,
            Self::Ring => MAX_RING_EVENTS,
        }
    }
}

/// One day of a calendar Panel and its events, in the order they are shown. No
/// events means that nothing is planned that day.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CalendarDay {
    pub label: String,
    pub events: Vec<CalendarEvent>,
}

/// Calendar events by day, within every limit by construction. Decoding checks
/// the limits too, so a line over them is invalid.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedCalendarPanel")]
pub struct CalendarPanel {
    view: CalendarView,
    title: String,
    days: Vec<CalendarDay>,
    /// Whether some events are not shown.
    has_more: bool,
}

/// A calendar Panel as it arrives, before its limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedCalendarPanel {
    view: CalendarView,
    title: String,
    days: Vec<CalendarDay>,
    has_more: bool,
}

/// The first limit a calendar Panel breaks. Day and event numbers count from 1,
/// events within their day.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum CalendarPanelError {
    #[error("a calendar title has at most {MAX_CALENDAR_TITLE_CHARS} characters, not {chars}")]
    TitleTooLong { chars: usize },
    #[error("a calendar has at least {MIN_CALENDAR_DAYS} day")]
    NoDays,
    #[error("a calendar has at most {MAX_CALENDAR_DAYS} days, not {days}")]
    TooManyDays { days: usize },
    /// `limit` is [`CalendarView::max_events`] of the view.
    #[error("a calendar has at most {limit} events, not {events}")]
    TooManyEvents { events: usize, limit: usize },
    #[error("at most one event comes next, not {events}")]
    SeveralNext { events: usize },
    #[error("day {day}: a label has at most {MAX_CALENDAR_LABEL_CHARS} characters, not {chars}")]
    DayLabelTooLong { day: usize, chars: usize },
    #[error(
        "day {day}, event {event}: a time has at most {MAX_CALENDAR_LABEL_CHARS} characters, not {chars}"
    )]
    TimeTooLong {
        day: usize,
        event: usize,
        chars: usize,
    },
    #[error(
        "day {day}, event {event}: a title has at most {MAX_CALENDAR_TEXT_CHARS} characters, not {chars}"
    )]
    EventTitleTooLong {
        day: usize,
        event: usize,
        chars: usize,
    },
    #[error(
        "day {day}, event {event}: a place has at most {MAX_CALENDAR_TEXT_CHARS} characters, not {chars}"
    )]
    PlaceTooLong {
        day: usize,
        event: usize,
        chars: usize,
    },
}

/// Checks the texts of one day, numbered `day` from 1: its label and its events.
fn check_day(day: usize, label: &str, events: &[CalendarEvent]) -> Result<(), CalendarPanelError> {
    if let Some(chars) = over_limit(label, MAX_CALENDAR_LABEL_CHARS) {
        return Err(CalendarPanelError::DayLabelTooLong { day, chars });
    }
    for (index, content) in events.iter().enumerate() {
        let event = index + 1;
        if let Some(chars) = over_limit(&content.time, MAX_CALENDAR_LABEL_CHARS) {
            return Err(CalendarPanelError::TimeTooLong { day, event, chars });
        }
        if let Some(chars) = over_limit(&content.title, MAX_CALENDAR_TEXT_CHARS) {
            return Err(CalendarPanelError::EventTitleTooLong { day, event, chars });
        }
        if let Some(chars) = content
            .place
            .as_deref()
            .and_then(|place| over_limit(place, MAX_CALENDAR_TEXT_CHARS))
        {
            return Err(CalendarPanelError::PlaceTooLong { day, event, chars });
        }
    }
    Ok(())
}

impl CalendarPanel {
    /// Checks every limit, the whole Panel's first and then each day in order,
    /// and returns the first one broken.
    pub fn new(
        view: CalendarView,
        title: String,
        days: Vec<CalendarDay>,
        has_more: bool,
    ) -> Result<Self, CalendarPanelError> {
        if let Some(chars) = over_limit(&title, MAX_CALENDAR_TITLE_CHARS) {
            return Err(CalendarPanelError::TitleTooLong { chars });
        }
        if days.len() < MIN_CALENDAR_DAYS {
            return Err(CalendarPanelError::NoDays);
        }
        if days.len() > MAX_CALENDAR_DAYS {
            return Err(CalendarPanelError::TooManyDays { days: days.len() });
        }
        let events = days.iter().map(|day| day.events.len()).sum();
        let limit = view.max_events();
        if events > limit {
            return Err(CalendarPanelError::TooManyEvents { events, limit });
        }
        let next = days
            .iter()
            .flat_map(|day| &day.events)
            .filter(|event| event.next)
            .count();
        if next > 1 {
            return Err(CalendarPanelError::SeveralNext { events: next });
        }
        for (index, day) in days.iter().enumerate() {
            check_day(index + 1, &day.label, &day.events)?;
        }
        Ok(Self {
            view,
            title,
            days,
            has_more,
        })
    }

    pub fn view(&self) -> CalendarView {
        self.view
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn days(&self) -> &[CalendarDay] {
        &self.days
    }

    /// Whether some events are not shown.
    pub fn has_more(&self) -> bool {
        self.has_more
    }
}

impl TryFrom<UncheckedCalendarPanel> for CalendarPanel {
    type Error = CalendarPanelError;

    fn try_from(unchecked: UncheckedCalendarPanel) -> Result<Self, Self::Error> {
        Self::new(
            unchecked.view,
            unchecked.title,
            unchecked.days,
            unchecked.has_more,
        )
    }
}

/// A month of the calendar. On the wire: `"2026-12"`, four digits, `-` and two,
/// from the year [`MIN_MONTH_YEAR`] to [`MAX_MONTH_YEAR`].
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct CalendarMonth {
    year: u16,
    month: u8,
}

/// Why a value names no month.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
#[error("it is not a month, YYYY-MM, from {MIN_MONTH_YEAR} to {MAX_MONTH_YEAR}")]
pub struct CalendarMonthError;

impl CalendarMonth {
    /// `month` counts from 1 for January.
    pub fn new(year: u16, month: u8) -> Result<Self, CalendarMonthError> {
        if (MIN_MONTH_YEAR..=MAX_MONTH_YEAR).contains(&year) && (1..=12).contains(&month) {
            Ok(Self { year, month })
        } else {
            Err(CalendarMonthError)
        }
    }

    pub fn year(self) -> u16 {
        self.year
    }

    pub fn month(self) -> u8 {
        self.month
    }
}

impl std::fmt::Display for CalendarMonth {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:04}-{:02}", self.year, self.month)
    }
}

/// The number `text` writes with exactly `len` digits, and no sign.
fn digits<T: std::str::FromStr>(text: &str, len: usize) -> Option<T> {
    let is_number = text.len() == len && text.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| text.parse().ok()).flatten()
}

impl TryFrom<String> for CalendarMonth {
    type Error = CalendarMonthError;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let (year, month) = text.split_once('-').ok_or(CalendarMonthError)?;
        match (digits(year, 4), digits(month, 2)) {
            (Some(year), Some(month)) => Self::new(year, month),
            _ => Err(CalendarMonthError),
        }
    }
}

impl From<CalendarMonth> for String {
    fn from(month: CalendarMonth) -> Self {
        month.to_string()
    }
}

/// One day of a month and its first events. On the wire:
///
/// ```text
/// {"label":"Wednesday 2 December","today":false,"total":1,"events":[{"time":"2:00 PM to 3:00 PM","title":"Dentist","next":false}]}
/// ```
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MonthDay {
    pub label: String,
    pub today: bool,
    /// How many events are on the day, also those not sent.
    pub total: u32,
    pub events: Vec<CalendarEvent>,
}

/// A whole month (calendar 08), within every limit by construction. Decoding
/// checks the limits too, so a line over them is invalid. Its events have no
/// place.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedMonthPanel")]
pub struct MonthPanel {
    month: CalendarMonth,
    title: String,
    /// The month before, when it can be opened.
    #[serde(skip_serializing_if = "Option::is_none")]
    previous: Option<CalendarMonth>,
    /// The month after, when it can be opened.
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<CalendarMonth>,
    blanks: u8,
    known_days: u8,
    days: Vec<MonthDay>,
}

/// A month as it arrives, before its limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedMonthPanel {
    month: CalendarMonth,
    title: String,
    #[serde(default, deserialize_with = "present_month")]
    previous: Option<CalendarMonth>,
    #[serde(default, deserialize_with = "present_month")]
    next: Option<CalendarMonth>,
    blanks: u8,
    known_days: u8,
    days: Vec<MonthDay>,
}

/// Reads a month that is present: a JSON `null` is invalid. No month is the key
/// being absent.
fn present_month<'de, D>(deserializer: D) -> Result<Option<CalendarMonth>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    CalendarMonth::deserialize(deserializer).map(Some)
}

/// The first limit a month breaks. Day and event numbers count from 1, events
/// within their day.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum MonthPanelError {
    #[error("a calendar title has at most {MAX_CALENDAR_TITLE_CHARS} characters, not {chars}")]
    TitleTooLong { chars: usize },
    #[error("a month has {MIN_MONTH_DAYS} to {MAX_MONTH_DAYS} days, not {days}")]
    DayCount { days: usize },
    #[error("a month has at most {MAX_MONTH_BLANKS} blanks, not {blanks}")]
    TooManyBlanks { blanks: u8 },
    #[error("{known_days} days read is more than the {days} of the month")]
    KnownDaysOverDays { known_days: u8, days: usize },
    #[error("at most one event comes next, not {events}")]
    SeveralNext { events: usize },
    #[error("day {day}: a day has at most {MAX_MONTH_DAY_EVENTS} events, not {events}")]
    TooManyDayEvents { day: usize, events: usize },
    #[error("day {day}: a total of {total} is less than the {events} events sent")]
    TotalBelowEvents {
        day: usize,
        total: u32,
        events: usize,
    },
    #[error("day {day}, event {event}: a month shows no place")]
    Place { day: usize, event: usize },
    /// A label, a time or a title over its limit.
    #[error(transparent)]
    Text(#[from] CalendarPanelError),
}

/// Checks one day of a month, numbered `day` from 1.
fn check_month_day(day: usize, content: &MonthDay) -> Result<(), MonthPanelError> {
    let events = content.events.len();
    if events > MAX_MONTH_DAY_EVENTS {
        return Err(MonthPanelError::TooManyDayEvents { day, events });
    }
    if !covers(content.total, events) {
        return Err(MonthPanelError::TotalBelowEvents {
            day,
            total: content.total,
            events,
        });
    }
    if let Some(index) = content
        .events
        .iter()
        .position(|event| event.place.is_some())
    {
        return Err(MonthPanelError::Place {
            day,
            event: index + 1,
        });
    }
    check_day(day, &content.label, &content.events)?;
    Ok(())
}

impl MonthPanel {
    /// Checks every limit, the whole month's first and then each day in order,
    /// and returns the first one broken.
    pub fn new(
        month: CalendarMonth,
        title: String,
        previous: Option<CalendarMonth>,
        next: Option<CalendarMonth>,
        blanks: u8,
        known_days: u8,
        days: Vec<MonthDay>,
    ) -> Result<Self, MonthPanelError> {
        if let Some(chars) = over_limit(&title, MAX_CALENDAR_TITLE_CHARS) {
            return Err(MonthPanelError::TitleTooLong { chars });
        }
        if !(MIN_MONTH_DAYS..=MAX_MONTH_DAYS).contains(&days.len()) {
            return Err(MonthPanelError::DayCount { days: days.len() });
        }
        if blanks > MAX_MONTH_BLANKS {
            return Err(MonthPanelError::TooManyBlanks { blanks });
        }
        if usize::from(known_days) > days.len() {
            return Err(MonthPanelError::KnownDaysOverDays {
                known_days,
                days: days.len(),
            });
        }
        let coming = days
            .iter()
            .flat_map(|day| &day.events)
            .filter(|event| event.next)
            .count();
        if coming > 1 {
            return Err(MonthPanelError::SeveralNext { events: coming });
        }
        for (index, day) in days.iter().enumerate() {
            check_month_day(index + 1, day)?;
        }
        Ok(Self {
            month,
            title,
            previous,
            next,
            blanks,
            known_days,
            days,
        })
    }

    pub fn month(&self) -> CalendarMonth {
        self.month
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn previous(&self) -> Option<CalendarMonth> {
        self.previous
    }

    pub fn next(&self) -> Option<CalendarMonth> {
        self.next
    }

    /// The empty places before the 1st, when a week begins on Monday.
    pub fn blanks(&self) -> u8 {
        self.blanks
    }

    /// How many days, from the 1st, were read in full.
    pub fn known_days(&self) -> u8 {
        self.known_days
    }

    pub fn days(&self) -> &[MonthDay] {
        &self.days
    }
}

impl TryFrom<UncheckedMonthPanel> for MonthPanel {
    type Error = MonthPanelError;

    fn try_from(unchecked: UncheckedMonthPanel) -> Result<Self, Self::Error> {
        Self::new(
            unchecked.month,
            unchecked.title,
            unchecked.previous,
            unchecked.next,
            unchecked.blanks,
            unchecked.known_days,
            unchecked.days,
        )
    }
}

/// Which card of the board: `<epic>/<file name without .md>`, or `<epic>` for a
/// planned spec. At most [`MAX_BOARD_CARD_ID_CHARS`] ASCII letters, digits, `-`,
/// `_`, `.` and at most one `/`. It is a name, never a path to open.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "String")]
pub struct BoardCardId(String);

/// Why a text cannot name a card.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
#[error("it is not 1 to {MAX_BOARD_CARD_ID_CHARS} letters, digits, - _ . and at most one /")]
pub struct BoardCardIdError;

impl BoardCardId {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for BoardCardId {
    type Error = BoardCardIdError;

    fn try_from(id: String) -> Result<Self, Self::Error> {
        let is_allowed =
            |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/');
        let is_valid = (1..=MAX_BOARD_CARD_ID_CHARS).contains(&id.len())
            && id.bytes().all(is_allowed)
            && id.bytes().filter(|byte| *byte == b'/').count() <= 1;
        if is_valid {
            Ok(Self(id))
        } else {
            Err(BoardCardIdError)
        }
    }
}

/// One acceptance criterion of a card. On the wire:
/// `{"number":2,"text":"It opens over the camera","met":true}`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BoardCheck {
    /// Its place in its file, from 1.
    pub number: NonZeroU32,
    pub text: String,
    pub met: bool,
}

/// One card of the board: a ticket, or a spec that is planned. Its texts come
/// from files, and are shown as text, never as markup. On the wire, with `note`
/// and `goal` omitted when there is none:
///
/// ```text
/// {"id":"calendar/04-calendar-panel","area":"Google Calendar 04","title":"The Calendar Panel","note":"Darren sees it on the real screen","goal":"a Panel made for events.","checks":[{"number":1,"text":"It opens over the camera","met":true}],"met":5,"total":6}
/// ```
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BoardCard {
    pub id: BoardCardId,
    /// Where it belongs: the epic and the ticket's number, or "Planned".
    pub area: String,
    pub title: String,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_text"
    )]
    pub note: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present_text"
    )]
    pub goal: Option<String>,
    /// The first checks, open ones first.
    pub checks: Vec<BoardCheck>,
    /// How many checks are met, also among those not sent.
    pub met: u32,
    /// How many checks there are, also those not sent.
    pub total: u32,
}

/// One column of the board: its first cards, and how many it has in all.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BoardColumn {
    pub total: u32,
    pub cards: Vec<BoardCard>,
}

/// A column of the board: where a card is, or where it is moved to.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardColumnName {
    Todo,
    Doing,
    Waiting,
    Done,
    Bin,
}

impl BoardColumnName {
    /// The most cards the column is sent.
    pub const fn max_cards(self) -> usize {
        match self {
            Self::Done => MAX_BOARD_DONE_CARDS,
            Self::Todo | Self::Doing | Self::Waiting | Self::Bin => MAX_BOARD_CARDS,
        }
    }
}

impl std::fmt::Display for BoardColumnName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Todo => "todo",
            Self::Doing => "doing",
            Self::Waiting => "waiting",
            Self::Done => "done",
            Self::Bin => "bin",
        })
    }
}

/// The work board, within every limit by construction. Decoding checks the
/// limits too, so a line over them is invalid.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedBoardPanel")]
pub struct BoardPanel {
    /// Of which day the board is.
    as_of: String,
    todo: BoardColumn,
    doing: BoardColumn,
    waiting: BoardColumn,
    done: BoardColumn,
    bin: BoardColumn,
}

/// A board as it arrives, before its limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedBoardPanel {
    as_of: String,
    todo: BoardColumn,
    doing: BoardColumn,
    waiting: BoardColumn,
    done: BoardColumn,
    bin: BoardColumn,
}

/// The first limit a board breaks. Card and check numbers count from 1, cards
/// within their column.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum BoardPanelError {
    #[error("the day of a board has at most {MAX_BOARD_AS_OF_CHARS} characters, not {chars}")]
    AsOfTooLong { chars: usize },
    #[error("{column}: {cards} cards are more than the column holds")]
    TooManyCards {
        column: BoardColumnName,
        cards: usize,
    },
    #[error("{column}: a total of {total} is less than the {cards} cards sent")]
    TotalBelowCards {
        column: BoardColumnName,
        total: u32,
        cards: usize,
    },
    #[error(
        "{column}, card {card}: an area has at most {MAX_BOARD_AREA_CHARS} characters, not {chars}"
    )]
    AreaTooLong {
        column: BoardColumnName,
        card: usize,
        chars: usize,
    },
    #[error(
        "{column}, card {card}: a title has at most {MAX_BOARD_TITLE_CHARS} characters, not {chars}"
    )]
    TitleTooLong {
        column: BoardColumnName,
        card: usize,
        chars: usize,
    },
    #[error(
        "{column}, card {card}: a note has at most {MAX_BOARD_NOTE_CHARS} characters, not {chars}"
    )]
    NoteTooLong {
        column: BoardColumnName,
        card: usize,
        chars: usize,
    },
    #[error(
        "{column}, card {card}: a goal has at most {MAX_BOARD_GOAL_CHARS} characters, not {chars}"
    )]
    GoalTooLong {
        column: BoardColumnName,
        card: usize,
        chars: usize,
    },
    #[error("{column}, card {card}: a card has at most {MAX_BOARD_CHECKS} checks, not {checks}")]
    TooManyChecks {
        column: BoardColumnName,
        card: usize,
        checks: usize,
    },
    #[error("{column}, card {card}: a total of {total} is less than the {checks} checks sent")]
    TotalBelowChecks {
        column: BoardColumnName,
        card: usize,
        total: u32,
        checks: usize,
    },
    #[error("{column}, card {card}: {met} checks met is more than the {total} there are")]
    MetOverTotal {
        column: BoardColumnName,
        card: usize,
        met: u32,
        total: u32,
    },
    #[error(
        "{column}, card {card}, check {check}: a check has at most {MAX_BOARD_CHECK_CHARS} characters, not {chars}"
    )]
    CheckTooLong {
        column: BoardColumnName,
        card: usize,
        check: usize,
        chars: usize,
    },
}

/// Whether `total`, which counts what was not sent too, covers the `sent` ones.
fn covers(total: u32, sent: usize) -> bool {
    usize::try_from(total).map_or(true, |total| total >= sent)
}

/// Checks one column, its own limits first and then each card in order.
fn check_column(column: BoardColumnName, content: &BoardColumn) -> Result<(), BoardPanelError> {
    let cards = content.cards.len();
    if cards > column.max_cards() {
        return Err(BoardPanelError::TooManyCards { column, cards });
    }
    if !covers(content.total, cards) {
        return Err(BoardPanelError::TotalBelowCards {
            column,
            total: content.total,
            cards,
        });
    }
    for (index, card) in content.cards.iter().enumerate() {
        check_card(column, index + 1, card)?;
    }
    Ok(())
}

/// Checks one card, numbered `card` from 1 within its column.
fn check_card(
    column: BoardColumnName,
    card: usize,
    content: &BoardCard,
) -> Result<(), BoardPanelError> {
    if let Some(chars) = over_limit(&content.area, MAX_BOARD_AREA_CHARS) {
        return Err(BoardPanelError::AreaTooLong {
            column,
            card,
            chars,
        });
    }
    if let Some(chars) = over_limit(&content.title, MAX_BOARD_TITLE_CHARS) {
        return Err(BoardPanelError::TitleTooLong {
            column,
            card,
            chars,
        });
    }
    if let Some(chars) = content
        .note
        .as_deref()
        .and_then(|note| over_limit(note, MAX_BOARD_NOTE_CHARS))
    {
        return Err(BoardPanelError::NoteTooLong {
            column,
            card,
            chars,
        });
    }
    if let Some(chars) = content
        .goal
        .as_deref()
        .and_then(|goal| over_limit(goal, MAX_BOARD_GOAL_CHARS))
    {
        return Err(BoardPanelError::GoalTooLong {
            column,
            card,
            chars,
        });
    }
    let checks = content.checks.len();
    if checks > MAX_BOARD_CHECKS {
        return Err(BoardPanelError::TooManyChecks {
            column,
            card,
            checks,
        });
    }
    if !covers(content.total, checks) {
        return Err(BoardPanelError::TotalBelowChecks {
            column,
            card,
            total: content.total,
            checks,
        });
    }
    if content.met > content.total {
        return Err(BoardPanelError::MetOverTotal {
            column,
            card,
            met: content.met,
            total: content.total,
        });
    }
    for (index, check) in content.checks.iter().enumerate() {
        if let Some(chars) = over_limit(&check.text, MAX_BOARD_CHECK_CHARS) {
            return Err(BoardPanelError::CheckTooLong {
                column,
                card,
                check: index + 1,
                chars,
            });
        }
    }
    Ok(())
}

impl BoardPanel {
    /// Checks every limit, the day first and then each column from left to
    /// right, and returns the first one broken.
    pub fn new(
        as_of: String,
        todo: BoardColumn,
        doing: BoardColumn,
        waiting: BoardColumn,
        done: BoardColumn,
        bin: BoardColumn,
    ) -> Result<Self, BoardPanelError> {
        if let Some(chars) = over_limit(&as_of, MAX_BOARD_AS_OF_CHARS) {
            return Err(BoardPanelError::AsOfTooLong { chars });
        }
        check_column(BoardColumnName::Todo, &todo)?;
        check_column(BoardColumnName::Doing, &doing)?;
        check_column(BoardColumnName::Waiting, &waiting)?;
        check_column(BoardColumnName::Done, &done)?;
        check_column(BoardColumnName::Bin, &bin)?;
        Ok(Self {
            as_of,
            todo,
            doing,
            waiting,
            done,
            bin,
        })
    }

    pub fn as_of(&self) -> &str {
        &self.as_of
    }

    pub fn todo(&self) -> &BoardColumn {
        &self.todo
    }

    pub fn doing(&self) -> &BoardColumn {
        &self.doing
    }

    pub fn waiting(&self) -> &BoardColumn {
        &self.waiting
    }

    pub fn done(&self) -> &BoardColumn {
        &self.done
    }

    pub fn bin(&self) -> &BoardColumn {
        &self.bin
    }
}

impl TryFrom<UncheckedBoardPanel> for BoardPanel {
    type Error = BoardPanelError;

    fn try_from(unchecked: UncheckedBoardPanel) -> Result<Self, Self::Error> {
        Self::new(
            unchecked.as_of,
            unchecked.todo,
            unchecked.doing,
            unchecked.waiting,
            unchecked.done,
            unchecked.bin,
        )
    }
}

/// Who an answer of the activity page was for.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    /// Darren asked the model at home.
    Question,
    /// Jarvis spoke up for a timer.
    Reminder,
    /// A question about the code, asked of a cloud model.
    Code,
}

/// How an answer ended.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityOutcome {
    Answered,
    Failed,
    /// Cut off or cancelled.
    Stopped,
}

/// How a tool call ended.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityToolOutcome {
    Done,
    Failed,
    /// It was not run.
    Refused,
    NotFinished,
}

/// One step of an answer, in the order they happened. `ms` is absent when the
/// step was not timed. On the wire: `{"kind":"model","ms":1200}`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActivityStep {
    /// A search of old conversations.
    Memory {
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        ms: Option<u64>,
    },
    /// One call of the model.
    Model {
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        ms: Option<u64>,
    },
    Tool {
        /// A word for the tool that Darren knows, never its id.
        name: String,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        ms: Option<u64>,
        outcome: ActivityToolOutcome,
    },
}

/// What a code question sent.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ActivityCode {
    pub model: String,
    /// Requests made to the cloud.
    pub requests: u32,
    /// Absent unless the provider counted every request.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub input_tokens: Option<u64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub output_tokens: Option<u64>,
    /// The first files that were read, of the published repository.
    pub files: Vec<String>,
    /// How many were read besides those.
    pub more_files: u32,
}

/// One answer. What was said is for the screen of this Pi alone: it must not be
/// logged, traced or sent anywhere else.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ActivityAnswer {
    /// Tells the answers of one page apart.
    pub id: u64,
    pub day: String,
    pub time: String,
    pub kind: ActivityKind,
    pub outcome: ActivityOutcome,
    /// What Darren said. Absent for a reminder and a forgotten conversation.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub asked: Option<String>,
    /// What Jarvis answered. Absent with no answer and for a forgotten
    /// conversation.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub replied: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub total_ms: Option<u64>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub first_sound_ms: Option<u64>,
    pub steps: Vec<ActivityStep>,
    /// Only on a code question, and not on one asked before this was kept.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub code: Option<ActivityCode>,
}

/// Today's answers, also those the page does not list.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ActivityToday {
    pub answers: u32,
    pub failed: u32,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub average_ms: Option<u64>,
}

/// The activity page, within every limit by construction, newest answer first.
/// Decoding checks the limits too.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedActivityPanel")]
pub struct ActivityPanel {
    today: ActivityToday,
    answers: Vec<ActivityAnswer>,
}

/// A page as it arrives, before its limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedActivityPanel {
    today: ActivityToday,
    answers: Vec<ActivityAnswer>,
}

/// The first limit a page breaks. Answers, steps and files count from 1.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum ActivityPanelError {
    #[error("{failed} failed is more than the {answers} answers of today")]
    MoreFailedThanAnswers { failed: u32, answers: u32 },
    #[error("a page has at most {MAX_ACTIVITY_ANSWERS} answers, not {answers}")]
    TooManyAnswers { answers: usize },
    #[error(
        "answer {answer}: a day or a time has at most {MAX_ACTIVITY_LABEL_CHARS} characters, not {chars}"
    )]
    WhenTooLong { answer: usize, chars: usize },
    #[error(
        "answer {answer}: what was asked has at most {MAX_ACTIVITY_ASKED_CHARS} characters, not {chars}"
    )]
    AskedTooLong { answer: usize, chars: usize },
    #[error(
        "answer {answer}: what was replied has at most {MAX_ACTIVITY_REPLIED_CHARS} characters, not {chars}"
    )]
    RepliedTooLong { answer: usize, chars: usize },
    #[error("answer {answer}: an answer has at most {MAX_ACTIVITY_STEPS} steps, not {steps}")]
    TooManySteps { answer: usize, steps: usize },
    #[error(
        "answer {answer}, step {step}: a tool's name has at most {MAX_ACTIVITY_LABEL_CHARS} characters, not {chars}"
    )]
    ToolNameTooLong {
        answer: usize,
        step: usize,
        chars: usize,
    },
    #[error("answer {answer}: only a code question says what it sent")]
    CodeOnAnotherKind { answer: usize },
    #[error(
        "answer {answer}: a model's name has at most {MAX_ACTIVITY_LABEL_CHARS} characters, not {chars}"
    )]
    ModelTooLong { answer: usize, chars: usize },
    #[error("answer {answer}: at most {MAX_ACTIVITY_FILES} files are named, not {files}")]
    TooManyFiles { answer: usize, files: usize },
    #[error(
        "answer {answer}, file {file}: a path has at most {MAX_ACTIVITY_FILE_CHARS} characters, not {chars}"
    )]
    FileTooLong {
        answer: usize,
        file: usize,
        chars: usize,
    },
}

/// Checks one answer, numbered `answer` from 1.
fn check_answer(answer: usize, content: &ActivityAnswer) -> Result<(), ActivityPanelError> {
    for when in [&content.day, &content.time] {
        if let Some(chars) = over_limit(when, MAX_ACTIVITY_LABEL_CHARS) {
            return Err(ActivityPanelError::WhenTooLong { answer, chars });
        }
    }
    if let Some(chars) = content
        .asked
        .as_deref()
        .and_then(|asked| over_limit(asked, MAX_ACTIVITY_ASKED_CHARS))
    {
        return Err(ActivityPanelError::AskedTooLong { answer, chars });
    }
    if let Some(chars) = content
        .replied
        .as_deref()
        .and_then(|replied| over_limit(replied, MAX_ACTIVITY_REPLIED_CHARS))
    {
        return Err(ActivityPanelError::RepliedTooLong { answer, chars });
    }
    let steps = content.steps.len();
    if steps > MAX_ACTIVITY_STEPS {
        return Err(ActivityPanelError::TooManySteps { answer, steps });
    }
    for (index, step) in content.steps.iter().enumerate() {
        let ActivityStep::Tool { name, .. } = step else {
            continue;
        };
        if let Some(chars) = over_limit(name, MAX_ACTIVITY_LABEL_CHARS) {
            return Err(ActivityPanelError::ToolNameTooLong {
                answer,
                step: index + 1,
                chars,
            });
        }
    }
    let Some(code) = &content.code else {
        return Ok(());
    };
    if content.kind != ActivityKind::Code {
        return Err(ActivityPanelError::CodeOnAnotherKind { answer });
    }
    if let Some(chars) = over_limit(&code.model, MAX_ACTIVITY_LABEL_CHARS) {
        return Err(ActivityPanelError::ModelTooLong { answer, chars });
    }
    let files = code.files.len();
    if files > MAX_ACTIVITY_FILES {
        return Err(ActivityPanelError::TooManyFiles { answer, files });
    }
    for (index, file) in code.files.iter().enumerate() {
        if let Some(chars) = over_limit(file, MAX_ACTIVITY_FILE_CHARS) {
            return Err(ActivityPanelError::FileTooLong {
                answer,
                file: index + 1,
                chars,
            });
        }
    }
    Ok(())
}

impl ActivityPanel {
    /// Checks every limit, today first and then each answer in order, and
    /// returns the first one broken.
    pub fn new(
        today: ActivityToday,
        answers: Vec<ActivityAnswer>,
    ) -> Result<Self, ActivityPanelError> {
        if today.failed > today.answers {
            return Err(ActivityPanelError::MoreFailedThanAnswers {
                failed: today.failed,
                answers: today.answers,
            });
        }
        if answers.len() > MAX_ACTIVITY_ANSWERS {
            return Err(ActivityPanelError::TooManyAnswers {
                answers: answers.len(),
            });
        }
        for (index, answer) in answers.iter().enumerate() {
            check_answer(index + 1, answer)?;
        }
        Ok(Self { today, answers })
    }

    pub fn today(&self) -> ActivityToday {
        self.today
    }

    pub fn answers(&self) -> &[ActivityAnswer] {
        &self.answers
    }
}

impl TryFrom<UncheckedActivityPanel> for ActivityPanel {
    type Error = ActivityPanelError;

    fn try_from(unchecked: UncheckedActivityPanel) -> Result<Self, Self::Error> {
        Self::new(unchecked.today, unchecked.answers)
    }
}

/// Where a fact came from. On the wire: `"told"` or `"noted"`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryOrigin {
    /// Darren asked Jarvis to remember it.
    Told,
    /// Jarvis picked it up by itself.
    Noted,
}

/// One fact of the Memory page. Like [`RemovedFact`], it is for the screen of
/// this Pi alone: it must not be logged, traced or sent anywhere else.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MemoryFact {
    /// Jarvis's stored id, which the UI sends back unchanged.
    pub id: u64,
    pub text: String,
    pub origin: MemoryOrigin,
    /// The day it was saved, in Jarvis's words.
    pub day: String,
}

/// The fact deleted last, while it can be put back.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RemovedFact {
    pub id: u64,
    pub text: String,
}

/// The Memory page, within every limit by construction, newest fact first.
/// Decoding checks the limits too.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedMemoryPanel")]
pub struct MemoryPanel {
    facts: Vec<MemoryFact>,
    #[serde(skip_serializing_if = "Option::is_none")]
    removed: Option<RemovedFact>,
}

/// A page as it arrives, before its limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedMemoryPanel {
    facts: Vec<MemoryFact>,
    #[serde(default, deserialize_with = "present")]
    removed: Option<RemovedFact>,
}

/// The first limit a page breaks. Facts count from 1.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum MemoryPanelError {
    #[error("a page has at most {MAX_MEMORY_FACTS} facts, not {facts}")]
    TooManyFacts { facts: usize },
    #[error("fact {fact}: a fact has at most {MAX_MEMORY_FACT_CHARS} characters, not {chars}")]
    TextTooLong { fact: usize, chars: usize },
    #[error("fact {fact}: a day has at most {MAX_MEMORY_DAY_CHARS} characters, not {chars}")]
    DayTooLong { fact: usize, chars: usize },
    #[error("the removed fact has at most {MAX_MEMORY_FACT_CHARS} characters, not {chars}")]
    RemovedTooLong { chars: usize },
}

impl MemoryPanel {
    /// Checks every limit, the facts in order and then the removed one, and
    /// returns the first one broken.
    pub fn new(
        facts: Vec<MemoryFact>,
        removed: Option<RemovedFact>,
    ) -> Result<Self, MemoryPanelError> {
        if facts.len() > MAX_MEMORY_FACTS {
            return Err(MemoryPanelError::TooManyFacts { facts: facts.len() });
        }
        for (index, fact) in facts.iter().enumerate() {
            if let Some(chars) = over_limit(&fact.text, MAX_MEMORY_FACT_CHARS) {
                return Err(MemoryPanelError::TextTooLong {
                    fact: index + 1,
                    chars,
                });
            }
            if let Some(chars) = over_limit(&fact.day, MAX_MEMORY_DAY_CHARS) {
                return Err(MemoryPanelError::DayTooLong {
                    fact: index + 1,
                    chars,
                });
            }
        }
        if let Some(chars) = removed
            .as_ref()
            .and_then(|removed| over_limit(&removed.text, MAX_MEMORY_FACT_CHARS))
        {
            return Err(MemoryPanelError::RemovedTooLong { chars });
        }
        Ok(Self { facts, removed })
    }

    pub fn facts(&self) -> &[MemoryFact] {
        &self.facts
    }

    pub fn removed(&self) -> Option<&RemovedFact> {
        self.removed.as_ref()
    }
}

impl TryFrom<UncheckedMemoryPanel> for MemoryPanel {
    type Error = MemoryPanelError;

    fn try_from(unchecked: UncheckedMemoryPanel) -> Result<Self, Self::Error> {
        Self::new(unchecked.facts, unchecked.removed)
    }
}

/// What an alert is of. On the wire: `"event"`, `"summary"`, `"timer"` or
/// `"notice"`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    /// A calendar event that was near.
    Event,
    /// The summary of the day, at the first tap.
    Summary,
    /// A timer that ended, was missed or ran out unanswered.
    Timer,
    /// Something else Jarvis announced.
    Notice,
}

/// One row of the Alerts page. `day` and `time` are Jarvis's words.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Alert {
    pub kind: AlertKind,
    pub text: String,
    pub day: String,
    pub time: String,
    /// Not seen before this opening of the page.
    pub new: bool,
}

/// The Alerts page: what Jarvis told by himself, newest first. Within its limits
/// by construction; decoding checks them too.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedAlertsPanel")]
pub struct AlertsPanel {
    alerts: Vec<Alert>,
    /// Older alerts were left out.
    has_more: bool,
}

/// An alerts page as it arrives, before its limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedAlertsPanel {
    alerts: Vec<Alert>,
    has_more: bool,
}

/// Why alerts are not a page. `alert` counts from 1.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum AlertsPanelError {
    #[error("the alerts page lists at most {MAX_ALERTS} alerts, not {alerts}")]
    TooManyAlerts { alerts: usize },
    #[error("alert {alert}: a text has at most {MAX_ALERT_TEXT_CHARS} characters, not {chars}")]
    TextTooLong { alert: usize, chars: usize },
    #[error("alert {alert}: a day has at most {MAX_ALERT_WHEN_CHARS} characters, not {chars}")]
    DayTooLong { alert: usize, chars: usize },
    #[error("alert {alert}: a time has at most {MAX_ALERT_WHEN_CHARS} characters, not {chars}")]
    TimeTooLong { alert: usize, chars: usize },
}

impl AlertsPanel {
    pub fn new(alerts: Vec<Alert>, has_more: bool) -> Result<Self, AlertsPanelError> {
        if alerts.len() > MAX_ALERTS {
            return Err(AlertsPanelError::TooManyAlerts {
                alerts: alerts.len(),
            });
        }
        for (index, alert) in alerts.iter().enumerate() {
            let number = index + 1;
            if let Some(chars) = over_limit(&alert.text, MAX_ALERT_TEXT_CHARS) {
                return Err(AlertsPanelError::TextTooLong {
                    alert: number,
                    chars,
                });
            }
            if let Some(chars) = over_limit(&alert.day, MAX_ALERT_WHEN_CHARS) {
                return Err(AlertsPanelError::DayTooLong {
                    alert: number,
                    chars,
                });
            }
            if let Some(chars) = over_limit(&alert.time, MAX_ALERT_WHEN_CHARS) {
                return Err(AlertsPanelError::TimeTooLong {
                    alert: number,
                    chars,
                });
            }
        }
        Ok(Self { alerts, has_more })
    }

    pub fn alerts(&self) -> &[Alert] {
        &self.alerts
    }

    pub fn has_more(&self) -> bool {
        self.has_more
    }
}

impl TryFrom<UncheckedAlertsPanel> for AlertsPanel {
    type Error = AlertsPanelError;

    fn try_from(unchecked: UncheckedAlertsPanel) -> Result<Self, Self::Error> {
        Self::new(unchecked.alerts, unchecked.has_more)
    }
}

/// One row of the conversations page. `day` and `time` are Jarvis's words.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Conversation {
    pub id: u64,
    pub title: String,
    pub day: String,
    pub time: String,
    /// What is said next belongs to it.
    pub present: bool,
}

/// What was deleted last, while it can still be put back. On the wire:
/// `{"kind":"one","id":41,"title":"..."}` or `{"kind":"all","count":118}`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RemovedConversations {
    /// One conversation, deleted by itself.
    One { id: u64, title: String },
    /// Every one there was, taken by one "delete all" (sessions 08).
    All { count: NonZeroU32 },
}

/// The conversations page: the past conversations, newest first. Within its
/// limits by construction; decoding checks them too.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedConversationsPanel")]
pub struct ConversationsPanel {
    conversations: Vec<Conversation>,
    /// How many there are, those sent and the older ones left out.
    total: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    removed: Option<RemovedConversations>,
}

/// A conversations page as it arrives, before its limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedConversationsPanel {
    conversations: Vec<Conversation>,
    total: u32,
    #[serde(default, deserialize_with = "present")]
    removed: Option<RemovedConversations>,
}

/// Why conversations are not a page. `conversation` counts from 1.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum ConversationsPanelError {
    #[error("the page lists at most {MAX_CONVERSATIONS} conversations, not {conversations}")]
    TooManyConversations { conversations: usize },
    #[error("a total of {total} cannot cover the {sent} conversations sent")]
    TotalTooSmall { total: u32, sent: usize },
    #[error(
        "conversation {conversation}: a title has at most {MAX_CONVERSATION_TITLE_CHARS} characters, not {chars}"
    )]
    TitleTooLong { conversation: usize, chars: usize },
    #[error(
        "conversation {conversation}: a day has at most {MAX_CONVERSATION_WHEN_CHARS} characters, not {chars}"
    )]
    DayTooLong { conversation: usize, chars: usize },
    #[error(
        "conversation {conversation}: a time has at most {MAX_CONVERSATION_WHEN_CHARS} characters, not {chars}"
    )]
    TimeTooLong { conversation: usize, chars: usize },
    #[error(
        "the removed conversation: a title has at most {MAX_CONVERSATION_TITLE_CHARS} characters, not {chars}"
    )]
    RemovedTooLong { chars: usize },
}

impl ConversationsPanel {
    pub fn new(
        conversations: Vec<Conversation>,
        total: u32,
        removed: Option<RemovedConversations>,
    ) -> Result<Self, ConversationsPanelError> {
        if conversations.len() > MAX_CONVERSATIONS {
            return Err(ConversationsPanelError::TooManyConversations {
                conversations: conversations.len(),
            });
        }
        if usize::try_from(total).is_ok_and(|total| total < conversations.len()) {
            return Err(ConversationsPanelError::TotalTooSmall {
                total,
                sent: conversations.len(),
            });
        }
        for (index, row) in conversations.iter().enumerate() {
            let conversation = index + 1;
            if let Some(chars) = over_limit(&row.title, MAX_CONVERSATION_TITLE_CHARS) {
                return Err(ConversationsPanelError::TitleTooLong {
                    conversation,
                    chars,
                });
            }
            if let Some(chars) = over_limit(&row.day, MAX_CONVERSATION_WHEN_CHARS) {
                return Err(ConversationsPanelError::DayTooLong {
                    conversation,
                    chars,
                });
            }
            if let Some(chars) = over_limit(&row.time, MAX_CONVERSATION_WHEN_CHARS) {
                return Err(ConversationsPanelError::TimeTooLong {
                    conversation,
                    chars,
                });
            }
        }
        if let Some(chars) = removed.as_ref().and_then(|removed| match removed {
            RemovedConversations::One { title, .. } => {
                over_limit(title, MAX_CONVERSATION_TITLE_CHARS)
            }
            RemovedConversations::All { .. } => None,
        }) {
            return Err(ConversationsPanelError::RemovedTooLong { chars });
        }
        Ok(Self {
            conversations,
            total,
            removed,
        })
    }

    pub fn removed(&self) -> Option<&RemovedConversations> {
        self.removed.as_ref()
    }

    pub fn conversations(&self) -> &[Conversation] {
        &self.conversations
    }

    pub fn total(&self) -> u32 {
        self.total
    }
}

impl TryFrom<UncheckedConversationsPanel> for ConversationsPanel {
    type Error = ConversationsPanelError;

    fn try_from(unchecked: UncheckedConversationsPanel) -> Result<Self, Self::Error> {
        Self::new(unchecked.conversations, unchecked.total, unchecked.removed)
    }
}

/// What Darren said and what Jarvis answered.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    /// Absent when Jarvis spoke up by himself, for a timer.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub asked: Option<String>,
    /// Absent when there was no answer.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "present"
    )]
    pub replied: Option<String>,
}

/// One conversation of the page, opened: its newest exchanges, in the order they
/// were said. Within its limits by construction; decoding checks them too.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedOpenedConversation")]
pub struct OpenedConversation {
    id: u64,
    exchanges: Vec<Exchange>,
    /// Older exchanges were left out.
    has_more: bool,
}

/// An opened conversation as it arrives, before its limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedOpenedConversation {
    id: u64,
    exchanges: Vec<Exchange>,
    has_more: bool,
}

/// Why exchanges are not an opened conversation. `exchange` counts from 1.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum OpenedConversationError {
    #[error(
        "a conversation is opened with at most {MAX_CONVERSATION_EXCHANGES} exchanges, not {exchanges}"
    )]
    TooManyExchanges { exchanges: usize },
    #[error(
        "exchange {exchange}: what was asked has at most {MAX_EXCHANGE_ASKED_CHARS} characters, not {chars}"
    )]
    AskedTooLong { exchange: usize, chars: usize },
    #[error(
        "exchange {exchange}: a reply has at most {MAX_EXCHANGE_REPLIED_CHARS} characters, not {chars}"
    )]
    RepliedTooLong { exchange: usize, chars: usize },
}

impl OpenedConversation {
    pub fn new(
        id: u64,
        exchanges: Vec<Exchange>,
        has_more: bool,
    ) -> Result<Self, OpenedConversationError> {
        if exchanges.len() > MAX_CONVERSATION_EXCHANGES {
            return Err(OpenedConversationError::TooManyExchanges {
                exchanges: exchanges.len(),
            });
        }
        for (index, said) in exchanges.iter().enumerate() {
            let exchange = index + 1;
            let over = |text: &Option<String>, limit| {
                text.as_deref().and_then(|text| over_limit(text, limit))
            };
            if let Some(chars) = over(&said.asked, MAX_EXCHANGE_ASKED_CHARS) {
                return Err(OpenedConversationError::AskedTooLong { exchange, chars });
            }
            if let Some(chars) = over(&said.replied, MAX_EXCHANGE_REPLIED_CHARS) {
                return Err(OpenedConversationError::RepliedTooLong { exchange, chars });
            }
        }
        Ok(Self {
            id,
            exchanges,
            has_more,
        })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn exchanges(&self) -> &[Exchange] {
        &self.exchanges
    }

    pub fn has_more(&self) -> bool {
        self.has_more
    }
}

impl TryFrom<UncheckedOpenedConversation> for OpenedConversation {
    type Error = OpenedConversationError;

    fn try_from(unchecked: UncheckedOpenedConversation) -> Result<Self, Self::Error> {
        Self::new(unchecked.id, unchecked.exchanges, unchecked.has_more)
    }
}

fn alerts_unseen<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    match u8::deserialize(deserializer)? {
        count if count <= MAX_ALERTS_UNSEEN => Ok(count),
        count => Err(serde::de::Error::custom(format_args!(
            "at most {MAX_ALERTS_UNSEEN} unseen alerts are counted, not {count}"
        ))),
    }
}

/// One result of a web search. Its texts are a stranger's: they are shown as
/// text, never as markup.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SearchResult {
    pub title: String,
    /// The host it is on. A name to read, not an address to open.
    pub site: String,
    /// Empty when the search engine gave none.
    pub text: String,
    /// Whether Jarvis's `/picture` route may have a picture of it. Where that
    /// picture is on the internet never travels in these messages.
    pub picture: bool,
}

/// What a web search found, best first. Within its limits by construction;
/// decoding checks them too.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedSearchPanel")]
pub struct SearchPanel {
    /// Names this search in the address of its pictures. Another search has
    /// another one, also after Jarvis starts again: a browser may show the
    /// picture it had at an address before.
    id: u64,
    results: Vec<SearchResult>,
}

/// Search results as they arrive, before their limits are checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedSearchPanel {
    id: u64,
    results: Vec<SearchResult>,
}

/// Why results are not a Panel. `result` counts from 1.
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum SearchPanelError {
    #[error(
        "a search Panel shows {MIN_SEARCH_RESULTS} to {MAX_SEARCH_RESULTS} results, not {results}"
    )]
    ResultCount { results: usize },
    #[error(
        "result {result}: a title has at most {MAX_SEARCH_TITLE_CHARS} characters, not {chars}"
    )]
    TitleTooLong { result: usize, chars: usize },
    #[error("result {result}: a site has at most {MAX_SEARCH_SITE_CHARS} characters, not {chars}")]
    SiteTooLong { result: usize, chars: usize },
    #[error("result {result}: a text has at most {MAX_SEARCH_TEXT_CHARS} characters, not {chars}")]
    TextTooLong { result: usize, chars: usize },
}

impl SearchPanel {
    pub fn new(id: u64, results: Vec<SearchResult>) -> Result<Self, SearchPanelError> {
        if !(MIN_SEARCH_RESULTS..=MAX_SEARCH_RESULTS).contains(&results.len()) {
            return Err(SearchPanelError::ResultCount {
                results: results.len(),
            });
        }
        for (content, result) in results.iter().zip(1..) {
            if let Some(chars) = over_limit(&content.title, MAX_SEARCH_TITLE_CHARS) {
                return Err(SearchPanelError::TitleTooLong { result, chars });
            }
            if let Some(chars) = over_limit(&content.site, MAX_SEARCH_SITE_CHARS) {
                return Err(SearchPanelError::SiteTooLong { result, chars });
            }
            if let Some(chars) = over_limit(&content.text, MAX_SEARCH_TEXT_CHARS) {
                return Err(SearchPanelError::TextTooLong { result, chars });
            }
        }
        Ok(Self { id, results })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn results(&self) -> &[SearchResult] {
        &self.results
    }
}

impl TryFrom<UncheckedSearchPanel> for SearchPanel {
    type Error = SearchPanelError;

    fn try_from(unchecked: UncheckedSearchPanel) -> Result<Self, Self::Error> {
        Self::new(unchecked.id, unchecked.results)
    }
}

/// A value that may be left out, but not sent as `null`.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Whether a service answered its last health check. On the wire: `"up"` or `"down"`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceHealth {
    Up,
    Down,
}

/// The space on one filesystem, in bytes. Both numbers come together or not at
/// all, so a message never carries half a reading. On the wire:
/// `{"available_bytes":207517036544,"total_bytes":251416899584}`, both keys
/// required, no others allowed.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StorageUsage {
    pub available_bytes: u64,
    pub total_bytes: u64,
}

/// Reads a `storage` value that is present: a JSON `null` is invalid, not "unknown".
/// Unknown is the key being absent.
fn present_storage<'de, D>(deserializer: D) -> Result<Option<StorageUsage>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    StorageUsage::deserialize(deserializer).map(Some)
}

/// The nightly copies of one thing, as the copies themselves show (observability
/// 03). On the wire, one of:
///
/// ```text
/// {"state":"fine","last":"Today, 3:30 AM","copies":12}
/// {"state":"old","last":"Monday 28 December, 3:30 AM","copies":12}
/// {"state":"none","copies":0}
/// {"state":"unreadable"}
/// ```
///
/// A state carries exactly the keys shown. `last` is Jarvis's words, at most
/// [`MAX_BACKUP_LAST_CHARS`] characters, and `copies` at most
/// [`MAX_BACKUP_COPIES`]; decoding checks both.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum BackupCopies {
    /// The newest copy is recent.
    Fine {
        #[serde(deserialize_with = "backup_last")]
        last: String,
        #[serde(deserialize_with = "backup_copies")]
        copies: u8,
    },
    /// The newest copy is older than it should be.
    Old {
        #[serde(deserialize_with = "backup_last")]
        last: String,
        #[serde(deserialize_with = "backup_copies")]
        copies: u8,
    },
    /// No copy yet. `copies` is 0.
    #[serde(rename = "none")]
    Missing {
        #[serde(deserialize_with = "no_copies")]
        copies: u8,
    },
    /// The disk is gone or does not answer.
    Unreadable {},
}

fn backup_last<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let last = String::deserialize(deserializer)?;
    match over_limit(&last, MAX_BACKUP_LAST_CHARS) {
        Some(chars) => Err(serde::de::Error::custom(format_args!(
            "`last` has at most {MAX_BACKUP_LAST_CHARS} characters, not {chars}"
        ))),
        None => Ok(last),
    }
}

fn backup_copies<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    match u8::deserialize(deserializer)? {
        copies if copies <= MAX_BACKUP_COPIES => Ok(copies),
        copies => Err(serde::de::Error::custom(format_args!(
            "at most {MAX_BACKUP_COPIES} copies are counted, not {copies}"
        ))),
    }
}

fn no_copies<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u8, D::Error> {
    match u8::deserialize(deserializer)? {
        0 => Ok(0),
        copies => Err(serde::de::Error::custom(format_args!(
            "with no copy yet there are 0 copies, not {copies}"
        ))),
    }
}

/// The copies of Jarvis's database and of Darren's private files. On the wire:
/// `{"database":{...},"files":{...}}`, both required (see [`BackupCopies`]).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BackupStatus {
    pub database: BackupCopies,
    pub files: BackupCopies,
}

/// Where a timer is. On the wire: `"pending"` (heard but waiting for a yes),
/// `"running"` or `"ended"`. A cancelled timer is not on the wire: it is simply
/// absent from the list.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerState {
    Pending,
    Running,
    Ended,
}

/// One timer on the screen, with a label within [`MAX_TIMER_LABEL_CHARS`] by
/// construction. Decoding checks the limit too. On the wire, with `label`
/// omitted when there is none:
///
/// ```text
/// {"id":3,"label":"Time to sleep","ends_at_ms":1763830800000,"state":"running"}
/// ```
///
/// The id is a `u64`, so a negative id never decodes. It is Jarvis's stored id,
/// which the UI sends back unchanged.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(try_from = "UncheckedTimer")]
pub struct Timer {
    id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    /// Unix milliseconds.
    ends_at_ms: u64,
    state: TimerState,
}

/// A timer as it arrives, before its label is checked.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UncheckedTimer {
    id: u64,
    #[serde(default, deserialize_with = "present_text")]
    label: Option<String>,
    ends_at_ms: u64,
    state: TimerState,
}

/// Reads an optional text that is present: a JSON `null` is invalid. No text is
/// the key being absent.
fn present_text<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    String::deserialize(deserializer).map(Some)
}

/// A timer label over [`MAX_TIMER_LABEL_CHARS`].
#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
#[error("a timer label has at most {MAX_TIMER_LABEL_CHARS} characters, not {chars}")]
pub struct TimerLabelTooLong {
    pub chars: usize,
}

impl Timer {
    pub fn new(
        id: u64,
        label: Option<String>,
        ends_at_ms: u64,
        state: TimerState,
    ) -> Result<Self, TimerLabelTooLong> {
        if let Some(chars) = label
            .as_deref()
            .and_then(|text| over_limit(text, MAX_TIMER_LABEL_CHARS))
        {
            return Err(TimerLabelTooLong { chars });
        }
        Ok(Self {
            id,
            label,
            ends_at_ms,
            state,
        })
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// When the timer ends, in unix milliseconds.
    pub fn ends_at_ms(&self) -> u64 {
        self.ends_at_ms
    }

    pub fn state(&self) -> TimerState {
        self.state
    }
}

impl TryFrom<UncheckedTimer> for Timer {
    type Error = TimerLabelTooLong;

    fn try_from(unchecked: UncheckedTimer) -> Result<Self, Self::Error> {
        Self::new(
            unchecked.id,
            unchecked.label,
            unchecked.ends_at_ms,
            unchecked.state,
        )
    }
}

/// Jarvis to the orb.
///
/// ```text
/// {"type":"state","state":"thinking"}
/// {"type":"level","level":0.25,"source":"mic"}
/// {"type":"show_panel","panel":"stats"}
/// {"type":"show_panel","panel":"camera"}
/// {"type":"show_built_panel","title":"Shopping","parts":[{"kind":"list","title":"To buy","items":["milk","eggs"]},{"kind":"gauge","source":"cpu"}]}
/// {"type":"show_calendar","view":"list","title":"Today","days":[{"label":"Today","events":[{"time":"2:00 PM to 3:00 PM","title":"Dentist","place":"Gurney Plaza","next":true}]}],"has_more":false}
/// {"type":"show_calendar","view":"ring","title":"This week","days":[{"label":"Today","events":[{"time":"All day","title":"Busy","next":false}]},{"label":"Tomorrow","events":[]}],"has_more":false}
/// {"type":"show_month","month":"2026-12","title":"December 2026","previous":"2026-11","next":"2027-01","blanks":1,"known_days":31,"days":[{"label":"Tuesday 1 December","today":false,"total":0,"events":[]},...]}
/// {"type":"month_refused","month":"2027-01","reason":"I can't reach your calendar."}
/// {"type":"show_board","as_of":"Files of 29 December","todo":{"total":1,"cards":[{"id":"panel-touch","area":"Planned","title":"Touching the Panels","note":"Not planned in detail yet","checks":[],"met":0,"total":0}]},"doing":{"total":0,"cards":[]},"waiting":{"total":0,"cards":[]},"done":{"total":0,"cards":[]},"bin":{"total":0,"cards":[]}}
/// {"type":"board_refused","card":"work-board/02-the-board-on-the-screen","reason":"Not done yet. 2 checks are still open."}
/// {"type":"show_activity","today":{"answers":1,"failed":0,"average_ms":3400},"answers":[{"id":491,"day":"Today","time":"2:31 PM","kind":"question","outcome":"answered","asked":"What time is it?","replied":"Half past two, sir.","total_ms":3400,"steps":[{"kind":"model","ms":1200}]}]}
/// {"type":"show_memory","facts":[{"id":13,"text":"The user has a job.","origin":"noted","day":"29 December"}],"removed":{"id":16,"text":"The user is weak."}}
/// {"type":"memory_refused","reason":"The list is full. Forget something first."}
/// {"type":"show_alerts","alerts":[{"kind":"event","text":"Dentist, 2:00 PM","day":"Today","time":"1:30 PM","new":true}],"has_more":false}
/// {"type":"alerts_unseen","count":2}
/// {"type":"internet","gone":true}
/// {"type":"show_conversations","conversations":[{"id":41,"title":"what should i pack for korea","day":"Yesterday","time":"9:12 PM","present":false}],"total":1,"removed":{"kind":"all","count":118}}
/// {"type":"show_conversation","id":41,"exchanges":[{"asked":"what should i pack for korea","replied":"A warm coat, sir."}],"has_more":false}
/// {"type":"conversation_refused","id":41,"reason":"That conversation is gone."}
/// {"type":"conversation_refused","reason":"I cannot save that right now."}
/// {"type":"show_search","id":1767100000000,"results":[{"title":"Things to do in Seoul","site":"visitkorea.or.kr","text":"Palaces, markets and food.","picture":true}]}
/// {"type":"hide_panel"}
/// {"type":"timers","timers":[{"id":3,"label":"Time to sleep","ends_at_ms":1763830800000,"state":"running"}]}
/// {"type":"wake_word","status":"on"}
/// {"type":"stats","cpu_percent":12.5,"temperature_c":55.0,"ram_used_bytes":2,"ram_total_bytes":8,"storage":{"available_bytes":207517036544,"total_bytes":251416899584},"llama":"up","bge":"down"}
/// {"type":"stats","cpu_percent":12.5,"ram_used_bytes":2,"ram_total_bytes":8,"llama":"up","bge":"up","backup":{"database":{"state":"fine","last":"Today, 3:30 AM","copies":12},"files":{"state":"none","copies":0}},"disk":{"available_bytes":970662608896,"total_bytes":983349346304}}
/// ```
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ToOrb {
    /// Sent on every state change.
    State { state: OrbState },
    /// Sent about 30 times a second while there is something to hear.
    Level { level: Level, source: LevelSource },
    /// Opens a panel over the orb. Never `PanelName::Built`,
    /// `PanelName::Calendar`, `PanelName::Board`, `PanelName::Activity`,
    /// `PanelName::Memory`, `PanelName::Alerts`, `PanelName::Conversations` or
    /// `PanelName::Search`: those open with the message that carries their content.
    ShowPanel { panel: PanelName },
    /// Opens a built Panel over the orb, replacing any panel: its title and
    /// parts and the "show" in one message. `HidePanel` closes it.
    ShowBuiltPanel(BuiltPanel),
    /// Opens a calendar Panel over the orb, replacing any panel, with its events
    /// in the same message. `HidePanel` closes it.
    ShowCalendar(CalendarPanel),
    /// The calendar as a whole month, replacing any panel. `HidePanel` closes
    /// it. While the calendar shows, it is the turn to another month.
    ShowMonth(MonthPanel),
    /// Another month could not be read: why, as a sentence. The one on the
    /// screen stays.
    MonthRefused {
        month: CalendarMonth,
        #[serde(deserialize_with = "refusal_reason::<_, MAX_CALENDAR_REASON_CHARS>")]
        reason: String,
    },
    /// Opens the work board over the orb, replacing any panel, with its cards in
    /// the same message. `HidePanel` closes it. While the board shows, it is an
    /// update of it.
    ShowBoard(BoardPanel),
    /// A move or a tick was not taken: why, as a sentence.
    BoardRefused {
        card: BoardCardId,
        #[serde(deserialize_with = "refusal_reason::<_, MAX_BOARD_REASON_CHARS>")]
        reason: String,
    },
    /// Opens the activity page over the orb, replacing any panel, with the
    /// answers as they were when it was asked for. `HidePanel` closes it.
    ShowActivity(ActivityPanel),
    /// Opens the Memory page over the orb, replacing any panel, with the facts
    /// in the same message. `HidePanel` closes it. While the page shows, it is
    /// an update of it.
    ShowMemory(MemoryPanel),
    /// A fact was not deleted or put back: why, as a sentence. The list on the
    /// screen stays.
    MemoryRefused {
        #[serde(deserialize_with = "refusal_reason::<_, MAX_MEMORY_REASON_CHARS>")]
        reason: String,
    },
    /// Opens the Alerts page over the orb, replacing any panel, with what Jarvis
    /// told by himself. `HidePanel` closes it. While the page shows, it is an
    /// update of it.
    ShowAlerts(AlertsPanel),
    /// How many alerts are not seen, for the menu's button: sent when the UI
    /// connects and at every change.
    AlertsUnseen {
        #[serde(deserialize_with = "alerts_unseen")]
        count: u8,
    },
    /// Whether the internet is proven gone for long enough to be told (offline
    /// 02), for a sign on the screen: sent at every change, and when the UI
    /// connects once there has been one. `false` is no proof of internet. Never
    /// sent when nothing that is set up needs it.
    Internet { gone: bool },
    /// Opens the conversations page over the orb, replacing any panel, with the
    /// list as it was when it was asked for. `HidePanel` closes it. With one that
    /// was removed, or in answer to a delete or an undo, it is an update of the
    /// page that shows.
    ShowConversations(ConversationsPanel),
    /// Opens one conversation on the page that shows. It opens no page.
    ShowConversation(OpenedConversation),
    /// A conversation could not be opened, carried on, deleted or put back: why,
    /// as a sentence. The list on the screen stays.
    ConversationRefused {
        /// Absent for a delete or an undo of all of them.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        id: Option<u64>,
        #[serde(deserialize_with = "refusal_reason::<_, MAX_CONVERSATION_REASON_CHARS>")]
        reason: String,
    },
    /// Opens what a web search found over the orb, replacing any panel.
    /// `HidePanel` closes it. The pictures do not travel in this message: the UI
    /// loads them from Jarvis's `/picture` route while this panel shows.
    ShowSearch(SearchPanel),
    /// Closes whatever panel is open.
    HidePanel {},
    /// Every timer to show, sent on every change and when the UI connects. An
    /// empty list clears the strip.
    Timers { timers: Vec<Timer> },
    /// Whether Jarvis listens for his name (wake-word 05): sent when the UI
    /// connects, at every change and in answer to every
    /// [`FromOrb::SetWakeWord`]. Never sent when listening for the name is not
    /// set up, so the UI shows no button until one arrives.
    WakeWord { status: WakeWordStatus },
    /// A reading of the Pi's health. A missing temperature sensor is an absent
    /// `temperature_c`, and an unreadable filesystem an absent `storage`, never 0.
    /// `backup` is absent where no backup is set up, and until the first read of
    /// the copies since Jarvis started has ended. After that it is in every
    /// message, from the newest read that has ended. `disk`, the space on the disk the database's copies
    /// are on, is absent with it and whenever that disk cannot be read.
    Stats {
        cpu_percent: CpuPercent,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        temperature_c: Option<f32>,
        ram_used_bytes: u64,
        ram_total_bytes: u64,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present_storage"
        )]
        storage: Option<StorageUsage>,
        llama: ServiceHealth,
        bge: ServiceHealth,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        backup: Option<BackupStatus>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "present"
        )]
        disk: Option<StorageUsage>,
    },
}

/// The orb to Jarvis.
///
/// ```text
/// {"type":"tap"}
/// {"type":"panel_touched"}
/// {"type":"open_panel","panel":"calendar"}
/// {"type":"open_panel","panel":"calendar_week"}
/// {"type":"open_panel","panel":"activity"}
/// {"type":"open_panel","panel":"alerts"}
/// {"type":"open_panel","panel":"conversations"}
/// {"type":"open_month","month":"2027-01"}
/// {"type":"open_conversation","id":41}
/// {"type":"continue_conversation","id":41}
/// {"type":"delete_conversation","id":41}
/// {"type":"restore_conversation","id":41}
/// {"type":"delete_all_conversations"}
/// {"type":"restore_all_conversations"}
/// {"type":"cancel_timer","id":3}
/// {"type":"move_card","card":"work-board/02-the-board-on-the-screen","to":"doing"}
/// {"type":"tick_check","card":"work-board/02-the-board-on-the-screen","number":3,"met":true}
/// {"type":"forget_fact","id":16}
/// {"type":"restore_fact","id":16}
/// {"type":"set_wake_word","on":false}
/// ```
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FromOrb {
    /// The screen was tapped. It carries nothing: Jarvis decides what a tap
    /// means from its own state.
    Tap {},
    /// Darren tapped outside the open panel, and the orb closed it.
    PanelClosed {},
    /// Darren touched the open panel, or used it by key, so its time starts
    /// again (calendar 07).
    PanelTouched {},
    /// Darren tapped a Panel on the menu (panel-touch 01). Jarvis reads its
    /// content and opens it, so the UI shows nothing until it is told to.
    OpenPanel { panel: MenuPanel },
    /// Darren tapped "New conversation" on the menu. Jarvis ends the one there is
    /// and says so; nothing comes back.
    NewConversation {},
    /// Darren turned to another month. Answered with [`ToOrb::ShowMonth`] or
    /// [`ToOrb::MonthRefused`] while the calendar shows, and not at all for a
    /// month that cannot be opened.
    OpenMonth { month: CalendarMonth },
    /// Darren tapped a conversation on its page. Jarvis checks the id against his
    /// own storage, and answers with [`ToOrb::ShowConversation`] or
    /// [`ToOrb::ConversationRefused`] while the page shows.
    OpenConversation { id: u64 },
    /// Darren tapped "Continue" on an open conversation. Jarvis ends what runs and
    /// carries it on, and then closes the page, or answers with
    /// [`ToOrb::ConversationRefused`].
    ContinueConversation { id: u64 },
    /// Darren tapped the bin of an open conversation. Answered with
    /// [`ToOrb::ShowConversations`] or [`ToOrb::ConversationRefused`] while the
    /// page shows.
    DeleteConversation { id: u64 },
    /// Darren tapped "Undo". Answered like a delete.
    RestoreConversation { id: u64 },
    /// Darren tapped "Delete all" and then confirmed it (sessions 08). Answered
    /// like a delete.
    DeleteAllConversations {},
    /// Darren tapped "Undo" after a delete of all of them. Answered like a delete.
    RestoreAllConversations {},
    /// Darren tapped a timer's cancel (or an ended row). Jarvis checks the id
    /// against its own storage; the UI decides nothing.
    CancelTimer { id: u64 },
    /// Darren answered yes to a pending timer.
    ConfirmTimer { id: u64 },
    /// Darren answered no to a pending timer.
    RejectTimer { id: u64 },
    /// Darren moved a card of the board. Jarvis answers with the new board or
    /// with [`ToOrb::BoardRefused`].
    MoveCard {
        card: BoardCardId,
        to: BoardColumnName,
    },
    /// Darren ticked or unticked a check. `met` is what he wants it to be, so
    /// sending it twice does no harm. Answered like a move.
    TickCheck {
        card: BoardCardId,
        number: NonZeroU32,
        met: bool,
    },
    /// Darren tapped a fact's delete button. Jarvis checks the id against its
    /// own storage, and answers with [`ToOrb::ShowMemory`] or
    /// [`ToOrb::MemoryRefused`].
    ForgetFact { id: u64 },
    /// Darren tapped "Undo". Answered like a delete.
    RestoreFact { id: u64 },
    /// Darren tapped the microphone button. `on` is what he wants, so sending
    /// it twice does no harm. Answered with [`ToOrb::WakeWord`] even when
    /// nothing changed.
    SetWakeWord { on: bool },
}

/// Whether Jarvis listens for his name. On the wire: `"on"`, `"off"` or
/// `"failed"`.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeWordStatus {
    /// The microphone is kept open and the name is listened for.
    On,
    /// Switched off: nothing keeps the microphone open.
    Off,
    /// Wanted on, but the detector or the recorder does not work.
    Failed,
}

/// A Panel the menu can open: each one Jarvis can fill without being told more.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuPanel {
    Stats,
    Camera,
    /// This month (calendar 08).
    Calendar,
    /// The ring of the coming week (calendar 07).
    CalendarWeek,
    Board,
    /// The latest answers and their steps (observability 02).
    Activity,
    /// The facts Jarvis holds (memory-quality 11).
    Memory,
    /// What Jarvis told by himself (speaks-first 07).
    Alerts,
    /// The past conversations (sessions 02).
    Conversations,
}

fn refusal_reason<'de, D: serde::Deserializer<'de>, const LIMIT: usize>(
    deserializer: D,
) -> Result<String, D::Error> {
    let reason = String::deserialize(deserializer)?;
    match over_limit(&reason, LIMIT) {
        Some(chars) => Err(serde::de::Error::custom(format_args!(
            "a reason has at most {LIMIT} characters, not {chars}"
        ))),
        None => Ok(reason),
    }
}

#[derive(Debug, Error)]
pub enum ProtocolError {
    #[error("line is {len} bytes, over the limit of {limit}")]
    LineTooLong { len: usize, limit: usize },
    #[error("line is not a valid message")]
    Invalid(#[from] serde_json::Error),
}

impl ToOrb {
    /// The message as one line, ending in `\n`, at most [`MAX_TO_ORB_LINE_BYTES`].
    pub fn encode(&self) -> Result<String, ProtocolError> {
        encode_line(self, MAX_TO_ORB_LINE_BYTES)
    }

    /// Reads one line, with or without its `\n`.
    pub fn decode(line: &str) -> Result<Self, ProtocolError> {
        decode_line(line, MAX_TO_ORB_LINE_BYTES)
    }
}

impl FromOrb {
    /// The message as one line, ending in `\n`, at most [`MAX_LINE_BYTES`].
    pub fn encode(&self) -> Result<String, ProtocolError> {
        encode_line(self, MAX_LINE_BYTES)
    }

    /// Reads one line, with or without its `\n`.
    pub fn decode(line: &str) -> Result<Self, ProtocolError> {
        decode_line(line, MAX_LINE_BYTES)
    }
}

fn encode_line<T: Serialize>(message: &T, limit: usize) -> Result<String, ProtocolError> {
    let mut line = serde_json::to_string(message)?;
    if line.len() > limit {
        return Err(ProtocolError::LineTooLong {
            len: line.len(),
            limit,
        });
    }
    line.push('\n');
    Ok(line)
}

fn decode_line<T: DeserializeOwned>(line: &str, limit: usize) -> Result<T, ProtocolError> {
    let line = line.strip_suffix('\n').unwrap_or(line);
    // Checked before parsing, so an oversized line costs no parse.
    if line.len() > limit {
        return Err(ProtocolError::LineTooLong {
            len: line.len(),
            limit,
        });
    }
    Ok(serde_json::from_str(line)?)
}
