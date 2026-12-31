/**
 * Fixed Stats readings, a built Panel, calendars, boards, answers, facts, alerts, conversations, searches and timers for the dev-only
 * preview, so the Panels and the timer strip can be seen and screenshotted
 * without Jarvis.
 */

import type {
  ActivityPanel,
  Alert,
  AlertKind,
  AlertsPanel,
  Answer,
  BackupCopies,
  BoardCard,
  BoardColumn,
  BoardPanel,
  BuiltPanel,
  CalendarEvent,
  CalendarPanel,
  Conversation,
  ConversationsPanel,
  Fact,
  FactOrigin,
  MemoryPanel,
  OpenedConversation,
  SearchPanel,
  SearchResult,
  Stats,
  StorageSpace,
  Timer,
} from '../link/protocol';

/** About what `free -h` calls 7.9 GiB: the 8 GB Pi's total RAM. */
const PI_RAM_TOTAL_BYTES = 8_464_105_472;

/** The 8 GB Pi's 256 GB drive as `sysinfo` read it on 2026-11-16: "44 / 251 GB". */
const PI_STORAGE: StorageSpace = { availableBytes: 207_517_036_544, totalBytes: 251_416_899_584 };

/** A full drive of 9,999 GB: the widest storage text, "9999 / 9999 GB". */
const WIDEST_STORAGE: StorageSpace = { availableBytes: 0, totalBytes: 9_999_000_000_000 };

const TYPICAL: Stats = {
  cpuPercent: 12.5,
  temperatureC: 55.3,
  ramUsedBytes: 2_469_606_195,
  ramTotalBytes: PI_RAM_TOTAL_BYTES,
  storage: PI_STORAGE,
  llama: 'up',
  bge: 'up',
  backup: null,
  disk: null,
};

/** The USB disk Darren's photos are on: "13 / 983 GB". */
const USB_DISK: StorageSpace = { availableBytes: 970_662_608_896, totalBytes: 983_349_346_304 };

const FINE: BackupCopies = { state: 'fine', last: 'Today, 3:30 AM', copies: 12 };
/** The longest day Jarvis can name. */
const OLD: BackupCopies = { state: 'old', last: 'Wednesday 23 September, 12:30 AM', copies: 12 };
const NO_COPY: BackupCopies = { state: 'none', copies: 0 };
const UNREADABLE: BackupCopies = { state: 'unreadable' };
/** 40 characters without a place to break. */
const LONGEST_LAST: BackupCopies = { state: 'old', last: 'W'.repeat(40), copies: 30 };

/** The widest text each value can take: CPU "100%", temperature "100°C", memory "7.9 / 7.9 GB", storage "9999 / 9999 GB". */
const WIDEST: Stats = {
  cpuPercent: 100,
  temperatureC: 99.6,
  ramUsedBytes: PI_RAM_TOTAL_BYTES,
  ramTotalBytes: PI_RAM_TOTAL_BYTES,
  storage: WIDEST_STORAGE,
  llama: 'down',
  bge: 'down',
  backup: null,
  disk: null,
};

/** Each fixture by its `reading` URL parameter; `waiting` is the Dashboard before its first reading. */
export const READINGS: Readonly<Record<string, Stats | null>> = {
  typical: TYPICAL,
  'no-temperature': { ...TYPICAL, temperatureC: null },
  'no-storage': { ...TYPICAL, storage: null },
  waiting: null,
  'service-down': { ...TYPICAL, bge: 'down' },
  widest: WIDEST,
  // The widest values with both temperature and storage "Unavailable".
  'widest-unavailable': { ...WIDEST, temperatureC: null, storage: null },
  // A Pi with a backup disk. Without that setting it is any of the ones above.
  'backup-fine': { ...TYPICAL, backup: { database: FINE, files: FINE }, disk: USB_DISK },
  'backup-old': {
    ...TYPICAL,
    backup: { database: FINE, files: { state: 'old', last: 'Monday 28 December, 3:30 AM', copies: 12 } },
    disk: USB_DISK,
  },
  'backup-none': { ...TYPICAL, backup: { database: NO_COPY, files: NO_COPY }, disk: USB_DISK },
  // The disk is gone: the files' copies are on the Pi's own disk, and can be read.
  'backup-unreadable': { ...TYPICAL, backup: { database: UNREADABLE, files: FINE }, disk: null },
  'backup-both-old': { ...TYPICAL, backup: { database: OLD, files: OLD }, disk: USB_DISK },
  'backup-widest': { ...WIDEST, backup: { database: LONGEST_LAST, files: LONGEST_LAST }, disk: WIDEST_STORAGE },
  'backup-widest-unavailable': {
    ...WIDEST,
    temperatureC: null,
    storage: null,
    backup: { database: UNREADABLE, files: UNREADABLE },
    disk: null,
  },
  'disk-only': { ...TYPICAL, disk: USB_DISK },
};

/** A built Panel with every kind of part, to see a built Panel beside the timer strip. */
export const BUILT_PANEL: BuiltPanel = {
  title: 'Shopping',
  parts: [
    { kind: 'list', title: 'To buy', items: ['Milk', 'Eggs', 'Bread', 'Coffee beans'] },
    { kind: 'card', title: 'Note', text: 'The shop on the corner closes at 9 pm on Sundays.' },
    { kind: 'gauge', source: 'cpu' },
  ],
};

function event(time: string, title: string, more: Partial<CalendarEvent> = {}): CalendarEvent {
  return { time, title, place: null, next: false, ...more };
}

const NEXT = { next: true } as const;

