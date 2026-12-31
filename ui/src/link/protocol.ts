/**
 * The wire format of `crates/orb-protocol` (the one message contract), as
 * TypeScript types. Each WebSocket text message is one JSON object.
 *
 * Jarvis to the UI (ToOrb):
 *   {"type":"state","state":"thinking"}
 *   {"type":"level","level":0.25,"source":"mic"}
 *   {"type":"show_panel","panel":"stats"}
 *   {"type":"show_panel","panel":"camera"}
 *   {"type":"show_built_panel","title":"Shopping","parts":[{"kind":"list","title":"To buy","items":["milk","eggs"]},
 *    {"kind":"gauge","source":"cpu"}]}
 *   {"type":"show_calendar","view":"list","title":"This week","days":[{"label":"Today","events":[{"time":"2:00 PM to 3:00 PM",
 *    "title":"Dentist","place":"Gurney Plaza","next":true}]}],"has_more":false}   (or "view":"ring")
 *   {"type":"show_month","month":"2026-12","title":"December 2026","previous":"2026-11","next":"2027-01","blanks":1,"known_days":31,
 *    "days":[{"label":"Tuesday 1 December","today":false,"total":0,"events":[]}, ... ]}
 *   {"type":"month_refused","month":"2027-01","reason":"I can't reach your calendar."}
 *   {"type":"show_board","as_of":"Files of 29 December","todo":{"total":1,"cards":[{"id":"timers/11-rename","area":"Timers 11",
 *    "title":"Rename a timer","note":"after the deploy","goal":"A timer can get another name.",
 *    "checks":[{"number":2,"text":"It shows at once","met":false}],"met":0,"total":1}]},
 *    "doing":{"total":0,"cards":[]},"waiting":{"total":0,"cards":[]},"done":{"total":0,"cards":[]},"bin":{"total":0,"cards":[]}}
 *   {"type":"show_activity","today":{"answers":12,"failed":1,"average_ms":3400},"answers":[{"id":491,"day":"Today","time":"2:31 PM",
 *    "kind":"question","outcome":"answered","asked":"What do I have on Friday?","replied":"Two events, sir.","total_ms":8727,"first_sound_ms":9100,
 *    "steps":[{"kind":"model","ms":1200},{"kind":"tool","name":"Calendar","ms":5000,"outcome":"done"}]}]}   (a code question also has "code")
 *   {"type":"show_memory","facts":[{"id":13,"text":"The user has a job.","origin":"noted","day":"29 December"}],
 *    "removed":{"id":16,"text":"The user is weak."}}   ("origin" is also "told"; "removed" only while it can be put back)
 *   {"type":"memory_refused","reason":"The list is full."}
 *   {"type":"show_alerts","alerts":[{"kind":"event","text":"Dentist, 2:00 PM","day":"Today","time":"1:30 PM","new":true}],
 *    "has_more":false}   ("kind" is also "summary", "timer" and "notice")
 *   {"type":"alerts_unseen","count":2}
 *   {"type":"internet","gone":true}
 *   {"type":"show_conversations","conversations":[{"id":41,"title":"what should i pack for korea","day":"Yesterday",
 *    "time":"9:12 PM","present":false}],"total":118,"removed":{"kind":"one","id":40,"title":"are you there"}}   ("removed" is also
 *    {"kind":"all","count":118}, and there only while it can be put back)
 *   {"type":"show_conversation","id":41,"exchanges":[{"asked":"what should i pack for korea","replied":"A warm coat, sir."}],
 *    "has_more":false}   (without "asked" when Jarvis spoke up by himself, without "replied" when there was no answer)
 *   {"type":"conversation_refused","id":41,"reason":"That conversation is gone."}   (without "id" when it is about all of them)
 *   {"type":"show_search","id":1767100000000,"results":[{"title":"Things to do in Seoul","site":"visitkorea.or.kr",
 *    "text":"Palaces, markets and food.","picture":true}]}
 *   {"type":"board_refused","card":"timers/11-rename","reason":"Not done yet. 1 check is still open."}
 *   {"type":"hide_panel"}
 *   {"type":"timers","timers":[{"id":3,"label":"Time to sleep","ends_at_ms":1763830800000,"state":"running"}]}
 *   {"type":"wake_word","status":"on"}   (also "off" and "failed")
 *   {"type":"stats","cpu_percent":12.5,"temperature_c":55.0,"ram_used_bytes":2,"ram_total_bytes":8,
 *    "storage":{"available_bytes":207517036544,"total_bytes":251416899584},"llama":"up","bge":"down",
 *    "backup":{"database":{"state":"fine","last":"Today, 3:30 AM","copies":12},"files":{"state":"unreadable"}},
 *    "disk":{"available_bytes":970662608896,"total_bytes":983349346304}}
 *    ("state" is also "old", and "none", which has no "last"; "backup" and "disk" only where Jarvis has a backup disk)
 * The UI to Jarvis (FromOrb):
 *   {"type":"tap"}
 *   {"type":"open_panel","panel":"board"}   (also "stats", "camera", "activity", "memory", "alerts", "conversations", "calendar" and "calendar_week")
 *   {"type":"new_conversation"}
 *   {"type":"open_month","month":"2027-01"}
 *   {"type":"open_conversation","id":41}   (also "continue_conversation", "delete_conversation" and "restore_conversation")
 *   {"type":"delete_all_conversations"}   (also "restore_all_conversations")
 *   {"type":"panel_closed"}
 *   {"type":"panel_touched"}
 *   {"type":"cancel_timer","id":3}   (also "confirm_timer" and "reject_timer")
 *   {"type":"move_card","card":"timers/11-rename","to":"doing"}   (also "todo", "waiting", "done" and "bin")
 *   {"type":"tick_check","card":"timers/11-rename","number":2,"met":true}
 *   {"type":"set_wake_word","on":false}
 *   {"type":"forget_fact","id":16}   (also "restore_fact")
 *
 * Parsing is as strict as the Rust decoder (`deny_unknown_fields`, `CpuPercent`,
 * the built Panel's, the calendar's, the board's, the activity's, the memory's, the alerts', the conversations' and the search's limits): anything else parses to `null` and is ignored.
 */

/** What Jarvis is doing. Mirrors `orb_protocol::OrbState`. */
export type OrbState = 'idle' | 'listening' | 'transcribing' | 'thinking' | 'speaking';

/** Whose loudness a level is. Mirrors `orb_protocol::LevelSource`. */
export type LevelSource = 'speech' | 'mic';

/**
 * A Panel the UI can show. Mirrors `orb_protocol::PanelName`. The camera's
 * picture does not come over the WebSocket: the camera Panel loads it from
 * Jarvis's `/camera` route. A built Panel, the calendar, the board, the activity, the memory, the alerts, the conversations and a search open with
 * `show_built_panel`, `show_calendar` or `show_month`, `show_board`, `show_activity`, `show_memory`, `show_alerts`, `show_conversations` and `show_search`, which carry their content, never by name.
 */
export type PanelName = 'stats' | 'camera' | 'built' | 'calendar' | 'board' | 'activity' | 'memory' | 'alerts' | 'conversations' | 'search';

/** A Panel a `show_panel` message may name: every Panel that needs no content. */
export type NamedPanel = Exclude<PanelName, 'built' | 'calendar' | 'board' | 'activity' | 'memory' | 'alerts' | 'conversations' | 'search'>;

/**
 * What a button can ask for: every Panel but a built one, which only the model
 * makes, and a search, which needs a question. The calendar opens at this month, `calendar_week` at the ring of the
 * coming week. Mirrors `orb_protocol::MenuPanel`.
 */
export type MenuPanel = Exclude<PanelName, 'built' | 'search'> | 'calendar_week';

/** A live figure a gauge shows, filled from the latest Stats. Mirrors `orb_protocol::GaugeSource`. */
export type GaugeSource = 'cpu' | 'temperature' | 'ram' | 'storage' | 'llama' | 'bge';

/** One part of a built Panel: the Catalog. Mirrors `orb_protocol::PanelPart`. Text is shown as text, never as markup. */
export type PanelPart =
  | { readonly kind: 'card'; readonly title: string; readonly text: string }
  | { readonly kind: 'list'; readonly title: string; readonly items: readonly string[] }
  | { readonly kind: 'gauge'; readonly source: GaugeSource };

/** A Panel the model built, within the limits below. Mirrors `orb_protocol::BuiltPanel`. */
export interface BuiltPanel {
  readonly title: string;
  readonly parts: readonly PanelPart[];
}

