/**
 * The other end of the link for the preview of the calendar: it opens at a month
 * and answers turns as calendar 08 says Jarvis does. Working out dates is his
 * part, so it is done here and nowhere in the UI. For it, today is 29 December 2026.
 */
import type { SocketLike } from '../link/link';
import { type CalendarPanel, type FromOrb, MAX_MONTH_DAY_EVENTS, type Timer } from '../link/protocol';
import type { Answers } from './pretendJarvis';

const TODAY = { month: '2026-12', day: 29 };
const MONTHS_BACK = 12;
const MONTHS_AHEAD = 24;
const ANSWER_MS = 40;
const SLOW_ANSWER_MS = 1500;
const REASON = "I can't reach your calendar.";
const LONGEST_REASON = `${REASON} It did not answer in time, so ask me again when the internet is back, sir. Really.`;

type Event = readonly [time: string, title: string];

const EVENTS: readonly Event[] = [
  ['9:00 AM to 9:30 AM', 'Stand-up'],
  ['2:00 PM to 3:00 PM', 'Dentist'],
  ['All day', "Mum's birthday"],
  ['7:30 PM to 9:00 PM', 'Badminton with Wei Jie and the others at the court behind the school'],
  ['10:00 AM to 11:30 AM', 'Review'],
];
/** 11 events on one day: three more than are sent. */
const BUSY_DAY = '2026-12-18';
/** So many events that only the first days are read. */
const CROWDED = { month: '2027-03', knownDays: 17 };
const EMPTY = '2027-02';

function eventsOf(month: string, day: number): readonly Event[] {
  if (`${month}-${day}` === BUSY_DAY) {
    return Array.from({ length: 11 }, (_, index) => EVENTS[index % EVENTS.length] ?? ['All day', 'Busy']);
  }
  if (month === EMPTY || (month === CROWDED.month && day > CROWDED.knownDays)) {
    return [];
  }
  const count = month === CROWDED.month ? 6 : [0, 1, 0, 2, 0, 0, 4, 0, 1, 0, 0][(day * 7 + Number(month.slice(5))) % 11];
  return EVENTS.slice(0, count);
}

const nameOf = (date: Date) => `${date.getFullYear()}-${`${date.getMonth() + 1}`.padStart(2, '0')}`;

/** The month `steps` from `month`, or `null` when it cannot be opened. */
function neighbour(month: string, steps: number): string | null {
  const from = (name: string) => Number(name.slice(0, 4)) * 12 + Number(name.slice(5));
  const away = from(month) + steps - from(TODAY.month);
  return away < -MONTHS_BACK || away > MONTHS_AHEAD ? null : nameOf(new Date(Number(month.slice(0, 4)), Number(month.slice(5)) - 1 + steps, 1));
}

function monthMessage(month: string): object {
  const year = Number(month.slice(0, 4));
  const index = Number(month.slice(5)) - 1;
  const words = (day: number, options: Intl.DateTimeFormatOptions) => new Date(year, index, day).toLocaleDateString('en-GB', options).replace(',', '');
  const length = new Date(year, index + 1, 0).getDate();
  const previous = neighbour(month, -1);
  const next = neighbour(month, 1);
  return {
    type: 'show_month',
    month,
    title: words(1, { month: 'long', year: 'numeric' }),
    ...(previous === null ? {} : { previous }),
    ...(next === null ? {} : { next }),
    blanks: (new Date(year, index, 1).getDay() + 6) % 7,
    known_days: month === CROWDED.month ? CROWDED.knownDays : length,
    days: Array.from({ length }, (_, at) => {
      const events = eventsOf(month, at + 1);
      return {
        label: words(at + 1, { weekday: 'long', day: 'numeric', month: 'long' }),
        today: month === TODAY.month && at + 1 === TODAY.day,
        total: events.length,
        events: events.slice(0, MAX_MONTH_DAY_EVENTS).map(([time, title], place) => ({ time, title, next: month === TODAY.month && at + 1 === TODAY.day && place === 1 })),
      };
    }),
  };
}

export class PretendCalendar implements SocketLike {
  onopen: ((event: globalThis.Event) => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: ((event: globalThis.Event) => void) | null = null;
  readonly #week: CalendarPanel;
  readonly #answers: Answers;
  /** What is being read. Whatever is asked for next drops it. */
  #reading: ReturnType<typeof setTimeout> | undefined;

  constructor(month: string, week: CalendarPanel, timers: readonly Timer[], answers: Answers) {
    this.#week = week;
    this.#answers = answers;
    queueMicrotask(() => {
      this.onopen?.(new Event('open'));
      const wireTimers = timers.map(({ id, label, endsAtMs, state }) => ({ id, ...(label === null ? {} : { label }), ends_at_ms: endsAtMs, state }));
      this.#tell({ type: 'timers', timers: wireTimers });
      this.#tell(monthMessage(month));
    });
  }

  send(data: string): void {
    console.info(data);
    const message = JSON.parse(data) as FromOrb;
    if (message.type === 'panel_closed') {
      clearTimeout(this.#reading);
    } else if (message.type === 'open_panel' && message.panel === 'calendar') {
      this.#answer(monthMessage(TODAY.month));
    } else if (message.type === 'open_panel' && message.panel === 'calendar_week') {
      const days = this.#week.days.map(({ label, events }) => ({
        label,
        events: events.map(({ place, ...event }) => ({ ...event, ...(place === null ? {} : { place }) })),
      }));
      this.#answer({ type: 'show_calendar', view: 'ring', title: this.#week.title, days, has_more: this.#week.hasMore });
    } else if (message.type === 'open_month' && this.#answers !== 'never') {
      const { month } = message;
      // The longest reason for every other month.
      const reason = Number(month.slice(5)) % 2 === 0 ? LONGEST_REASON : REASON;
      this.#answer(this.#answers === 'no' ? { type: 'month_refused', month, reason } : monthMessage(month));
    }
  }

  close(): void {}

  #answer(message: object): void {
    clearTimeout(this.#reading);
    this.#reading = setTimeout(() => this.#tell(message), this.#answers === 'slow' ? SLOW_ANSWER_MS : ANSWER_MS);
  }

  #tell(message: object): void {
    this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(message) }));
  }
}