const EIGHT_TODAY: readonly CalendarEvent[] = [
  event('All day', "New Year's Day"),
  event('8:30 AM to 9:00 AM', 'School run'),
  event('10:00 AM to 11:30 AM', 'Weekly planning with the platform team and guests', NEXT),
  event('10:00 AM to 10:45 AM', 'Boiler service'),
  event('12:30 PM to 1:30 PM', 'Lunch with Mum'),
  event('3:00 PM to 3:30 PM', 'Dentist'),
  event('6:00 PM to 7:00 PM', 'Badminton'),
  event('8:00 PM to 10:30 PM', 'Film night'),
];

const EIGHT_LABELS: readonly string[] = [
  'Today',
  'Tomorrow',
  'Thursday 31 December',
  'Friday 1 January',
  'Saturday 2 January',
  'Sunday 3 January',
  'Monday 4 January',
  'Wednesday 30 September',
];

/** Text of exactly 120 characters, the most an event's title or place has. */
const LONGEST_TEXT =
  'Quarterly review of the household budget, the car insurance, the summer holiday plans and who is looking after the cats.';
/** Text of exactly 40 characters, the most a title, a label or a time has. */
const LONGEST_TIME = 'Wednesday 11:30 PM to Thursday 12:30 PM.';
const LONGEST_TITLE = 'Wednesday 30 September, in the evenings.';
const LONGEST_LABEL = 'Wednesday 30 September, in the afternoon';

/** `count` days with one event each, every text at its limit, the first event next. */
function longest(count: number): CalendarPanel {
  const days = Array.from({ length: count }, (_, index) => ({
    label: LONGEST_LABEL,
    events: [event(LONGEST_TIME, LONGEST_TEXT, { place: LONGEST_TEXT, next: index === 0 })],
  }));
  return { view: 'list', title: LONGEST_TITLE, days, hasMore: true };
}

/** A ring with these events on its days; the labels run on from today. */
function ring(
  title: string,
  events: readonly (readonly CalendarEvent[])[],
  labels: readonly string[] = EIGHT_LABELS,
  hasMore = false,
): CalendarPanel {
  return { view: 'ring', title, days: events.map((own, day) => ({ label: labels[day] ?? '', events: own })), hasMore };
}

/** Each calendar by its `calendar` URL parameter. */
export const CALENDARS: Readonly<Record<string, CalendarPanel>> = {
  today: {
    view: 'list',
    title: 'Today',
    days: [
      {
        label: 'Today',
        events: [
          event('2:00 PM to 3:00 PM', 'Dentist', NEXT),
          event('6:00 PM to 7:00 PM', 'Badminton'),
          event('8:00 PM to 10:30 PM', 'Film night with Sam and the neighbours'),
        ],
      },
    ],
    hasMore: false,
  },
  one: {
    view: 'list',
    title: 'Next event',
    days: [{ label: 'Friday 1 January', events: [event('10:00 AM to 11:30 AM', 'Haircut', NEXT)] }],
    hasMore: false,
  },
  'eight-today': { view: 'list', title: 'Today', days: [{ label: 'Today', events: EIGHT_TODAY }], hasMore: false },
  week: {
    view: 'list',
    title: 'This week',
    days: [
      { label: 'Today', events: [event('2:00 PM to 3:00 PM', 'Dentist', NEXT), event('2:00 PM to 2:30 PM', 'Call the bank')] },
      { label: 'Thursday 31 December', events: [event('7:00 PM to 11:30 PM', "New Year's Eve at Sam's house by the sea")] },
      { label: 'Friday 1 January', events: [event('All day', "New Year's Day"), event('12:00 PM to 3:00 PM', 'Lunch with Mum')] },
      { label: 'Sunday 3 January', events: [event('9:00 AM to 10:00 AM', 'Badminton')] },
    ],
    hasMore: false,
  },
  'eight-days': {
    view: 'list',
    title: 'Next events',
    days: EIGHT_TODAY.map((only, index) => ({ label: EIGHT_LABELS[index] ?? '', events: [only] })),
    hasMore: true,
  },
  'all-day': {
    view: 'list',
    title: 'Friday',
    days: [{ label: 'Friday 1 January', events: [event('All day', "New Year's Day")] }],
    hasMore: false,
  },
  untitled: {
    view: 'list',
    title: 'Tomorrow, morning',
    days: [{ label: 'Tomorrow', events: [event('9:00 AM to 10:00 AM', 'Busy', NEXT), event('11:00 AM to 11:30 AM', 'Busy')] }],
    hasMore: false,
  },
  places: {
    view: 'list',
    title: 'Dentist',
    days: [
      { label: 'Tomorrow', events: [event('2:00 PM to 3:00 PM', 'Dentist', { ...NEXT, place: 'Gurney Plaza, level 4' })] },
      { label: 'Friday 1 January', events: [event('10:00 AM to 11:30 AM', 'Dentist follow-up', { place: '12 Jalan Kelawai' })] },
      { label: 'Monday 4 January', events: [event('4:00 PM to 4:30 PM', 'Dentist for the children')] },
    ],
    hasMore: false,
  },
  // A question about one day with nothing on it: "What's on today?"
  empty: { view: 'list', title: 'Today', days: [{ label: 'Today', events: [] }], hasMore: false },
  'empty-friday': { view: 'list', title: 'Friday, afternoon', days: [{ label: 'Friday 1 January', events: [] }], hasMore: false },
  // Rings of days: a range of more than one day.
  'ring-week': ring('This week', [
    [event('2:00 PM to 3:00 PM', 'Dentist', NEXT), event('6:30 PM to 8:00 PM', 'Film night', { place: "Sam's house" })],
    [event('10:00 AM to 10:45 AM', 'Haircut')],
    [event('7:00 PM to 11:30 PM', "New Year's Eve by the sea")],
    [event('All day', "New Year's Day"), event('12:00 PM to 3:00 PM', 'Lunch with Mum'), event('5:00 PM to 6:00 PM', 'Call the cousins')],
    [],
    [event('9:00 AM to 10:00 AM', 'Badminton')],
    [event('8:30 AM to 9:00 AM', 'Boiler service'), event('5:00 PM to 6:00 PM', 'Swimming')],
  ]),
  'ring-empty': ring('This week', [[], [], [], [], [], [], []]),
  'ring-weekend': ring('This weekend', [[event('9:00 AM to 10:00 AM', 'Badminton')], []], ['Saturday 2 January', 'Sunday 3 January']),
  // The rest of a week, with one event over several days.
  'ring-rest': ring('This week', [
    [event('4:00 PM to 4:30 PM', 'Pack the car', NEXT), event('From 6:00 PM', 'Camp by the lake')],
    [event('All day', 'Camp by the lake')],
    [event('All day', 'Camp by the lake')],
    [event('Until 11:00 AM', 'Camp by the lake'), event('3:00 PM to 4:00 PM', 'Return the tent')],
  ]),
  'ring-eight-today': ring('This week', [EIGHT_TODAY, [], [event('10:00 AM to 10:45 AM', 'Haircut')], [], [], [], []]),
  // The most events a ring holds, all on one day.
  'ring-sixteen-today': ring('This week', [[...EIGHT_TODAY, ...EIGHT_TODAY.map((other) => ({ ...other, next: false }))], [], []]),
  'ring-longest': ring(LONGEST_TITLE, Array.from({ length: 8 }, (_, day) => [
    event(LONGEST_TIME, LONGEST_TEXT, { place: LONGEST_TEXT, next: day === 0 }),
    event(LONGEST_TIME, LONGEST_TEXT, { place: LONGEST_TEXT }),
  ]), Array.from({ length: 8 }, () => LONGEST_LABEL), true),
  'ring-has-more': ring('Next week', [
    [event('8:30 AM to 9:00 AM', 'School run'), event('10:00 AM to 11:30 AM', 'Weekly planning'), event('12:30 PM to 1:30 PM', 'Lunch with Mum')],
    [event('8:30 AM to 9:00 AM', 'School run'), event('3:00 PM to 3:30 PM', 'Dentist')],
    [event('8:30 AM to 9:00 AM', 'School run'), event('6:00 PM to 7:00 PM', 'Badminton'), event('8:00 PM to 10:30 PM', 'Film night')],
  ], ['Monday 4 January', 'Tuesday 5 January', 'Wednesday 6 January'], true),
  'ring-eight-days': ring('The next eight days', EIGHT_TODAY.map((only) => [only])),
  // `has_more` can leave one day of a longer range.
  'ring-one-day': ring('This week', [EIGHT_TODAY], undefined, true),
  // Every text at its limit, on as many days as events: one calendar per size.
  'longest-1': longest(1),
  'longest-2': longest(2),
  'longest-3': longest(3),
  'longest-4': longest(4),
  'longest-6': longest(6),
  'longest-8': longest(8),
};