/** The most characters in a built Panel's title. Mirrors `MAX_PANEL_TITLE_CHARS`. */
export const MAX_PANEL_TITLE_CHARS = 40;
/** The fewest and most parts of a built Panel. Mirror `MIN_PANEL_PARTS` and `MAX_PANEL_PARTS`. */
export const MIN_PANEL_PARTS = 1;
export const MAX_PANEL_PARTS = 4;
/** The fewest and most items in a list part. Mirror `MIN_LIST_ITEMS` and `MAX_LIST_ITEMS`. */
export const MIN_LIST_ITEMS = 1;
export const MAX_LIST_ITEMS = 8;
/** The most characters in a card's title or text, a list's title, or one item. Mirrors `MAX_PART_TEXT_CHARS`. */
export const MAX_PART_TEXT_CHARS = 120;

/**
 * One event of the calendar Panel. Mirrors `orb_protocol::CalendarEvent`. The
 * title and the place may be a stranger's words: shown as text, never as markup.
 */
export interface CalendarEvent {
  /** In Jarvis's words, e.g. "2:00 PM to 3:00 PM" or "All day". */
  readonly time: string;
  readonly title: string;
  /** `null` when Jarvis sent no place (the wire omits the key). */
  readonly place: string | null;
  /** Whether this is the event that comes next. */
  readonly next: boolean;
}

/** One day of the calendar Panel. No events means nothing is planned. Mirrors `orb_protocol::CalendarDay`. */
export interface CalendarDay {
  readonly label: string;
  readonly events: readonly CalendarEvent[];
}

/** How the days are laid out: under each other, or on a ring that turns. Mirrors `orb_protocol::CalendarView`. */
export type CalendarView = 'list' | 'ring';

/** Calendar events by day, within the limits below. Mirrors `orb_protocol::CalendarPanel`. */
export interface CalendarPanel {
  readonly view: CalendarView;
  readonly title: string;
  readonly days: readonly CalendarDay[];
  /** Whether some events are not shown. */
  readonly hasMore: boolean;
}

/** The most characters in a calendar's title. Mirrors `MAX_CALENDAR_TITLE_CHARS`. */
export const MAX_CALENDAR_TITLE_CHARS = 40;
/** The fewest and most days of a calendar. Mirror `MIN_CALENDAR_DAYS` and `MAX_CALENDAR_DAYS`. */
export const MIN_CALENDAR_DAYS = 1;
export const MAX_CALENDAR_DAYS = 8;
/** The most events of a list, over all its days. Mirrors `MAX_CALENDAR_EVENTS`. */
export const MAX_CALENDAR_EVENTS = 8;
/** The most events of a ring: one over several days counts on each of them. Mirrors `MAX_RING_EVENTS`. */
export const MAX_RING_EVENTS = 16;
/** The most characters in a day's label or an event's time. Mirrors `MAX_CALENDAR_LABEL_CHARS`. */
export const MAX_CALENDAR_LABEL_CHARS = 40;
/** The most characters in an event's title or place. Mirrors `MAX_CALENDAR_TEXT_CHARS`. */
export const MAX_CALENDAR_TEXT_CHARS = 120;

/** One day of a month. Mirrors `orb_protocol::MonthDay`. */
export interface MonthDay extends CalendarDay {
  readonly today: boolean;
  /** How many events are on the day, also those not sent. */
  readonly total: number;
}

/**
 * A whole month, within the limits below. Mirrors `orb_protocol::MonthPanel`.
 * Its events have no place. A month is named `YYYY-MM`, which goes back to
 * Jarvis as it came: the UI does no date arithmetic.
 */
export interface MonthPanel {
  readonly month: string;
  readonly title: string;
  /** The month before and the one after; `null` at the end of what can be opened (the wire omits the key). */
  readonly previous: string | null;
  readonly next: string | null;
  /** The empty places before the 1st: a week begins on Monday. */
  readonly blanks: number;
  /** How many days, from the 1st, were read in full. Nothing is known of a later one. */
  readonly knownDays: number;
  readonly days: readonly MonthDay[];
}

/** The fewest and most days of a month. Mirror `MIN_MONTH_DAYS` and `MAX_MONTH_DAYS`. */
export const MIN_MONTH_DAYS = 28;
export const MAX_MONTH_DAYS = 31;
/** The most empty places before the 1st. Mirrors `MAX_MONTH_BLANKS`. */
export const MAX_MONTH_BLANKS = 6;
/** The most events sent of one day of a month. Mirrors `MAX_MONTH_DAY_EVENTS`. */
export const MAX_MONTH_DAY_EVENTS = 8;
/** The most characters in why a month could not be read. Mirrors `MAX_CALENDAR_REASON_CHARS`. */
export const MAX_CALENDAR_REASON_CHARS = 120;

/** One acceptance criterion of a card. Mirrors `orb_protocol::BoardCheck`. */
export interface BoardCheck {
  /** Its place in its file, from 1. The checks come sorted, so the place in the list is not it. */
  readonly number: number;
  readonly text: string;
  readonly met: boolean;
}

/**
 * One card of the board: a ticket, or a spec that is planned. Mirrors
 * `orb_protocol::BoardCard`. Its texts come from files: shown as text, never as markup.
 */
export interface BoardCard {
  /** Names its file, e.g. `timers/11-rename`, or its epic for a planned spec. */
  readonly id: string;
  /** Where it belongs: the epic and the ticket's number, or "Planned". */
  readonly area: string;
  readonly title: string;
  /** `null` when Jarvis sent none (the wire omits the key), as `goal`. */
  readonly note: string | null;
  readonly goal: string | null;
  /** The first checks, open ones first. */
  readonly checks: readonly BoardCheck[];
  /** How many checks are met, and how many there are, also those not sent. */
  readonly met: number;
  readonly total: number;
}

/** One column of the board: its first cards, and how many it has in all. Mirrors `orb_protocol::BoardColumn`. */
export interface BoardColumn {
  readonly total: number;
  readonly cards: readonly BoardCard[];
}

/** Every place a card can be, in the order they stand on the screen. */
export const BOARD_PLACES = ['todo', 'doing', 'waiting', 'done', 'bin'] as const;

/** Where a card is on the board. Mirrors `orb_protocol::BoardColumnName`. */
export type BoardPlace = (typeof BOARD_PLACES)[number];

/** The work board, within the limits below. Mirrors `orb_protocol::BoardPanel`. */
export interface BoardPanel extends Readonly<Record<BoardPlace, BoardColumn>> {
  /** Of which day the board is, in Jarvis's words. */
  readonly asOf: string;
}

/** The most cards sent of one column, and of those that are done. Mirror `MAX_BOARD_CARDS` and `MAX_BOARD_DONE_CARDS`. */
export const MAX_BOARD_CARDS = 12;
export const MAX_DONE_CARDS = 100;
/** The most checks sent of one card. Mirrors `MAX_BOARD_CHECKS`. */
export const MAX_BOARD_CHECKS = 12;
/** The most characters in a card's id. Mirrors `MAX_BOARD_CARD_ID_CHARS`. */
export const MAX_CARD_ID_CHARS = 120;
/** The most characters in the reason of a refusal. Mirrors `MAX_BOARD_REASON_CHARS`. */
export const MAX_REFUSAL_CHARS = 120;
/** The most characters in each of the board's texts. Mirror the `MAX_BOARD_..._CHARS` of `orb_protocol`. */
export const MAX_BOARD_AS_OF_CHARS = 40;
export const MAX_BOARD_AREA_CHARS = 40;
export const MAX_BOARD_TITLE_CHARS = 90;
export const MAX_BOARD_NOTE_CHARS = 160;
export const MAX_BOARD_GOAL_CHARS = 400;
export const MAX_BOARD_CHECK_CHARS = 160;

/** What Jarvis answered: a question, a timer he spoke up for, or a question about his code. Mirrors `orb_protocol::ActivityKind`. */
export type AnswerKind = 'question' | 'reminder' | 'code';

/** How an answer ended. `stopped`: cut off or cancelled. Mirrors `orb_protocol::ActivityOutcome`. */
export type AnswerOutcome = 'answered' | 'failed' | 'stopped';

/** How a tool call ended. Mirrors `orb_protocol::ActivityToolOutcome`. */
export type ToolOutcome = 'done' | 'failed' | 'refused' | 'not_finished';

/**
 * One step of an answer, in the order they were taken. Mirrors
 * `orb_protocol::ActivityStep`. `ms` is `null` when it
 * was not measured (the wire omits the key), as every other number of the
 * activity that may be `null`; never 0 for "unknown".
 */
export type AnswerStep =
  | { readonly kind: 'memory' | 'model'; readonly ms: number | null }
  | {
      readonly kind: 'tool';
      /** A word Darren knows, never the tool's id. */
      readonly name: string;
      readonly ms: number | null;
      readonly outcome: ToolOutcome;
    };

/** What a code question sent out of the house. Mirrors `orb_protocol::ActivityCode`. */
export interface CodeRequest {
  readonly model: string;
  readonly requests: number;
  readonly inputTokens: number | null;
  readonly outputTokens: number | null;
  /** The first files it read, of the public repository. */
  readonly files: readonly string[];
  /** How many it read that are not in `files`. */
  readonly moreFiles: number;
}

