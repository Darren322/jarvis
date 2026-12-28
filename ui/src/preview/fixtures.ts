/**
 * Fixed Stats readings, a built Panel, calendars and timers for the dev-only
 * preview, so the Panels and the timer strip can be seen and screenshotted
 * without Jarvis.
 */

import type { BuiltPanel, CalendarEvent, CalendarPanel, Stats, StorageSpace, Timer } from '../link/protocol';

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
};

/** The widest text each value can take: CPU "100%", temperature "100°C", memory "7.9 / 7.9 GB", storage "9999 / 9999 GB". */
const WIDEST: Stats = {
  cpuPercent: 100,
  temperatureC: 99.6,
  ramUsedBytes: PI_RAM_TOTAL_BYTES,
  ramTotalBytes: PI_RAM_TOTAL_BYTES,
  storage: WIDEST_STORAGE,
  llama: 'down',
  bge: 'down',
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
  return { title: LONGEST_TITLE, days, hasMore: true };
}

/** Each calendar by its `calendar` URL parameter. */
export const CALENDARS: Readonly<Record<string, CalendarPanel>> = {
  today: {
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
    title: 'Next event',
    days: [{ label: 'Friday 1 January', events: [event('10:00 AM to 11:30 AM', 'Haircut', NEXT)] }],
    hasMore: false,
  },
  'eight-today': { title: 'Today', days: [{ label: 'Today', events: EIGHT_TODAY }], hasMore: false },
  week: {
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
    title: 'Next events',
    days: EIGHT_TODAY.map((only, index) => ({ label: EIGHT_LABELS[index] ?? '', events: [only] })),
    hasMore: true,
  },
  'all-day': {
    title: 'Friday',
    days: [{ label: 'Friday 1 January', events: [event('All day', "New Year's Day")] }],
    hasMore: false,
  },
  untitled: {
    title: 'Tomorrow, morning',
    days: [{ label: 'Tomorrow', events: [event('9:00 AM to 10:00 AM', 'Busy', NEXT), event('11:00 AM to 11:30 AM', 'Busy')] }],
    hasMore: false,
  },
  places: {
    title: 'Dentist',
    days: [
      { label: 'Tomorrow', events: [event('2:00 PM to 3:00 PM', 'Dentist', { ...NEXT, place: 'Gurney Plaza, level 4' })] },
      { label: 'Friday 1 January', events: [event('10:00 AM to 11:30 AM', 'Dentist follow-up', { place: '12 Jalan Kelawai' })] },
      { label: 'Monday 4 January', events: [event('4:00 PM to 4:30 PM', 'Dentist for the children')] },
    ],
    hasMore: false,
  },
  // Every text at its limit, on as many days as events: one calendar per size.
  'longest-1': longest(1),
  'longest-2': longest(2),
  'longest-3': longest(3),
  'longest-4': longest(4),
  'longest-6': longest(6),
  'longest-8': longest(8),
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