const words = (text: string, count: number) => text.repeat(Math.ceil(count / text.length)).slice(0, count).trimEnd();
const checks = (met: number, open: number, text = 'It opens over the camera') => [
  ...Array.from({ length: open }, (_, index) => ({ number: met + index + 1, text, met: false })),
  ...Array.from({ length: met }, (_, index) => ({ number: index + 1, text, met: true })),
];

let cardCount = 0;
/** An id like a ticket's, never the same twice. */
function cardId(area: string): string {
  cardCount += 1;
  return `${area.toLowerCase().replaceAll(/[^a-z0-9]+/g, '-')}/${cardCount}`;
}

function card(area: string, title: string, met: number, total: number, more: Partial<BoardCard> = {}): BoardCard {
  const sent = Math.min(12, total);
  const open = Math.min(sent, total - met);
  return { id: cardId(area), area, title, note: null, goal: null, checks: checks(sent - open, open), met, total, ...more };
}

const column = (cards: readonly BoardCard[], total = cards.length): BoardColumn => ({ total, cards });
const EMPTY_COLUMN = column([]);

const calendarCard = () =>
  card('Google Calendar 04', 'The Calendar Panel', 5, 6, {
    note: 'Darren sees it on the real screen, after the deploy',
    goal: "a Panel made for events. It shows each day's events with their time, their title and their place.",
    checks: [
      { number: 6, text: 'Darren has seen it on the real screen, with a week of his own events', met: false },
      { number: 1, text: 'It opens over the camera', met: true },
      { number: 2, text: 'An event without a title says "Busy"', met: true },
      { number: 3, text: 'Eight events fit without scrolling, also beside the timers', met: true },
      { number: 4, text: 'No text of an event is ever markup', met: true },
      { number: 5, text: 'With reduced motion nothing fades in', met: true },
    ],
  });

const DONE_AREAS = ['Timers', 'Fast memory', 'Screen', 'Google Calendar', 'Turn reports'] as const;
const DONE_TITLES = ['Say when a fact was saved', 'Keep the first words of an answer short', 'Read the ticket files and send the board', 'A week is a ring of days'] as const;
const doneCards = (count: number) =>
  Array.from({ length: count }, (_, index) =>
    card(`${DONE_AREAS[index % DONE_AREAS.length]} ${String(count - index).padStart(2, '0')}`, DONE_TITLES[index % DONE_TITLES.length] ?? '', 5, 5),
  );