/** One of Jarvis's answers. Mirrors `orb_protocol::ActivityAnswer`. What was said is anyone's words: shown as text, never as markup. */
export interface Answer {
  readonly id: number;
  /** When it was, in Jarvis's words, e.g. "Today" and "2:31 PM". */
  readonly day: string;
  readonly time: string;
  readonly kind: AnswerKind;
  readonly outcome: AnswerOutcome;
  /** What Darren said, or `null`: a reminder, or a conversation he had forgotten. */
  readonly asked: string | null;
  /** What Jarvis answered, line breaks and all, or `null`: he did not, or it was forgotten. */
  readonly replied: string | null;
  readonly totalMs: number | null;
  /** May be more than `totalMs`: speech is made after the answer. */
  readonly firstSoundMs: number | null;
  readonly steps: readonly AnswerStep[];
  /** Only of a code question, and `null` for one from before this was kept. */
  readonly code: CodeRequest | null;
}

/** Jarvis's latest answers, newest first, within the limits below. Mirrors `orb_protocol::ActivityPanel`. */
export interface ActivityPanel {
  readonly today: { readonly answers: number; readonly failed: number; readonly averageMs: number | null };
  readonly answers: readonly Answer[];
}

/** The most answers, steps of one answer, and files of one code question. Mirror the same names of `orb_protocol`, as those below. */
export const MAX_ACTIVITY_ANSWERS = 20;
export const MAX_ACTIVITY_STEPS = 6;
export const MAX_ACTIVITY_FILES = 12;
/** The most characters in what was asked, and in the reply. */
export const MAX_ACTIVITY_ASKED_CHARS = 500;
export const MAX_ACTIVITY_REPLIED_CHARS = 1000;
/** The most characters in a day, a time, or the name of a tool or a model; and in a file's path. */
export const MAX_ACTIVITY_LABEL_CHARS = 40;
export const MAX_ACTIVITY_FILE_CHARS = 120;

/** Whether Darren asked Jarvis to remember a fact, or Jarvis picked it up by himself. Mirrors `orb_protocol`, as all of the memory. */
export type FactOrigin = 'told' | 'noted';

/** One thing Jarvis remembers. Its text may be misheard, and is anyone's words: shown as text, never as markup. */
export interface Fact {
  readonly id: number;
  readonly text: string;
  readonly origin: FactOrigin;
  /** When he learned it, in his words, e.g. "29 December". */
  readonly day: string;
}

/** Everything Jarvis remembers of Darren, newest first, within the limits below. */
export interface MemoryPanel {
  readonly facts: readonly Fact[];
  /** The fact deleted last, while it can be put back; otherwise `null` (the wire omits the key). */
  readonly removed: Pick<Fact, 'id' | 'text'> | null;
}

/** The most facts, and the most characters in one, in its day, and in the reason of a refusal. */
export const MAX_FACTS = 400;
export const MAX_FACT_CHARS = 200;
export const MAX_FACT_DAY_CHARS = 40;
export const MAX_MEMORY_REASON_CHARS = 120;

/** What Jarvis told by himself: an event that was near, the summary of the day, a timer, or a notice such as "no internet". Mirrors `orb_protocol`, as all of the alerts. */
export type AlertKind = 'event' | 'summary' | 'timer' | 'notice';

/** One thing Jarvis told by himself. Its text may be a stranger's words: shown as text, never as markup. */
export interface Alert {
  readonly kind: AlertKind;
  readonly text: string;
  /** When he told it, in his words, e.g. "Today" and "1:30 PM". */
  readonly day: string;
  readonly time: string;
  /** Whether Darren had not seen it before this opening. */
  readonly isNew: boolean;
}

/** What Jarvis told by himself, newest first, within the limits below. */
export interface AlertsPanel {
  readonly alerts: readonly Alert[];
  /** Whether older ones are not sent. */
  readonly hasMore: boolean;
}

/** The most alerts, the most characters in the text of one and in its day or time (`MAX_ALERT_TEXT_CHARS` and `MAX_ALERT_WHEN_CHARS` of `orb_protocol`), and the highest number not seen. */
export const MAX_ALERTS = 50;
export const MAX_ALERT_CHARS = 200;
export const MAX_ALERT_LABEL_CHARS = 40;
export const MAX_ALERTS_UNSEEN = 99;

/** One conversation of the list. Mirrors `orb_protocol`, as all of the conversations. */
export interface Conversation {
  readonly id: number;
  /** The first sentence Darren said in it, as speech-to-text wrote it, on one line. */
  readonly title: string;
  /** When something was last said in it, in Jarvis's words, e.g. "Today" and "1:30 PM". */
  readonly day: string;
  readonly time: string;
  /** Whether it was going on when the page opened. */
  readonly isPresent: boolean;
}

/** Darren's conversations with Jarvis, newest first, within the limits below. */
export interface ConversationsPanel {
  readonly conversations: readonly Conversation[];
  /** How many there are, with the older ones that are not sent. */
  readonly total: number;
  /** What was deleted last, while it can be put back; otherwise `null` (the wire omits the key). */
  readonly removed: RemovedConversations | null;
}

/** The one conversation that was deleted last, or how many were deleted at once. */
export type RemovedConversations =
  | { readonly kind: 'one'; readonly id: number; readonly title: string }
  | { readonly kind: 'all'; readonly count: number };

/** What Darren said and what Jarvis answered: shown as text, never as markup. */
export interface Exchange {
  /** `null` when Jarvis spoke up by himself (the wire omits the key). */
  readonly asked: string | null;
  /** `null` when there was no answer (the wire omits the key). */
  readonly replied: string | null;
}

/** The newest exchanges of one conversation, in the order they were said. */
export interface OpenedConversation {
  readonly id: number;
  readonly exchanges: readonly Exchange[];
  /** Whether older exchanges are not sent. */
  readonly hasMore: boolean;
}

/** The most conversations and exchanges, and the most characters in a title, in a day or time, in what was asked and replied, and in the reason of a refusal. */
export const MAX_CONVERSATIONS = 50;
export const MAX_CONVERSATION_EXCHANGES = 30;
export const MAX_CONVERSATION_TITLE_CHARS = 120;
export const MAX_CONVERSATION_WHEN_CHARS = 40;
export const MAX_EXCHANGE_ASKED_CHARS = 1000;
export const MAX_EXCHANGE_REPLIED_CHARS = 4000;
export const MAX_CONVERSATION_REASON_CHARS = 120;

/** One result of a web search. Mirrors `orb_protocol`, as all of the search. Its words are a stranger's: shown as text, never as markup. */
export interface SearchResult {
  readonly title: string;
  /** The host it is on: a name to read, not an address. Nothing here can be opened. */
  readonly site: string;
  /** Empty when the search engine gave none. */
  readonly text: string;
  /** Whether Jarvis's `/picture` route may have a picture of it. */
  readonly hasPicture: boolean;
}

/** What a web search found, best first, within the limits below. */
export interface SearchPanel {
  /** Names this search in the address of its pictures. No other search has it. */
  readonly id: number;
  readonly results: readonly SearchResult[];
}

/** The fewest and most results, and the most characters in a title, a site and a text. Mirror the same names of `orb_protocol`. */
export const MIN_SEARCH_RESULTS = 1;
export const MAX_SEARCH_RESULTS = 8;
export const MAX_SEARCH_TITLE_CHARS = 120;
export const MAX_SEARCH_SITE_CHARS = 40;
export const MAX_SEARCH_TEXT_CHARS = 300;

/** Where a timer is. Mirrors `orb_protocol::TimerState`; a cancelled timer is not on the wire. */
export type TimerState = 'pending' | 'running' | 'ended';

/** One timer on the screen. Mirrors `orb_protocol::Timer`. */
export interface Timer {
  /** Jarvis's stored id, a non-negative integer the UI sends back unchanged. */
  readonly id: number;
  /** `null` when the timer has no label (the wire omits the key). */
  readonly label: string | null;
  /** Unix milliseconds, a non-negative integer. */
  readonly endsAtMs: number;
  readonly state: TimerState;
}

/** The most characters in a timer's label. Mirrors `MAX_TIMER_LABEL_CHARS`. */
export const MAX_TIMER_LABEL_CHARS = 60;

/**
 * Whether Jarvis listens for his name: he does, he was told not to, or he
 * cannot. Mirrors the `status` of `orb_protocol`'s `wake_word` message.
 */
export type WakeWordStatus = 'on' | 'off' | 'failed';

/** Whether a service answered its last health check. Mirrors `orb_protocol::ServiceHealth`. */
export type ServiceHealth = 'up' | 'down';

/**
 * The space on one of the 8 GB Pi's disks, as the `storage` (its own) and the
 * `disk` (the backup disk) object of a Stats message carry it. Both are
 * non-negative integers; the Dashboard works out what is used (`total - available`).
 */
