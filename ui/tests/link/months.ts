import type { MonthPanel } from '../../src/link/protocol';

/** A month of 31 days with nothing planned, in the middle of what can be opened, with today on its 29th if `isNow`. */
export function month(name: string, previous: string | null, next: string | null, isNow = false): MonthPanel {
  const days = Array.from({ length: 31 }, (_, index) => ({ label: `Day ${index + 1}`, today: isNow && index === 28, total: 0, events: [] }));
  return { month: name, title: `Title of ${name}`, previous, next, blanks: 1, knownDays: 31, days };
}

export const NOVEMBER = month('2026-11', '2026-10', '2026-12');
/** The month of today. */
export const DECEMBER = month('2026-12', '2026-11', '2027-01', true);
export const JANUARY = month('2027-01', '2026-12', '2027-02');
export const FEBRUARY = month('2027-02', '2027-01', '2027-03');

/** The line Jarvis sends a month in. */
export function monthLine({ knownDays, previous, next, days, ...rest }: MonthPanel): string {
  return JSON.stringify({
    type: 'show_month',
    ...rest,
    ...(previous === null ? {} : { previous }),
    ...(next === null ? {} : { next }),
    known_days: knownDays,
    days: days.map((day) => ({ ...day, events: day.events.map(({ time, title, next: isNext }) => ({ time, title, next: isNext })) })),
  });
}