/** Every text at its limit: of long words, or as one word that never ends. */
function longestCard(isOneWord: boolean): BoardCard {
  const text = (count: number) => (isOneWord ? 'W'.repeat(count) : words('Questions about its own configuration ', count));
  return { id: cardId('longest'), area: text(40), title: text(90), note: text(160), goal: text(400), checks: checks(6, 6, text(160)), met: 4_294_967_290, total: 4_294_967_295 };
}

/** Each board by its `board` URL parameter. */
export const BOARDS: Readonly<Record<string, BoardPanel>> = {
  few: {
    asOf: 'Files of 29 December',
    todo: column([
      card('Timers 11', 'Rename a running timer', 0, 1),
      card('Planned', 'Touching the Panels', 0, 0, { note: 'Not planned in detail yet' }),
      card('Memory 09', 'Say when a fact was saved', 0, 2),
      card('Planned', 'Speaks first', 0, 0, { note: 'Not planned in detail yet' }),
      card('Offline 01', 'Tell Darren when there is no internet', 0, 4),
    ]),
    doing: column([card('The work board 04', 'Drag, bin, tick, and open Done', 6, 7), card('Self-change 02', 'GEPA picks what to try', 3, 3)]),
    waiting: column([calendarCard(), card('Screen 18', 'Say the CPU temperature', 4, 5)]),
    done: column(doneCards(80)),
    bin: column([card('Planned', 'Two Panels side by side', 0, 0), card('Timers 12', 'A timer that repeats', 0, 3)]),
  },
  empty: { asOf: 'Files of 29 December', todo: EMPTY_COLUMN, doing: EMPTY_COLUMN, waiting: EMPTY_COLUMN, done: EMPTY_COLUMN, bin: EMPTY_COLUMN },
  // As many cards as Jarvis sends, and more that it does not.
  full: {
    asOf: 'Files of 29 December',
    todo: column(Array.from({ length: 12 }, (_, index) => card(`Timers ${index + 11}`, 'Rename a running timer', index, 12)), 25),
    doing: column(Array.from({ length: 12 }, () => card('Questions about its own code 01', 'Ask a cloud model about the code', 14, 20))),
    waiting: column(Array.from({ length: 12 }, calendarCard), 13),
    done: column(doneCards(100), 1234),
    bin: column(Array.from({ length: 12 }, () => card('Planned', 'Two Panels side by side', 0, 0)), 14),
  },
  longest: {
    asOf: words('Files of Wednesday 30 September 2026 ', 40),
    todo: column(Array.from({ length: 12 }, () => longestCard(false)), 4_294_967_295),
    doing: column(Array.from({ length: 12 }, () => longestCard(true)), 4_294_967_295),
    waiting: column(Array.from({ length: 12 }, () => longestCard(false)), 4_294_967_295),
    done: column(Array.from({ length: 12 }, (_, index) => longestCard(index % 2 === 0)), 4_294_967_295),
    bin: column(Array.from({ length: 2 }, () => longestCard(false)), 4_294_967_295),
  },
};

const FRIDAY: Answer = {
  id: 491,
  day: 'Today',
  time: '2:31 PM',
  kind: 'question',
  outcome: 'answered',
  asked: 'What do I have on Friday?',
  replied: 'You have two events on Friday, sir.\nNew Year\'s Day is all day, and lunch with Mum is from 12 to 3 PM.',
  totalMs: 8727,
  firstSoundMs: 9100,
  steps: [
    { kind: 'model', ms: 1200 },
    { kind: 'tool', name: 'Calendar', ms: 5000, outcome: 'done' },
    { kind: 'model', ms: 2000 },
  ],
  code: null,
};
const answer = (changes: Partial<Answer>): Answer => ({ ...FRIDAY, ...changes });