export interface StorageSpace {
  readonly availableBytes: number;
  readonly totalBytes: number;
}

/**
 * How the nightly copies of one thing stand. `old`: the newest one is too long
 * ago; `none`: there is no copy yet; `unreadable`: the disk is gone or does not
 * answer, so nothing is known.
 */
export type BackupCopies =
  | {
      readonly state: 'fine' | 'old';
      /** When the newest copy was made, in Jarvis's words, e.g. "Today, 3:30 AM". */
      readonly last: string;
      /** How many copies are kept, 0 to `MAX_BACKUP_COPIES`. */
      readonly copies: number;
    }
  | { readonly state: 'none'; readonly copies: 0 }
  | { readonly state: 'unreadable' };

/** The nightly backup: Jarvis's database, and Darren's private files. */
export interface Backup {
  readonly database: BackupCopies;
  readonly files: BackupCopies;
}

/** The most copies that are kept of one thing. */
export const MAX_BACKUP_COPIES = 30;
/** The most characters in when the newest copy was made. */
export const MAX_BACKUP_LAST_CHARS = 40;

/** One reading of the Pi's health, as `ToOrb::Stats` carries it. */
export interface Stats {
  /** 0 to 100 inclusive. */
  readonly cpuPercent: number;
  /** `null` when the Pi has no sensor reading (the wire omits the key); never 0 for "unknown". */
  readonly temperatureC: number | null;
  /** A non-negative integer. */
  readonly ramUsedBytes: number;
  /** A non-negative integer. */
  readonly ramTotalBytes: number;
  /** `null` when Jarvis could not read the filesystem (the wire omits the key); never 0 for "unknown". */
  readonly storage: StorageSpace | null;
  readonly llama: ServiceHealth;
  readonly bge: ServiceHealth;
  /** `null` where Jarvis has no backup disk (the wire omits the key). */
  readonly backup: Backup | null;
  /** The backup disk's space. `null` where Jarvis has none, or could not read it (the wire omits the key). */
  readonly disk: StorageSpace | null;
}

/** The messages that drive the Orb: read by its frame loop, never by React. */
export type OrbMessage =
  | { readonly type: 'state'; readonly state: OrbState }
  | { readonly type: 'level'; readonly level: number; readonly source: LevelSource };

/** The messages that open, fill and close a Panel. */
export type PanelMessage =
  | { readonly type: 'show_panel'; readonly panel: NamedPanel }
  | { readonly type: 'show_built_panel'; readonly panel: BuiltPanel }
  | { readonly type: 'show_calendar'; readonly panel: CalendarPanel }
  | { readonly type: 'show_board'; readonly panel: BoardPanel }
  | { readonly type: 'show_activity'; readonly panel: ActivityPanel }
  | { readonly type: 'show_memory'; readonly panel: MemoryPanel }
  | { readonly type: 'show_alerts'; readonly panel: AlertsPanel }
  | { readonly type: 'show_conversations'; readonly panel: ConversationsPanel }
  | { readonly type: 'show_search'; readonly panel: SearchPanel }
  | { readonly type: 'hide_panel' }
  | { readonly type: 'stats'; readonly stats: Stats };

/** Jarvis did not do what was asked with a card, and says why in one sentence. The board stays as it was. */
export type RefusalMessage = { readonly type: 'board_refused'; readonly card: string; readonly reason: string };

/** Jarvis did not delete a fact or put it back, and says why. The list stays as it was. */
export type MemoryRefusalMessage = { readonly type: 'memory_refused'; readonly reason: string };

/**
 * One conversation of the list, opened, or why it was not opened, carried on, deleted or put back, in one sentence.
 * A refusal with `id` `null` (the wire omits the key) is about all of them.
 */
export type ConversationMessage =
  | { readonly type: 'show_conversation'; readonly conversation: OpenedConversation }
  | { readonly type: 'conversation_refused'; readonly id: number | null; readonly reason: string };

/** Another month of the calendar, or why it could not be read, in one sentence. The first month opens the calendar. */
export type MonthMessage =
  | { readonly type: 'show_month'; readonly panel: MonthPanel }
  | { readonly type: 'month_refused'; readonly month: string; readonly reason: string };

/** How many alerts Darren has not seen, sent on connecting and at every change. */
export type AlertsUnseenMessage = { readonly type: 'alerts_unseen'; readonly count: number };

/** Whether the internet is proven gone, sent at every change and on connecting once there was one. `false` is no proof of internet. */
export type InternetMessage = { readonly type: 'internet'; readonly gone: boolean };

/** Every timer to show, as Jarvis sends it on each change; an empty list clears the strip. */
export type TimerMessage = { readonly type: 'timers'; readonly timers: readonly Timer[] };

/** Sent on connecting, at every change and in answer to every `set_wake_word`; never without a wake word set up. */
export type WakeWordMessage = { readonly type: 'wake_word'; readonly status: WakeWordStatus };

/** Jarvis to the UI. Mirrors `orb_protocol::ToOrb`. */
export type ToOrb = OrbMessage | PanelMessage | MonthMessage | RefusalMessage | MemoryRefusalMessage | ConversationMessage | AlertsUnseenMessage | InternetMessage | TimerMessage | WakeWordMessage;

/** The UI to Jarvis. Mirrors `orb_protocol::FromOrb`. The UI decides nothing: Jarvis checks each id. */
export type FromOrb =
  | { readonly type: 'tap' }
  | { readonly type: 'open_panel'; readonly panel: MenuPanel }
  | { readonly type: 'new_conversation' }
  | { readonly type: 'open_month'; readonly month: string }
  | { readonly type: 'open_conversation'; readonly id: number }
  | { readonly type: 'continue_conversation'; readonly id: number }
  | { readonly type: 'delete_conversation'; readonly id: number }
  | { readonly type: 'restore_conversation'; readonly id: number }
  | { readonly type: 'delete_all_conversations' }
  | { readonly type: 'restore_all_conversations' }
  | { readonly type: 'panel_closed' }
  | { readonly type: 'panel_touched' }
  | { readonly type: 'cancel_timer'; readonly id: number }
  | { readonly type: 'confirm_timer'; readonly id: number }
  | { readonly type: 'reject_timer'; readonly id: number }
  | { readonly type: 'move_card'; readonly card: string; readonly to: BoardPlace }
  | { readonly type: 'tick_check'; readonly card: string; readonly number: number; readonly met: boolean }
  | { readonly type: 'set_wake_word'; readonly on: boolean }
  | { readonly type: 'forget_fact'; readonly id: number }
  | { readonly type: 'restore_fact'; readonly id: number };

/** The highest CPU percent `orb_protocol::CpuPercent` accepts. */
export const MAX_CPU_PERCENT = 100;

const ORB_STATES: readonly string[] = ['idle', 'listening', 'transcribing', 'thinking', 'speaking'];
const LEVEL_SOURCES: readonly string[] = ['speech', 'mic'];
const MAX_EVENTS: Readonly<Record<CalendarView, number>> = { list: MAX_CALENDAR_EVENTS, ring: MAX_RING_EVENTS };
const NAMED_PANELS: readonly string[] = ['stats', 'camera'];
const GAUGE_SOURCES: readonly string[] = ['cpu', 'temperature', 'ram', 'storage', 'llama', 'bge'];
const TIMER_STATES: readonly string[] = ['pending', 'running', 'ended'];
const SERVICE_HEALTHS: readonly string[] = ['up', 'down'];
const WAKE_WORD_STATUSES: readonly string[] = ['on', 'off', 'failed'];

const ANSWER_KINDS: readonly string[] = ['question', 'reminder', 'code'];
const ANSWER_OUTCOMES: readonly string[] = ['answered', 'failed', 'stopped'];
const TOOL_OUTCOMES: readonly string[] = ['done', 'failed', 'refused', 'not_finished'];
const ALERT_KINDS: readonly string[] = ['event', 'summary', 'timer', 'notice'];

const STATS_KEYS = ['type', 'cpu_percent', 'ram_used_bytes', 'ram_total_bytes', 'llama', 'bge'] as const;
/** Optional in Stats: a Pi without a sensor reading omits it. */
const TEMPERATURE_KEY = 'temperature_c';
/** Optional in Stats: omitted when Jarvis could not read the filesystem. */
const STORAGE_KEY = 'storage';
/** Optional in Stats: omitted without a backup disk, and `disk` also when it could not be read. */
const BACKUP_KEY = 'backup';
const DISK_KEY = 'disk';
const TIMER_KEYS = ['id', 'ends_at_ms', 'state'] as const;
const STORAGE_KEYS = ['available_bytes', 'total_bytes'] as const;

function isOrbState(value: unknown): value is OrbState {
  return typeof value === 'string' && ORB_STATES.includes(value);
}

function isLevelSource(value: unknown): value is LevelSource {
  return typeof value === 'string' && LEVEL_SOURCES.includes(value);
}

function isNamedPanel(value: unknown): value is NamedPanel {
  return typeof value === 'string' && NAMED_PANELS.includes(value);
}

function isCalendarView(value: unknown): value is CalendarView {
  return typeof value === 'string' && Object.hasOwn(MAX_EVENTS, value);
}

function isGaugeSource(value: unknown): value is GaugeSource {
  return typeof value === 'string' && GAUGE_SOURCES.includes(value);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

/**
 * A string of at most `limit` characters, counted as Unicode code points as
 * Rust's `chars()` counts them (a string's `length` counts UTF-16 units: an
 * emoji is 2).
 */
function isText(value: unknown, limit: number): value is string {
  return typeof value === 'string' && [...value].length <= limit;
}

function isTimerState(value: unknown): value is TimerState {
  return typeof value === 'string' && TIMER_STATES.includes(value);
}

function isServiceHealth(value: unknown): value is ServiceHealth {
  return typeof value === 'string' && SERVICE_HEALTHS.includes(value);
}

function isWakeWordStatus(value: unknown): value is WakeWordStatus {
  return typeof value === 'string' && WAKE_WORD_STATUSES.includes(value);
}

function isAnswerKind(value: unknown): value is AnswerKind {
  return typeof value === 'string' && ANSWER_KINDS.includes(value);
}

function isAnswerOutcome(value: unknown): value is AnswerOutcome {
  return typeof value === 'string' && ANSWER_OUTCOMES.includes(value);
}

function isToolOutcome(value: unknown): value is ToolOutcome {
  return typeof value === 'string' && TOOL_OUTCOMES.includes(value);
}

function isAlertKind(value: unknown): value is AlertKind {
  return typeof value === 'string' && ALERT_KINDS.includes(value);
}

function isFiniteNumber(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value);
}

/** A `u64` on the Rust side. */
function isByteCount(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0;
}

/**
 * A `u64` on the Rust side that JavaScript reads exactly: a non-negative safe
 * integer. Ids and times are far below 2^53; Rust accepts larger ones, which
 * the UI rejects rather than misread.
 */
function isWireInteger(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0;
}

/** The highest `u32`. */
const MAX_COUNT = 2 ** 32 - 1;

/** A `u32` on the Rust side. */
function isCount(value: unknown): value is number {
  return isWireInteger(value) && value <= MAX_COUNT;
}

/** A finite number from 0 to `MAX_CPU_PERCENT` inclusive, as `CpuPercent::new` accepts. */
function isCpuPercent(value: unknown): value is number {
  return isFiniteNumber(value) && value >= 0 && value <= MAX_CPU_PERCENT;
}

/** True when `record` has exactly these keys, as the Rust side's `deny_unknown_fields` requires. */
function hasExactKeys(record: object, keys: readonly string[]): boolean {
  const own = Object.keys(record);
  return own.length === keys.length && keys.every((key) => own.includes(key));
}

/**
 * A Stats `storage` or `disk` object: exactly `available_bytes` and `total_bytes`, both
 * byte counts. Anything else, `null` included, gives `undefined`.
 */
function parseStorage(value: unknown): StorageSpace | undefined {
  if (typeof value !== 'object' || value === null || Array.isArray(value) || !hasExactKeys(value, STORAGE_KEYS)) {
    return undefined;
  }
  const record = value as Record<string, unknown>;
  if (!isByteCount(record.available_bytes) || !isByteCount(record.total_bytes)) {
    return undefined;
  }
  return { availableBytes: record.available_bytes, totalBytes: record.total_bytes };
}

/** One built-Panel part, exactly as `orb_protocol::PanelPart` decodes it, or `null`. */
function parsePart(value: unknown): PanelPart | null {
  if (!isRecord(value)) {
    return null;
  }
  switch (value.kind) {
    case 'card':
      return hasExactKeys(value, ['kind', 'title', 'text']) &&
        isText(value.title, MAX_PART_TEXT_CHARS) &&
        isText(value.text, MAX_PART_TEXT_CHARS)
        ? { kind: 'card', title: value.title, text: value.text }
        : null;
    case 'list': {
      const items = value.items;
      return hasExactKeys(value, ['kind', 'title', 'items']) &&
        isText(value.title, MAX_PART_TEXT_CHARS) &&
        Array.isArray(items) &&
        items.length >= MIN_LIST_ITEMS &&
        items.length <= MAX_LIST_ITEMS &&
        items.every((item) => isText(item, MAX_PART_TEXT_CHARS))
        ? { kind: 'list', title: value.title, items: items as string[] }
        : null;
    }
    case 'gauge':
      return hasExactKeys(value, ['kind', 'source']) && isGaugeSource(value.source)
        ? { kind: 'gauge', source: value.source }
        : null;
    default:
      return null;
  }
}

/** A ShowBuiltPanel: a title and 1 to `MAX_PANEL_PARTS` parts, every one valid; otherwise `null`. */
function parseBuiltPanel(record: Record<string, unknown>): PanelMessage | null {
  const parts = record.parts;
  if (
    !hasExactKeys(record, ['type', 'title', 'parts']) ||
    !isText(record.title, MAX_PANEL_TITLE_CHARS) ||
    !Array.isArray(parts) ||
    parts.length < MIN_PANEL_PARTS ||
    parts.length > MAX_PANEL_PARTS
  ) {
    return null;
  }
  const parsed = parts.map(parsePart);
  if (parsed.some((part) => part === null)) {
    return null;
  }
  return { type: 'show_built_panel', panel: { title: record.title, parts: parsed as PanelPart[] } };
}

/** One calendar event, exactly as `orb_protocol::CalendarEvent` decodes it, or `null`. */
function parseCalendarEvent(value: unknown): CalendarEvent | null {
  if (!isRecord(value)) {
    return null;
  }
  const hasPlace = Object.hasOwn(value, 'place');
  if (
    !hasExactKeys(value, ['time', 'title', 'next', ...(hasPlace ? ['place'] : [])]) ||
    !isText(value.time, MAX_CALENDAR_LABEL_CHARS) ||
    !isText(value.title, MAX_CALENDAR_TEXT_CHARS) ||
    (hasPlace && !isText(value.place, MAX_CALENDAR_TEXT_CHARS)) ||
    typeof value.next !== 'boolean'
  ) {
    return null;
  }
  return {
    time: value.time,
    title: value.title,
    place: hasPlace ? (value.place as string) : null,
    next: value.next,
  };
}

/** One calendar day, every event valid, or `null`. */
function parseCalendarDay(value: unknown): CalendarDay | null {
  if (
    !isRecord(value) ||
    !hasExactKeys(value, ['label', 'events']) ||
    !isText(value.label, MAX_CALENDAR_LABEL_CHARS) ||
    !Array.isArray(value.events)
  ) {
    return null;
  }
  const events = value.events.map(parseCalendarEvent);
  return events.some((event) => event === null) ? null : { label: value.label, events: events as CalendarEvent[] };
}

/** A ShowCalendar within every limit of `orb_protocol::CalendarPanel`; otherwise `null`. */
function parseCalendar(record: Record<string, unknown>): PanelMessage | null {
  if (
    !hasExactKeys(record, ['type', 'view', 'title', 'days', 'has_more']) ||
    !isCalendarView(record.view) ||
    !isText(record.title, MAX_CALENDAR_TITLE_CHARS) ||
    !Array.isArray(record.days) ||
    record.days.length < MIN_CALENDAR_DAYS ||
    record.days.length > MAX_CALENDAR_DAYS ||
    typeof record.has_more !== 'boolean'
  ) {
    return null;
  }
  const parsed = record.days.map(parseCalendarDay);
  if (parsed.some((day) => day === null)) {
    return null;
  }
  const days = parsed as CalendarDay[];
  const events = days.flatMap((day) => day.events);
  if (events.length > MAX_EVENTS[record.view] || events.filter((event) => event.next).length > 1) {
    return null;
  }
  return { type: 'show_calendar', panel: { view: record.view, title: record.title, days, hasMore: record.has_more } };
}

/** `YYYY-MM` from the year 1970, as `orb_protocol::CalendarMonth` reads it. */
function isMonth(value: unknown): value is string {
  return typeof value === 'string' && /^\d{4}-(0[1-9]|1[0-2])$/.test(value) && value >= '1970';
}

/** One day of a month, every event valid and without a place, or `null`. */
function parseMonthDay(value: unknown): MonthDay | null {
  if (!isRecord(value)) {
    return null;
  }
  const { today, total, ...rest } = value;
  const day = parseCalendarDay(rest);
  if (
    day === null ||
    typeof today !== 'boolean' ||
    !isCount(total) ||
    day.events.length > MAX_MONTH_DAY_EVENTS ||
    day.events.length > total ||
    day.events.some((event) => event.place !== null)
  ) {
    return null;
  }
  return { ...day, today, total };
}