const CODE = answer({
  id: 490,
  time: '2:28 PM',
  kind: 'code',
  asked: 'How do your timers survive a restart?',
  replied: 'Each timer is a row in my database, sir. When I start, I read the running ones and wait for each again. One that ended while I was off is announced at once.',
  totalMs: 21_000,
  firstSoundMs: null,
  steps: [],
  code: {
    model: 'deepseek',
    requests: 6,
    inputTokens: 45_185,
    outputTokens: 1053,
    files: ['src/features/timers/mod.rs', 'src/storage/timers.rs', 'src/tools/timers/set_timer.rs'],
    moreFiles: 0,
  },
});
const REMINDER = answer({
  id: 489,
  time: '1:00 PM',
  kind: 'reminder',
  asked: null,
  replied: 'Time to do work, sir.',
  totalMs: 1340,
  firstSoundMs: 1720,
  steps: [{ kind: 'model', ms: 1290 }],
});
const FAILURE = answer({
  id: 488,
  time: '12:47 PM',
  outcome: 'failed',
  asked: "What's on this weekend?",
  replied: null,
  totalMs: 14_350,
  firstSoundMs: null,
  steps: [
    { kind: 'model', ms: 1410 },
    { kind: 'tool', name: 'Calendar', ms: 12_010, outcome: 'failed' },
  ],
});
const STOPPED = answer({
  id: 487,
  time: '12:15 PM',
  outcome: 'stopped',
  asked: 'Tell me everything you know about the history of Penang',
  replied: null,
  totalMs: 3120,
  firstSoundMs: null,
  steps: [{ kind: 'model', ms: null }],
});
const CODE_OLD = answer({ ...CODE, id: 412, day: 'Yesterday', time: '9:12 PM', asked: 'Which file reads the calendar?', replied: 'That is src/tools/calendar.', totalMs: null, code: null });
/** No question of Darren and no reply: a conversation he had forgotten. */
const FORGOTTEN = answer({ id: 411, day: 'Yesterday', time: '8:55 PM', asked: null, replied: null, totalMs: 2210, firstSoundMs: 2600, steps: [{ kind: 'model', ms: 2180 }] });
const UNMEASURED = answer({
  id: 410,
  day: 'Yesterday',
  time: '8:40 PM',
  asked: 'What did I say about the boiler?',
  replied: 'You said it needs a service in January, sir.',
  totalMs: null,
  firstSoundMs: null,
  steps: [{ kind: 'memory', ms: null }, { kind: 'model', ms: 1980 }, { kind: 'tool', name: 'Memory search', ms: null, outcome: 'done' }, { kind: 'model', ms: null }],
});
/** A step of 2 ms beside one of a minute. */
const EXTREME = answer({
  time: '12:59 PM',
  asked: 'Is the Pi warm?',
  replied: 'It is 55 degrees, sir.',
  totalMs: 63_400,
  firstSoundMs: 64_020,
  steps: [
    { kind: 'model', ms: 60_170 },
    { kind: 'tool', name: 'Pi status', ms: 2, outcome: 'done' },
    { kind: 'model', ms: 3200 },
  ],
});
const LONG_QUESTION = words('I would like to know what is on this week, which of it is with the children, and whether there is a free evening for badminton. ', 499);
const LONG_REPLY = words(
  'On Monday you have the school run and the weekly planning, sir.\n\n- Tuesday: dentist at 3 PM, then swimming.\n- Wednesday is free after 5 PM.\n<b>Thursday</b> is the film night at the house of Sam. ',
  999,
);
const OLDER = answer({ id: 300, day: 'Monday 28 December', time: '7:50 AM', asked: 'What time is it?', replied: 'It is ten to eight, sir.', totalMs: 1310, firstSoundMs: 1700, steps: [{ kind: 'model', ms: 1300 }] });
/** Every text and count at its limit, and as many steps as there can be. */
const LONGEST = answer({
  day: 'Wednesday 30 September 2026, last week..',
  time: 'Wednesday 12:59 PM, in the afternoon....',
  outcome: 'failed',
  asked: `${LONG_QUESTION}…`,
  replied: `${LONG_REPLY}…`,
  totalMs: 659_000,
  firstSoundMs: 661_000,
  steps: [
    { kind: 'model', ms: 61_000 },
    { kind: 'tool', name: 'Everything that is known of the calendar', ms: 299_000, outcome: 'not_finished' },
    { kind: 'model', ms: 59_999 },
    { kind: 'tool', name: 'Calendar', ms: 1200, outcome: 'refused' },
    { kind: 'tool', name: 'Pi status', ms: 0, outcome: 'failed' },
    { kind: 'model', ms: 9000 },
  ],
});
const CODE_LONGEST = answer({
  ...CODE,
  outcome: 'stopped',
  asked: `${LONG_QUESTION}…`,
  replied: null,
  code: {
    model: words('deepseek/deepseek-v4-pro-with-reasoning:', 40),
    requests: 12,
    inputTokens: 1_045_185,
    outputTokens: null,
    files: Array.from({ length: 12 }, (_, index) => (index === 3 ? words('crates/a-very-long-folder-name/', 120) : `tests/unit/features/speech/supertonic_worker/worker_${index}_tests.rs`)),
    moreFiles: 7,
  },
});

const latest = (answers: readonly Answer[], today: Partial<ActivityPanel['today']> = {}): ActivityPanel => ({
  today: { answers: 12, failed: 1, averageMs: 3400, ...today },
  answers,
});

const MORE_QUESTIONS = ['What time is it?', 'Set a timer for 20 minutes for the pasta', 'How warm is it in here?', 'Are you online?', 'Remind me to call Mum when I am back from the shop tomorrow'];

/** Each set of answers by its `activity` URL parameter. */
export const ACTIVITIES: Readonly<Record<string, ActivityPanel>> = {
  many: latest([
    FRIDAY,
    CODE,
    REMINDER,
    FAILURE,
    STOPPED,
    CODE_OLD,
    FORGOTTEN,
    UNMEASURED,
    ...Array.from({ length: 12 }, (_, index) =>
      answer({ id: 400 - index, day: index < 6 ? 'Yesterday' : 'Monday 28 December', time: `${11 - (index % 6)}:05 AM`, asked: MORE_QUESTIONS[index % 5] ?? '', totalMs: 1310 + 470 * index }),
    ),
  ]),
  one: latest([FRIDAY], { answers: 1, failed: 0, averageMs: 8727 }),
  none: latest([], { answers: 0, failed: 0, averageMs: null }),
  failure: latest([FAILURE, OLDER], { averageMs: null }),
  stopped: latest([STOPPED, OLDER]),
  code: latest([CODE, REMINDER, OLDER]),
  'code-longest': latest([CODE_LONGEST, REMINDER, OLDER]),
  'code-old': latest([CODE_OLD, OLDER], { answers: 0, failed: 0, averageMs: null }),
  reminder: latest([REMINDER, OLDER]),
  forgotten: latest([FORGOTTEN, OLDER]),
  unmeasured: latest([UNMEASURED, OLDER]),
  extreme: latest([EXTREME, OLDER]),
  longest: latest([LONGEST, LONGEST, CODE_LONGEST], { answers: 4_294_967_295, failed: 4_294_967_295, averageMs: 659_000 }),
};

const fact = (id: number, text: string, origin: FactOrigin = 'noted', day = '29 December'): Fact => ({ id, text, origin, day });