/** A ShowMonth within every limit of `orb_protocol::MonthPanel`; otherwise `null`. */
function parseMonth(record: Record<string, unknown>): MonthMessage | null {
  const { month, title, previous, next, blanks, known_days: knownDays } = record;
  const ends = ['previous', 'next'].filter((key) => Object.hasOwn(record, key));
  if (
    !hasExactKeys(record, ['type', 'month', 'title', 'blanks', 'known_days', 'days', ...ends]) ||
    !isMonth(month) ||
    !isText(title, MAX_CALENDAR_TITLE_CHARS) ||
    !(previous === undefined || isMonth(previous)) ||
    !(next === undefined || isMonth(next)) ||
    !isCount(blanks) ||
    blanks > MAX_MONTH_BLANKS ||
    !Array.isArray(record.days) ||
    record.days.length < MIN_MONTH_DAYS ||
    record.days.length > MAX_MONTH_DAYS ||
    !isCount(knownDays) ||
    knownDays > record.days.length
  ) {
    return null;
  }
  const parsed = record.days.map(parseMonthDay);
  if (parsed.some((day) => day === null)) {
    return null;
  }
  const days = parsed as MonthDay[];
  if (days.flatMap((day) => day.events).filter((event) => event.next).length > 1) {
    return null;
  }
  return { type: 'show_month', panel: { month, title, previous: previous ?? null, next: next ?? null, blanks, knownDays, days } };
}

/** A MonthRefused: which month, and why; otherwise `null`. */
function parseMonthRefusal(record: Record<string, unknown>): MonthMessage | null {
  return hasExactKeys(record, ['type', 'month', 'reason']) && isMonth(record.month) && isText(record.reason, MAX_CALENDAR_REASON_CHARS)
    ? { type: 'month_refused', month: record.month, reason: record.reason }
    : null;
}

/** A card's id: ASCII letters, digits, `-`, `_`, `.` and at most one `/`. */
function isCardId(value: unknown): value is string {
  return typeof value === 'string' && value.length <= MAX_CARD_ID_CHARS && /^(?=.)[\w.-]*\/?[\w.-]*$/.test(value);
}

/** One check of a card, exactly as `orb_protocol::BoardCheck` decodes it, or `null`. */
function parseBoardCheck(value: unknown): BoardCheck | null {
  return isRecord(value) &&
    hasExactKeys(value, ['number', 'text', 'met']) &&
    isCount(value.number) &&
    value.number > 0 &&
    isText(value.text, MAX_BOARD_CHECK_CHARS) &&
    typeof value.met === 'boolean'
    ? { number: value.number, text: value.text, met: value.met }
    : null;
}

/** One card, every check valid, or `null`. */
function parseBoardCard(value: unknown): BoardCard | null {
  if (!isRecord(value)) {
    return null;
  }
  const hasNote = Object.hasOwn(value, 'note');
  const hasGoal = Object.hasOwn(value, 'goal');
  if (
    !hasExactKeys(value, ['id', 'area', 'title', 'checks', 'met', 'total', ...(hasNote ? ['note'] : []), ...(hasGoal ? ['goal'] : [])]) ||
    !isCardId(value.id) ||
    !isText(value.area, MAX_BOARD_AREA_CHARS) ||
    !isText(value.title, MAX_BOARD_TITLE_CHARS) ||
    (hasNote && !isText(value.note, MAX_BOARD_NOTE_CHARS)) ||
    (hasGoal && !isText(value.goal, MAX_BOARD_GOAL_CHARS)) ||
    !Array.isArray(value.checks) ||
    value.checks.length > MAX_BOARD_CHECKS ||
    !isCount(value.met) ||
    !isCount(value.total) ||
    value.met > value.total ||
    value.checks.length > value.total
  ) {
    return null;
  }
  const checks = value.checks.map(parseBoardCheck);
  if (checks.some((check) => check === null)) {
    return null;
  }
  return {
    id: value.id,
    area: value.area,
    title: value.title,
    note: hasNote ? (value.note as string) : null,
    goal: hasGoal ? (value.goal as string) : null,
    checks: checks as BoardCheck[],
    met: value.met,
    total: value.total,
  };
}

/** One column of at most `limit` cards, every card valid, or `null`. */
function parseBoardColumn(value: unknown, limit: number): BoardColumn | null {
  if (
    !isRecord(value) ||
    !hasExactKeys(value, ['total', 'cards']) ||
    !isCount(value.total) ||
    !Array.isArray(value.cards) ||
    value.cards.length > limit ||
    value.cards.length > value.total
  ) {
    return null;
  }
  const cards = value.cards.map(parseBoardCard);
  return cards.some((card) => card === null) ? null : { total: value.total, cards: cards as BoardCard[] };
}

/** A ShowBoard within every limit of `orb_protocol::BoardPanel`; otherwise `null`. */
function parseBoard(record: Record<string, unknown>): PanelMessage | null {
  if (!hasExactKeys(record, ['type', 'as_of', ...BOARD_PLACES]) || !isText(record.as_of, MAX_BOARD_AS_OF_CHARS)) {
    return null;
  }
  const todo = parseBoardColumn(record.todo, MAX_BOARD_CARDS);
  const doing = parseBoardColumn(record.doing, MAX_BOARD_CARDS);
  const waiting = parseBoardColumn(record.waiting, MAX_BOARD_CARDS);
  const done = parseBoardColumn(record.done, MAX_DONE_CARDS);
  const bin = parseBoardColumn(record.bin, MAX_BOARD_CARDS);
  if (todo === null || doing === null || waiting === null || done === null || bin === null) {
    return null;
  }
  return { type: 'show_board', panel: { asOf: record.as_of, todo, doing, waiting, done, bin } };
}

/** True when `record` has every one of `keys`, and of the rest only `optional` ones. */
function hasKeys(record: object, keys: readonly string[], optional: readonly string[]): boolean {
  return hasExactKeys(record, [...keys, ...optional.filter((key) => Object.hasOwn(record, key))]);
}

/** A number that may not have been observed: absent, or a `u64`. A `null` is refused. */
function isObserved(value: unknown): value is number | undefined {
  return value === undefined || isWireInteger(value);
}

/** One step of an answer, or `null`. Only a tool has a name and an outcome. */
function parseStep(value: unknown): AnswerStep | null {
  if (!isRecord(value) || !isObserved(value.ms)) {
    return null;
  }
  const ms = value.ms ?? null;
  switch (value.kind) {
    case 'memory':
    case 'model':
      return hasKeys(value, ['kind'], ['ms']) ? { kind: value.kind, ms } : null;
    case 'tool':
      return hasKeys(value, ['kind', 'name', 'outcome'], ['ms']) && isText(value.name, MAX_ACTIVITY_LABEL_CHARS) && isToolOutcome(value.outcome)
        ? { kind: 'tool', name: value.name, ms, outcome: value.outcome }
        : null;
    default:
      return null;
  }
}

/** What a code question sent, or `null`. */
function parseCode(value: unknown): CodeRequest | null {
  if (
    !isRecord(value) ||
    !hasKeys(value, ['model', 'requests', 'files', 'more_files'], ['input_tokens', 'output_tokens']) ||
    !isText(value.model, MAX_ACTIVITY_LABEL_CHARS) ||
    !isCount(value.requests) ||
    !isObserved(value.input_tokens) ||
    !isObserved(value.output_tokens) ||
    !Array.isArray(value.files) ||
    value.files.length > MAX_ACTIVITY_FILES ||
    !value.files.every((file) => isText(file, MAX_ACTIVITY_FILE_CHARS)) ||
    !isCount(value.more_files)
  ) {
    return null;
  }
  return {
    model: value.model,
    requests: value.requests,
    inputTokens: value.input_tokens ?? null,
    outputTokens: value.output_tokens ?? null,
    files: value.files as string[],
    moreFiles: value.more_files,
  };
}

/** One answer, every step valid and `code` only on a code question, or `null`. */
function parseAnswer(value: unknown): Answer | null {
  if (
    !isRecord(value) ||
    !hasKeys(value, ['id', 'day', 'time', 'kind', 'outcome', 'steps'], ['asked', 'replied', 'total_ms', 'first_sound_ms', 'code']) ||
    !isWireInteger(value.id) ||
    !isText(value.day, MAX_ACTIVITY_LABEL_CHARS) ||
    !isText(value.time, MAX_ACTIVITY_LABEL_CHARS) ||
    !isAnswerKind(value.kind) ||
    !isAnswerOutcome(value.outcome) ||
    !(value.asked === undefined || isText(value.asked, MAX_ACTIVITY_ASKED_CHARS)) ||
    !(value.replied === undefined || isText(value.replied, MAX_ACTIVITY_REPLIED_CHARS)) ||
    !isObserved(value.total_ms) ||
    !isObserved(value.first_sound_ms) ||
    !Array.isArray(value.steps) ||
    value.steps.length > MAX_ACTIVITY_STEPS
  ) {
    return null;
  }
  const steps = value.steps.map(parseStep);
  const code = value.code === undefined ? null : parseCode(value.code);
  if (steps.some((step) => step === null) || (value.code !== undefined && (code === null || value.kind !== 'code'))) {
    return null;
  }
  return {
    id: value.id,
    day: value.day,
    time: value.time,
    kind: value.kind,
    outcome: value.outcome,
    asked: value.asked ?? null,
    replied: value.replied ?? null,
    totalMs: value.total_ms ?? null,
    firstSoundMs: value.first_sound_ms ?? null,
    steps: steps as AnswerStep[],
    code,
  };
}

/** A ShowActivity within every limit; otherwise `null`. */
function parseActivity(record: Record<string, unknown>): PanelMessage | null {
  const { today } = record;
  if (
    !hasExactKeys(record, ['type', 'today', 'answers']) ||
    !isRecord(today) ||
    !hasKeys(today, ['answers', 'failed'], ['average_ms']) ||
    !isCount(today.answers) ||
    !isCount(today.failed) ||
    today.failed > today.answers ||
    !isObserved(today.average_ms) ||
    !Array.isArray(record.answers) ||
    record.answers.length > MAX_ACTIVITY_ANSWERS
  ) {
    return null;
  }
  const answers = record.answers.map(parseAnswer);
  if (answers.some((answer) => answer === null)) {
    return null;
  }
  return {
    type: 'show_activity',
    panel: {
      today: { answers: today.answers, failed: today.failed, averageMs: today.average_ms ?? null },
      answers: answers as Answer[],
    },
  };
}

/** One fact, or `null`. */
function parseFact(value: unknown): Fact | null {
  return isRecord(value) &&
    hasExactKeys(value, ['id', 'text', 'origin', 'day']) &&
    isWireInteger(value.id) &&
    isText(value.text, MAX_FACT_CHARS) &&
    (value.origin === 'told' || value.origin === 'noted') &&
    isText(value.day, MAX_FACT_DAY_CHARS)
    ? { id: value.id, text: value.text, origin: value.origin, day: value.day }
    : null;
}

/** The fact that can be put back, or `null`. */
function parseRemoved(value: unknown): MemoryPanel['removed'] {
  return isRecord(value) && hasExactKeys(value, ['id', 'text']) && isWireInteger(value.id) && isText(value.text, MAX_FACT_CHARS)
    ? { id: value.id, text: value.text }
    : null;
}

/** A ShowMemory within every limit; otherwise `null`. */
function parseMemory(record: Record<string, unknown>): PanelMessage | null {
  if (!hasKeys(record, ['type', 'facts'], ['removed']) || !Array.isArray(record.facts) || record.facts.length > MAX_FACTS) {
    return null;
  }
  const facts = record.facts.map(parseFact);
  const removed = parseRemoved(record.removed);
  if (facts.some((fact) => fact === null) || (record.removed !== undefined && removed === null)) {
    return null;
  }
  return { type: 'show_memory', panel: { facts: facts as Fact[], removed } };
}

/** A MemoryRefused: why; otherwise `null`. */
function parseMemoryRefusal(record: Record<string, unknown>): MemoryRefusalMessage | null {
  return hasExactKeys(record, ['type', 'reason']) && isText(record.reason, MAX_MEMORY_REASON_CHARS)
    ? { type: 'memory_refused', reason: record.reason }
    : null;
}

/** One alert, or `null`. */
function parseAlert(value: unknown): Alert | null {
  return isRecord(value) &&
    hasExactKeys(value, ['kind', 'text', 'day', 'time', 'new']) &&
    isAlertKind(value.kind) &&
    isText(value.text, MAX_ALERT_CHARS) &&
    isText(value.day, MAX_ALERT_LABEL_CHARS) &&
    isText(value.time, MAX_ALERT_LABEL_CHARS) &&
    typeof value.new === 'boolean'
    ? { kind: value.kind, text: value.text, day: value.day, time: value.time, isNew: value.new }
    : null;
}

/** A ShowAlerts within every limit; otherwise `null`. */
function parseAlerts(record: Record<string, unknown>): PanelMessage | null {
  if (
    !hasExactKeys(record, ['type', 'alerts', 'has_more']) ||
    !Array.isArray(record.alerts) ||
    record.alerts.length > MAX_ALERTS ||
    typeof record.has_more !== 'boolean'
  ) {
    return null;
  }
  const alerts = record.alerts.map(parseAlert);
  return alerts.some((alert) => alert === null) ? null : { type: 'show_alerts', panel: { alerts: alerts as Alert[], hasMore: record.has_more } };
}

/** One conversation of the list, or `null`. */
function parseConversation(value: unknown): Conversation | null {
  return isRecord(value) &&
    hasExactKeys(value, ['id', 'title', 'day', 'time', 'present']) &&
    isWireInteger(value.id) &&
    isText(value.title, MAX_CONVERSATION_TITLE_CHARS) &&
    isText(value.day, MAX_CONVERSATION_WHEN_CHARS) &&
    isText(value.time, MAX_CONVERSATION_WHEN_CHARS) &&
    typeof value.present === 'boolean'
    ? { id: value.id, title: value.title, day: value.day, time: value.time, isPresent: value.present }
    : null;
}

/** What can be put back, or `null`. */
function parseRemovedConversations(value: unknown): RemovedConversations | null {
  if (!isRecord(value)) {
    return null;
  }
  switch (value.kind) {
    case 'one':
      return hasExactKeys(value, ['kind', 'id', 'title']) && isWireInteger(value.id) && isText(value.title, MAX_CONVERSATION_TITLE_CHARS)
        ? { kind: 'one', id: value.id, title: value.title }
        : null;
    case 'all':
      return hasExactKeys(value, ['kind', 'count']) && isCount(value.count) && value.count > 0 ? { kind: 'all', count: value.count } : null;
    default:
      return null;
  }
}

/** A ShowConversations within every limit; otherwise `null`. */
function parseConversations(record: Record<string, unknown>): PanelMessage | null {
  if (
    !hasKeys(record, ['type', 'conversations', 'total'], ['removed']) ||
    !Array.isArray(record.conversations) ||
    record.conversations.length > MAX_CONVERSATIONS ||
    !isCount(record.total) ||
    record.total < record.conversations.length
  ) {
    return null;
  }
  const conversations = record.conversations.map(parseConversation);
  const removed = parseRemovedConversations(record.removed);
  if (conversations.some((conversation) => conversation === null) || (record.removed !== undefined && removed === null)) {
    return null;
  }
  return { type: 'show_conversations', panel: { conversations: conversations as Conversation[], total: record.total, removed } };
}

/** One exchange, or `null`. */
function parseExchange(value: unknown): Exchange | null {
  return isRecord(value) &&
    hasKeys(value, [], ['asked', 'replied']) &&
    (value.asked === undefined || isText(value.asked, MAX_EXCHANGE_ASKED_CHARS)) &&
    (value.replied === undefined || isText(value.replied, MAX_EXCHANGE_REPLIED_CHARS))
    ? { asked: value.asked ?? null, replied: value.replied ?? null }
    : null;
}

/** A ShowConversation within every limit; otherwise `null`. */
function parseOpenedConversation(record: Record<string, unknown>): ConversationMessage | null {
  if (
    !hasExactKeys(record, ['type', 'id', 'exchanges', 'has_more']) ||
    !isWireInteger(record.id) ||
    !Array.isArray(record.exchanges) ||
    record.exchanges.length > MAX_CONVERSATION_EXCHANGES ||
    typeof record.has_more !== 'boolean'
  ) {
    return null;
  }
  const exchanges = record.exchanges.map(parseExchange);
  return exchanges.some((exchange) => exchange === null)
    ? null
    : { type: 'show_conversation', conversation: { id: record.id, exchanges: exchanges as Exchange[], hasMore: record.has_more } };
}

/** A ConversationRefused: which one, if it is about one, and why; otherwise `null`. */
function parseConversationRefusal(record: Record<string, unknown>): ConversationMessage | null {
  return hasKeys(record, ['type', 'reason'], ['id']) &&
    (record.id === undefined || isWireInteger(record.id)) &&
    isText(record.reason, MAX_CONVERSATION_REASON_CHARS)
    ? { type: 'conversation_refused', id: record.id ?? null, reason: record.reason }
    : null;
}