const EIGHT_FACTS: readonly Fact[] = [
  fact(21, 'The user is wearing a coat.', 'noted', '30 December'),
  fact(19, "The user's sister is called Mei and lives in Penang.", 'told', '30 December'),
  fact(16, 'The user is weak.'),
  fact(13, 'The user has a job.'),
  fact(12, 'The user goes to bed at 11 PM.', 'told'),
  fact(9, 'The user is learning Rust, and builds a voice assistant that runs on two Raspberry Pis at home.', 'noted', '28 December'),
  fact(5, 'The user likes tea without sugar.', 'told', '28 December'),
  fact(2, 'The user prefers short answers.', 'told', '26 November'),
];

const MORE_FACTS = [
  'The user has a dentist in Gurney Plaza.',
  'The user drives to work.',
  'The user is allergic to peanuts.',
  'The user plays badminton on Tuesdays.',
  'The user wants to be called sir.',
  'The user has two cats.',
];

/** 30 facts, about the 1,200 bytes that Jarvis keeps. */
const FULL = Array.from({ length: 30 }, (_, index) => fact(90 - index, MORE_FACTS[index % 6] ?? '', index % 3 === 0 ? 'told' : 'noted', `${30 - index} December`));

/** Exactly `MAX_FACT_CHARS` (200) characters: words, and one word. */
const LONGEST_FACT = words('The user wants to be told about the weather before he leaves the house, and about the traffic too. ', 200);
const LONGEST_WORD = words('Donaudampfschifffahrtsgesellschaft', 200);

/** What Jarvis remembers by its `memory` URL parameter. */
export const MEMORIES: Readonly<Record<string, MemoryPanel>> = {
  eight: { facts: EIGHT_FACTS, removed: null },
  none: { facts: [], removed: null },
  one: { facts: [fact(13, 'The user has a job.')], removed: null },
  full: { facts: FULL, removed: null },
  most: { facts: Array.from({ length: 400 }, (_, index) => fact(400 - index, 'x')), removed: null },
  longest: {
    facts: [fact(4, LONGEST_FACT, 'told', words('Wednesday 30 December ', 40)), fact(3, LONGEST_WORD), fact(1, 'The user has a job.')],
    removed: { id: 2, text: LONGEST_FACT },
  },
  deleted: { facts: EIGHT_FACTS.filter(({ id }) => id !== 16), removed: { id: 16, text: 'The user is weak.' } },
  'last-deleted': { facts: [], removed: { id: 16, text: 'The user is weak.' } },
};

/** First sentences as speech-to-text writes them. */
const FIRST_SENTENCES: readonly string[] = [
  'what should i pack for korea',
  'okay so i was thinking about the trip next month and i really do not know whether we should take the train or',
  "what's the weather like in penang tomorrow afternoon and do i need an umbrella",
  'set a timer for the pasta',
  'tell me something about the palaces in seoul which one is the oldest and can i go there on a monday',
  'Hi Jarvis.',
  'how much storage is left',
  'do i have anything on friday evening because anna asked me whether we could have dinner at the new place',
];

const TIMES: readonly string[] = ['2:31 PM', '12:47 PM', '11:20 AM', '8:41 AM', '7:00 AM'];
const DAYS: readonly string[] = ['Today', 'Yesterday', 'Tuesday 29 December', 'Monday 28 December', 'Sunday 27 December'];

/** Newest first, from id 90 down, as many on each day as there are times. */
const conversations = (count: number): readonly Conversation[] =>
  Array.from({ length: count }, (_, index) => ({
    id: 90 - index,
    title: FIRST_SENTENCES[index % FIRST_SENTENCES.length] ?? '',
    day: DAYS[Math.min(Math.floor(index / TIMES.length), DAYS.length - 1)] ?? '',
    time: TIMES[index % TIMES.length] ?? '',
    isPresent: index === 0,
  }));

/** The past conversations by their `conversations` URL parameter. */
export const CONVERSATIONS: Readonly<Record<string, ConversationsPanel>> = {
  // As many as Jarvis sends (`MAX_CONVERSATIONS`), and older ones left out.
  fifty: { conversations: conversations(50), total: 118, removed: null },
  few: { conversations: conversations(7), total: 7, removed: null },
  one: { conversations: conversations(1), total: 1, removed: null },
  none: { conversations: [], total: 0, removed: null },
  // One was just deleted, which can be put back; also the only one there was.
  deleted: { conversations: conversations(50).filter(({ id }) => id !== 88), total: 117, removed: { kind: 'one', id: 88, title: FIRST_SENTENCES[2] ?? '' } },
  'last-deleted': { conversations: [], total: 0, removed: { kind: 'one', id: 90, title: words('okay so i was thinking about the trip next month and i really do not know ', 120) } },
  // All were deleted at once, also when he said something since.
  'all-deleted': { conversations: [], total: 0, removed: { kind: 'all', count: 118 } },
  'all-deleted-since': { conversations: conversations(1), total: 1, removed: { kind: 'all', count: 118 } },
  // Every text at its limit (120 and 40 characters), words and one word.
  longest: {
    conversations: [
      { id: 90, title: words('okay so i was thinking about the trip next month and i really do not know ', 120), day: words('Wednesday 30 December ', 40), time: words('12:47 PM ', 40), isPresent: true },
      { id: 89, title: words('Donaudampfschifffahrtsgesellschaft', 120), day: 'Wednesday 30 December', time: '12:47 PM', isPresent: false },
    ],
    total: 12_345,
    removed: null,
  },
};

const PACKING = `For a week in Korea in January I would take:

- a warm coat, as it can be ten below zero in Seoul
- gloves and a hat
- shoes that you can take off quickly, because you do that in many restaurants and in every home
- a plug adapter of type F

The heating indoors is strong, so wear layers under the coat. You can buy everything else there, and warm packs for your pockets are sold in every convenience store.`;

const PALACES = `Gyeongbokgung is the oldest of the five. It was built in 1395, in the first years of the Joseon dynasty, was burnt down in 1592 and stood empty for more than two hundred years before it was built again.
It is closed on Tuesdays, so a Monday is fine. Most of the others are closed on Mondays.
Go at ten for the changing of the guard.`;

const LONG_TALK: OpenedConversation['exchanges'] = [
  { asked: 'what should i pack for korea', replied: PACKING },
  { asked: 'okay and tell me something about the palaces in seoul which one is the oldest and can i go there on a monday because that is the only day we have left', replied: PALACES },
  { asked: null, replied: 'Your pasta is ready, sir.' },
  { asked: 'thanks', replied: 'You are welcome, sir.' },
  { asked: 'how long is the flight from penang', replied: null },
  { asked: 'how long is the flight', replied: 'About six and a half hours to Seoul, sir, and there is no direct one every day.' },
];

/** One conversation over the list, by its `opened` URL parameter: the newest one, which is going on, but for `past`. */
export const OPENED_CONVERSATIONS: Readonly<Record<string, OpenedConversation>> = {
  short: { id: 90, exchanges: [{ asked: 'what should i pack for korea', replied: 'A warm coat, sir.' }], hasMore: false },
  long: { id: 90, exchanges: LONG_TALK, hasMore: false },
  past: { id: 89, exchanges: LONG_TALK, hasMore: false },
  // As many as Jarvis sends (`MAX_CONVERSATION_EXCHANGES`), and older ones left out.
  older: { id: 90, exchanges: Array.from({ length: 30 }, (_, index) => LONG_TALK[(index + 3) % LONG_TALK.length] ?? { asked: null, replied: null }), hasMore: true },
  // Both texts at their limits (1,000 and 4,000 characters), words and one word.
  longest: {
    id: 90,
    exchanges: [
      { asked: words('and then i thought we could also go to the market ', 1000), replied: words('There is a market near the river, and another one by the station. ', 4000) },
      { asked: words('Donaudampfschifffahrtsgesellschaft', 1000), replied: words('Donaudampfschifffahrtsgesellschaft', 4000) },
    ],
    hasMore: true,
  },
};

const alert = (kind: AlertKind, text: string, time: string, day = 'Today', isNew = false): Alert => ({ kind, text, day, time, isNew });

const EIGHT_ALERTS: readonly Alert[] = [
  alert('event', 'Dentist, 2:00 PM', '1:30 PM', 'Today', true),
  alert('timer', 'Your pasta is ready, sir.', '12:47 PM', 'Today', true),
  alert('notice', 'I have no internet, sir. I can still talk, and set timers.', '11:20 AM', 'Today', true),
  alert('summary', 'Good morning, sir. You have two things today, the first at two. One card waits for you.', '8:41 AM'),
  alert('event', 'Stand-up with the Penang office, 7:30 AM', '7:00 AM'),
  alert('timer', 'Time to sleep, sir.', '11:00 PM', 'Yesterday'),
  alert('notice', 'The internet is back, sir.', '4:05 PM', 'Yesterday'),
  alert('summary', 'Good afternoon, sir. Nothing more is planned today.', '1:12 PM', 'Monday 28 December'),
];

/** What Jarvis told by himself by its `alerts` URL parameter. */
export const ALERTS: Readonly<Record<string, AlertsPanel>> = {
  eight: { alerts: EIGHT_ALERTS, hasMore: false },
  none: { alerts: [], hasMore: false },
  one: { alerts: [alert('event', 'Dentist, 2:00 PM', '1:30 PM')], hasMore: false },
  // As many as Jarvis sends (`MAX_ALERTS`), and older ones left out.
  fifty: {
    alerts: Array.from({ length: 50 }, (_, index) => {
      const { kind, text, time } = EIGHT_ALERTS[index % 8] ?? alert('notice', '', '');
      return alert(kind, text, time, ['Today', 'Yesterday', 'Monday 28 December', 'Sunday 27 December', 'Saturday 26 December'][Math.floor(index / 10)], index < 12);
    }),
    hasMore: true,
  },
  // Exactly `MAX_ALERT_CHARS` (200) characters: words, and one word; and the longest day and time.
  longest: {
    alerts: [
      alert('event', words('Quarterly planning with the whole team about the new office in Penang and who moves, ', 200), '12:47 PM', 'Wednesday 30 December', true),
      alert('summary', words('Donaudampfschifffahrtsgesellschaft', 200), '12:47 PM', 'Wednesday 30 December'),
      alert('timer', 'Your tea is ready, sir.', words('Wednesday 30 December, 12:47 PM ', 40), words('Wednesday 30 December ', 40), true),
    ],
    hasMore: true,
  },
};

const found = (title: string, site: string, text: string, hasPicture = true): SearchResult => ({ title, site, text, hasPicture });