/** One result, or `null`. */
function parseResult(value: unknown): SearchResult | null {
  return isRecord(value) &&
    hasExactKeys(value, ['title', 'site', 'text', 'picture']) &&
    isText(value.title, MAX_SEARCH_TITLE_CHARS) &&
    isText(value.site, MAX_SEARCH_SITE_CHARS) &&
    isText(value.text, MAX_SEARCH_TEXT_CHARS) &&
    typeof value.picture === 'boolean'
    ? { title: value.title, site: value.site, text: value.text, hasPicture: value.picture }
    : null;
}

/** A ShowSearch within every limit; otherwise `null`. */
function parseSearch(record: Record<string, unknown>): PanelMessage | null {
  if (
    !hasExactKeys(record, ['type', 'id', 'results']) ||
    !isWireInteger(record.id) ||
    !Array.isArray(record.results) ||
    record.results.length < MIN_SEARCH_RESULTS ||
    record.results.length > MAX_SEARCH_RESULTS
  ) {
    return null;
  }
  const results = record.results.map(parseResult);
  return results.some((result) => result === null) ? null : { type: 'show_search', panel: { id: record.id, results: results as SearchResult[] } };
}

/** An AlertsUnseen: how many; otherwise `null`. */
function parseAlertsUnseen(record: Record<string, unknown>): AlertsUnseenMessage | null {
  return hasExactKeys(record, ['type', 'count']) && isWireInteger(record.count) && record.count <= MAX_ALERTS_UNSEEN
    ? { type: 'alerts_unseen', count: record.count }
    : null;
}

/** A BoardRefused: which card, and why; otherwise `null`. */
function parseRefusal(record: Record<string, unknown>): RefusalMessage | null {
  return hasExactKeys(record, ['type', 'card', 'reason']) && isCardId(record.card) && isText(record.reason, MAX_REFUSAL_CHARS)
    ? { type: 'board_refused', card: record.card, reason: record.reason }
    : null;
}

/** One timer, exactly as `orb_protocol::Timer` decodes it, or `null`. */
function parseTimer(value: unknown): Timer | null {
  if (!isRecord(value)) {
    return null;
  }
  const hasLabel = Object.hasOwn(value, 'label');
  if (
    !hasExactKeys(value, [...TIMER_KEYS, ...(hasLabel ? ['label'] : [])]) ||
    !isWireInteger(value.id) ||
    !isWireInteger(value.ends_at_ms) ||
    !isTimerState(value.state) ||
    (hasLabel && !isText(value.label, MAX_TIMER_LABEL_CHARS))
  ) {
    return null;
  }
  return {
    id: value.id,
    label: hasLabel ? (value.label as string) : null,
    endsAtMs: value.ends_at_ms,
    state: value.state,
  };
}

/** A `timers` message: an array (possibly empty) of valid timers; otherwise `null`. */
function parseTimers(record: Record<string, unknown>): TimerMessage | null {
  const timers = record.timers;
  if (!hasExactKeys(record, ['type', 'timers']) || !Array.isArray(timers)) {
    return null;
  }
  const parsed = timers.map(parseTimer);
  if (parsed.some((timer) => timer === null)) {
    return null;
  }
  return { type: 'timers', timers: parsed as Timer[] };
}

/** How the copies of one thing stand; `undefined` for anything else. */
function parseCopies(value: unknown): BackupCopies | undefined {
  if (!isRecord(value)) {
    return undefined;
  }
  const { state, last, copies } = value;
  switch (state) {
    case 'fine':
    case 'old':
      return hasExactKeys(value, ['state', 'last', 'copies']) && isText(last, MAX_BACKUP_LAST_CHARS) && isCopyCount(copies)
        ? { state, last, copies }
        : undefined;
    case 'none':
      return hasExactKeys(value, ['state', 'copies']) && copies === 0 ? { state, copies } : undefined;
    case 'unreadable':
      return hasExactKeys(value, ['state']) ? { state } : undefined;
    default:
      return undefined;
  }
}

function isCopyCount(value: unknown): value is number {
  return isWireInteger(value) && value <= MAX_BACKUP_COPIES;
}

/** A Stats `backup` object: exactly `database` and `files`. Anything else gives `undefined`. */
function parseBackup(value: unknown): Backup | undefined {
  if (!isRecord(value) || !hasExactKeys(value, ['database', 'files'])) {
    return undefined;
  }
  const database = parseCopies(value.database);
  const files = parseCopies(value.files);
  return database === undefined || files === undefined ? undefined : { database, files };
}

function parseStats(record: Record<string, unknown>): PanelMessage | null {
  const hasTemperature = Object.hasOwn(record, TEMPERATURE_KEY);
  const temperature = record[TEMPERATURE_KEY];
  // An absent key is no reading (`null`); a present but malformed one is `undefined`.
  const storage = Object.hasOwn(record, STORAGE_KEY) ? parseStorage(record[STORAGE_KEY]) : null;
  const backup = Object.hasOwn(record, BACKUP_KEY) ? parseBackup(record[BACKUP_KEY]) : null;
  const disk = Object.hasOwn(record, DISK_KEY) ? parseStorage(record[DISK_KEY]) : null;
  if (
    !hasKeys(record, STATS_KEYS, [TEMPERATURE_KEY, STORAGE_KEY, BACKUP_KEY, DISK_KEY]) ||
    !isCpuPercent(record.cpu_percent) ||
    (hasTemperature && !isFiniteNumber(temperature)) ||
    storage === undefined ||
    backup === undefined ||
    disk === undefined ||
    !isByteCount(record.ram_used_bytes) ||
    !isByteCount(record.ram_total_bytes) ||
    !isServiceHealth(record.llama) ||
    !isServiceHealth(record.bge)
  ) {
    return null;
  }
  return {
    type: 'stats',
    stats: {
      cpuPercent: record.cpu_percent,
      temperatureC: isFiniteNumber(temperature) ? temperature : null,
      ramUsedBytes: record.ram_used_bytes,
      ramTotalBytes: record.ram_total_bytes,
      storage,
      llama: record.llama,
      bge: record.bge,
      backup,
      disk,
    },
  };
}

/**
 * Reads one message from Jarvis. Returns `null` for anything that is not a
 * well-formed ToOrb: not JSON, not an object, an unknown type or Panel name, a
 * missing or extra field (in an object of a Stats reading or a built Panel's part
 * too), a level that is not a finite number, a Stats reading out of range, or
 * a built Panel with a part not in the Catalog, or a built Panel, calendar,
 * month, board, activity, memory, list of alerts, list of conversations, conversation or search over a limit. A finite level outside 0 to 1 is kept as sent; the display
 * clamps it.
 */
export function parseToOrb(text: string): ToOrb | null {
  let value: unknown;
  try {
    value = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof value !== 'object' || value === null || Array.isArray(value)) {
    return null;
  }
  const record = value as Record<string, unknown>;
  switch (record.type) {
    case 'state':
      if (hasExactKeys(record, ['type', 'state']) && isOrbState(record.state)) {
        return { type: 'state', state: record.state };
      }
      return null;
    case 'level':
      if (
        hasExactKeys(record, ['type', 'level', 'source']) &&
        isFiniteNumber(record.level) &&
        isLevelSource(record.source)
      ) {
        return { type: 'level', level: record.level, source: record.source };
      }
      return null;
    case 'show_panel':
      if (hasExactKeys(record, ['type', 'panel']) && isNamedPanel(record.panel)) {
        return { type: 'show_panel', panel: record.panel };
      }
      return null;
    case 'show_built_panel':
      return parseBuiltPanel(record);
    case 'show_calendar':
      return parseCalendar(record);
    case 'show_month':
      return parseMonth(record);
    case 'month_refused':
      return parseMonthRefusal(record);
    case 'show_board':
      return parseBoard(record);
    case 'show_activity':
      return parseActivity(record);
    case 'show_memory':
      return parseMemory(record);
    case 'memory_refused':
      return parseMemoryRefusal(record);
    case 'show_alerts':
      return parseAlerts(record);
    case 'show_conversations':
      return parseConversations(record);
    case 'show_conversation':
      return parseOpenedConversation(record);
    case 'conversation_refused':
      return parseConversationRefusal(record);
    case 'show_search':
      return parseSearch(record);
    case 'alerts_unseen':
      return parseAlertsUnseen(record);
    case 'internet':
      return hasExactKeys(record, ['type', 'gone']) && typeof record.gone === 'boolean' ? { type: 'internet', gone: record.gone } : null;
    case 'board_refused':
      return parseRefusal(record);
    case 'hide_panel':
      return hasExactKeys(record, ['type']) ? { type: 'hide_panel' } : null;
    case 'timers':
      return parseTimers(record);
    case 'wake_word':
      return hasExactKeys(record, ['type', 'status']) && isWakeWordStatus(record.status) ? { type: 'wake_word', status: record.status } : null;
    case 'stats':
      return parseStats(record);
    default:
      return null;
  }
}

/** One message to Jarvis, as the text of one WebSocket message. */
export function encodeFromOrb(message: FromOrb): string {
  return JSON.stringify(message);
}