const KOREA: readonly SearchResult[] = [
  found(
    '15 Best Things to Do in Seoul, From Palaces to Night Markets',
    'visitkorea.or.kr',
    'Walk through Gyeongbokgung Palace in the morning, then follow the old city wall up to Naksan Park for the view. In the evening Gwangjang Market has mung bean pancakes, knife-cut noodles and a seat beside the cooks.',
  ),
  found('Gwangjang Market: what to eat and when to go', 'seoulfoodguide.example', 'Open from 9 AM to 11 PM, though the food alley is at its best after six. Bring cash, and share: the portions are large.'),
  found('Where to find the best ramyeon in Seoul', 'eater.com', 'Eleven shops, from a counter with six seats in Mapo to an all-night place by the station.'),
  found('N Seoul Tower', 'en.wikipedia.org', 'N Seoul Tower, officially the YTN Seoul Tower, is a communication and observation tower on Namsan Mountain in central Seoul, South Korea. It marks the second highest point in the city.'),
  found('Jeju Island: a five day itinerary', 'lonelyplanet.com', 'Beaches in the north, the crater of Hallasan in the middle, and waterfalls that fall into the sea in the south.'),
  found('Seoraksan National Park in autumn', 'english.knps.or.kr', 'The leaves turn from late September at the peaks to late October in the valleys. The cable car sells out by ten.'),
  found('제주도 여행 코스 추천 \u{1f34a}', 'tripadvisor.co.kr', '가족과 함께 가기 좋은 곳을 모았습니다.'),
  found('Is a Korea Rail Pass worth it?', 'seat61.com', 'It pays for itself with one return from Seoul to Busan. Reserve a seat at any station.'),
];

const without = (...places: readonly number[]) => KOREA.map((result, index) => (places.includes(index) ? { ...result, hasPicture: false } : result));

/** What a search found by its `search` URL parameter. */
export const SEARCHES: Readonly<Record<string, SearchPanel>> = {
  eight: { id: 1, results: KOREA },
  some: { id: 1, results: without(1, 2, 5) },
  bare: { id: 1, results: without(0, 1, 2, 3, 4, 5, 6, 7) },
  one: { id: 1, results: KOREA.slice(0, 1) },
  'one-bare': { id: 1, results: without(0).slice(0, 1) },
  two: { id: 1, results: KOREA.slice(0, 2) },
  three: { id: 1, results: without(1).slice(0, 3) },
  // Every text at its limit, one of them one word; no text at all; and what looks like markup.
  longest: {
    id: 1,
    results: [
      found(words('The complete guide to the best things to do in Seoul with children, on a budget, in winter and at night, ', 120), 'a.very.long.name.of.a.website.example.or', words('Palaces, markets, mountains and food, by people who live there. ', 300)),
      found(words('Donaudampfschifffahrtsgesellschaft', 120), 'w'.repeat(40), words('Rindfleischetikettierung', 300), false),
      found('No text', 'example.org', ''),
      found('No text and no picture', 'example.org', '', false),
      found('<b>Bold</b> & "quoted" <img src=x onerror=alert(1)>', 'example.com', '<script>alert(1)</script> is text.'),
      found('مطاعم سيول الأفضل', 'example.com', 'هذا نص يُقرأ من اليمين إلى اليسار.', false),
    ],
  },
};

const MINUTE_MS = 60_000;
const HOUR_MS = 60 * MINUTE_MS;

/** A label of exactly `MAX_TIMER_LABEL_CHARS` (60) characters: the longest Jarvis sends. */
export const LONGEST_TIMER_LABEL = 'Call Mum back about Sunday lunch and ask what to bring along';

/**
 * Each set of timers by its `timers` URL parameter, as a function of the
 * preview's clock (Unix milliseconds) so the countdowns are live.
 */
export const TIMER_FIXTURES: Readonly<Record<string, (nowMs: number) => readonly Timer[]>> = {
  none: () => [],
  one: (nowMs) => [{ id: 1, label: 'Time to sleep', endsAtMs: nowMs + 25 * MINUTE_MS, state: 'running' }],
  pending: (nowMs) => [{ id: 1, label: 'Time to sleep', endsAtMs: nowMs + 2 * HOUR_MS, state: 'pending' }],
  running: (nowMs) => [{ id: 1, label: 'Time to do work', endsAtMs: nowMs + HOUR_MS - 1000, state: 'running' }],
  ended: (nowMs) => [{ id: 1, label: 'Time to sleep', endsAtMs: nowMs - 20_000, state: 'ended' }],
  // The most timers (MAX_TIMERS), every state, an unlabelled one and one about to end.
  five: (nowMs) => [
    { id: 1, label: 'Time to sleep', endsAtMs: nowMs + 2 * HOUR_MS + 5 * MINUTE_MS, state: 'pending' },
    { id: 2, label: 'Time to do work', endsAtMs: nowMs + 25 * MINUTE_MS, state: 'running' },
    { id: 3, label: null, endsAtMs: nowMs + 75 * MINUTE_MS, state: 'running' },
    { id: 4, label: 'Tea', endsAtMs: nowMs + 3000, state: 'running' },
    { id: 5, label: 'Pasta', endsAtMs: nowMs - 40_000, state: 'ended' },
  ],
  // The longest label in each state, and 23:59:59, the widest countdown.
  longest: (nowMs) => [
    { id: 1, label: LONGEST_TIMER_LABEL, endsAtMs: nowMs + 24 * HOUR_MS - 1000, state: 'running' },
    { id: 2, label: LONGEST_TIMER_LABEL, endsAtMs: nowMs + HOUR_MS, state: 'pending' },
    { id: 3, label: LONGEST_TIMER_LABEL, endsAtMs: nowMs, state: 'ended' },
  ],
  // Five pending rows with the longest label: the tallest the strip can be.
  'five-pending': (nowMs) =>
    [1, 2, 3, 4, 5].map((id) => ({
      id,
      label: LONGEST_TIMER_LABEL,
      endsAtMs: nowMs + id * HOUR_MS,
      state: 'pending' as const,
    })),
};
