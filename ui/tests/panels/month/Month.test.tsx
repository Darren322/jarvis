import { act, useSyncExternalStore } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { JarvisLink } from '../../../src/link/link';
import type { CalendarEvent, MonthPanel } from '../../../src/link/protocol';
import { Month } from '../../../src/panels/month/Month';
import { latest, socketFactory } from '../../link/fakeSocket';
import { DECEMBER, FEBRUARY, JANUARY, monthLine, NOVEMBER } from '../../link/months';
import { ManualFrames } from '../../orb/fakes';
import { Mouse } from '../board/mouse';
import { cssSource } from '../cssSource';
import { FakeResizeObserver } from '../ring/fakes';

/** The width of the page; jsdom lays nothing out. */
const WIDTH = 500;
const OPEN = (month: string) => `{"type":"open_month","month":"${month}"}`;
const OPEN_WEEK = '{"type":"open_panel","panel":"calendar_week"}';

let container: HTMLDivElement;
let root: Root;
let frames: ManualFrames;
let mouse: Mouse;
let link: JarvisLink;
let sockets: ReturnType<typeof socketFactory>;
let now: number;

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(WIDTH);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  frames = new ManualFrames();
  mouse = new Mouse();
  now = 0;
  sockets = socketFactory();
  link = new JarvisLink({ createSocket: sockets.create });
  link.start();
  latest(sockets.sockets).open();
});

afterEach(async () => {
  await act(async () => root.unmount());
  link.stop();
  mouse.restore();
  container.remove();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function LiveMonth() {
  const view = useSyncExternalStore(link.subscribePanel, () => link.monthView);
  const opening = useSyncExternalStore(link.subscribePanel, () => link.openingPanel);
  return view === null ? null : (
    <Month view={view} onTurn={link.turnMonth} onWeek={() => link.openPanel('calendar_week')} isWeekOpening={opening === 'calendar_week'} frames={frames} />
  );
}

/** Jarvis sends a month, or any other line. */
const receive = (what: MonthPanel | string) =>
  act(async () => latest(sockets.sockets).receive(typeof what === 'string' ? what : monthLine(what)));

async function show(panel: MonthPanel) {
  await receive(panel);
  await act(async () => root.render(<LiveMonth />));
  await settle();
}

/** Lets time pass at 60 frames a second until nothing asks for a frame. Returns the frames it took. */
async function settle(): Promise<number> {
  let count = 0;
  while (frames.pending > 0 && count < 600) {
    now += 1000 / 60;
    await act(async () => frames.tick(now));
    count += 1;
  }
  return count;
}

const sent = () => latest(sockets.sockets).sent;
const plain = (text: string | null | undefined) => (text ?? '').replaceAll('\u00a0', ' ');

function find<T extends Element = HTMLElement>(selector: string): T {
  const found = container.querySelector<T>(selector);
  if (found === null) {
    throw new Error(`no ${selector}`);
  }
  return found;
}

const group = () => find('[role="group"]');
const title = () => find('h2').textContent;
const button = (name: string) => {
  const found = [...container.querySelectorAll('button')].find((each) => (each.ariaLabel ?? each.textContent) === name);
  if (found === undefined) {
    throw new Error(`no button ${name}`);
  }
  return found;
};
/** The page in front: the others cannot be reached. */
const front = () => find('[role="group"] > div > div:not([inert])');
const days = () => [...front().querySelectorAll<HTMLButtonElement>('button')];
const day = (number: number) => {
  const found = days()[number - 1];
  if (found === undefined) {
    throw new Error(`no day ${number}`);
  }
  return found;
};
/** The day that is open over the month. */
const list = () => container.querySelector('article');
/** How far the strip stands from the page in front, in pages; more shows what comes after it. */
const pulled = () => {
  const track = group().firstElementChild as HTMLElement;
  const at = -Number(/translateX\((.*)%\)/.exec(track.style.transform)?.[1]);
  // Rounded, and without a minus before a zero.
  return Math.round((at - Number.parseFloat((front() as HTMLElement).style.left)) * 10) / 1000 + 0;
};

const click = (name: string) => act(async () => button(name).click());

/** The time the next events happen at, in milliseconds. */
const at = (timeMs: number) => vi.spyOn(Event.prototype, 'timeStamp', 'get').mockReturnValue(timeMs);

/** A finger on `target` that moves by `x` and `y` in 10 steps of 10 ms, and stays until `lift`. */
async function drag(target: Element, x: number, y = 0) {
  at(1000);
  await mouse.down(target, [300, 200]);
  for (let step = 1; step <= 10; step += 1) {
    at(1000 + step * 10);
    await mouse.move([300 + (x * step) / 10, 200 + (y * step) / 10]);
  }
  now += 1000 / 60;
  await act(async () => frames.tick(now));
}

/** The finger lifts after it held still for `restMs`: from 100 on it has no speed left. */
async function lift(restMs = 0) {
  at(1100 + restMs);
  await mouse.up();
}

async function key(name: string, target: Element = document.activeElement ?? group()) {
  await act(async () => {
    target.dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true }));
  });
}

const event = (name: string): CalendarEvent => ({ time: '2:00 PM to 3:00 PM', title: name, place: null, next: false });
/** December with these events on its days, by number; `total` says how many there are of each. */
function busy(events: Readonly<Record<number, readonly CalendarEvent[]>>, totals: Readonly<Record<number, number>> = {}, more: Partial<MonthPanel> = {}): MonthPanel {
  return {
    ...DECEMBER,
    days: DECEMBER.days.map((each, index) => {
      const own = events[index + 1] ?? [];
      return { ...each, events: own, total: totals[index + 1] ?? own.length };
    }),
    ...more,
  };
}

describe('a month', () => {
  test('has its name, a week that begins on Monday, and every day in its place', async () => {
    await show(DECEMBER);
    expect(title()).toBe('Title of 2026-12');
    expect(container.textContent).toContain('MonTueWedThuFriSatSun');
    expect(days().map((each) => each.querySelector('span')?.textContent)).toEqual(Array.from({ length: 31 }, (_, index) => `${index + 1}`));
    // One blank: the 1st stands under the second weekday, and the others follow.
    expect([day(1).style.gridColumnStart, day(2).style.gridColumnStart]).toEqual(['2', '']);
  });

  test.each([0, 6])('with %i blanks the 1st stands that far from Monday', async (blanks) => {
    await show({ ...DECEMBER, blanks });
    expect(day(1).style.gridColumnStart).toBe(`${blanks + 1}`);
  });

  test('says of each day what is on it, with a dot for each event up to three', async () => {
    const four = [1, 2, 3, 4].map((number) => event(`Event ${number}`));
    await show(busy({ 1: four.slice(0, 1), 2: four.slice(0, 3), 3: four, 4: four }, { 4: 90 }));
    expect([1, 2, 3, 4, 5].map((number) => day(number).ariaLabel)).toEqual([
      'Day 1, 1 event',
      'Day 2, 3 events',
      'Day 3, 4 events',
      'Day 4, 90 events',
      'Day 5, nothing planned',
    ]);
    expect([1, 2, 3, 4, 5].map((number) => day(number).querySelectorAll('i').length)).toEqual([1, 3, 3, 3, 0]);
  });

  test('marks today, in words and as the date, and no other day', async () => {
    await show(DECEMBER);
    expect(days().filter((each) => each.ariaCurrent === 'date')).toEqual([day(29)]);
    expect(day(29).ariaLabel).toBe('Day 29, today, nothing planned');
    // A filled box, not only another colour of the text.
    expect(cssSource('panels/month/month.css')).toMatch(/\.month-day-today \.month-number \{\s*background:/);
  });

  test('a day that was not read is never shown as free, on the grid or opened', async () => {
    await show({ ...DECEMBER, knownDays: 17 });
    expect([day(17).ariaLabel, day(18).ariaLabel, plain(day(18).textContent)]).toEqual(['Day 17, nothing planned', 'Day 18, not read', '18?']);
    await act(async () => day(18).click());
    expect(list()?.textContent).toContain('This day was not read.');
    expect(list()?.textContent).not.toContain('Nothing planned');
  });
});

describe('a day', () => {
  test('a tap opens its events over the month, and the button leads back', async () => {
    await show(busy({ 18: [event('Dentist'), event('<img src=x onerror=alert(1)>')] }));
    await drag(day(18), 5, 5);
    await lift();
    expect([...(list()?.querySelectorAll('li li') ?? [])].map((each) => plain(each.textContent))).toEqual([
      '2:00 PM to 3:00 PMDentist',
      '2:00 PM to 3:00 PM<img src=x onerror=alert(1)>',
    ]);
    expect([plain(list()?.querySelector('h2')?.textContent), container.querySelector('img'), group().hasAttribute('inert')]).toEqual(['Day 18', null, true]);
    await click('Back to Title of 2026-12');
    expect([list(), group().hasAttribute('inert'), sent()]).toEqual([null, false, []]);
  });

  test('says how many events are not shown, and nothing when all are', async () => {
    const eight = Array.from({ length: 8 }, (_, index) => event(`Event ${index + 1}`));
    await show(busy({ 1: eight, 2: eight }, { 2: 11 }));
    await act(async () => day(1).click());
    expect([list()?.querySelectorAll('li li').length, list()?.textContent?.includes('not shown')]).toEqual([8, false]);
    await key('Escape');
    await act(async () => day(2).click());
    expect(list()?.textContent).toContain('3 more not shown');
  });

  test('without events it says so', async () => {
    await show(DECEMBER);
    await act(async () => day(3).click());
    expect(list()?.textContent).toContain('Nothing planned');
  });
});

describe('a swipe', () => {
  test('the page follows the finger, and a long pull turns it without opening the day it began on', async () => {
    await show(DECEMBER);
    await drag(day(18), -200);
    expect(pulled()).toBeCloseTo(0.4);
    expect([sent(), title()]).toEqual([[], 'Title of 2026-12']);
    await lift(200);
    expect([sent(), title(), list()]).toEqual([[OPEN('2027-01')], 'January 2027', null]);
    expect(await settle()).toBeGreaterThan(5);
    expect(pulled()).toBe(0);
  });

  test('to the right it goes to the month before', async () => {
    await show(DECEMBER);
    await drag(day(18), 200);
    await lift(200);
    expect([sent(), title()]).toEqual([[OPEN('2026-11')], 'November 2026']);
  });

  // The page turns from a third of its width on, 150 of these 500 pixels.
  test.each([
    ['149 px and a stop', -149, 200, []],
    ['150 px and a stop', -150, 200, [OPEN('2027-01')]],
    ['a quick flick of 40 px', -40, 0, [OPEN('2027-01')]],
  ])('%s', async (_, x, restMs, expected) => {
    await show(DECEMBER);
    await drag(day(18), x);
    await lift(restMs);
    await settle();
    expect([sent(), pulled(), list()]).toEqual([expected, 0, null]);
  });

  test('down the page, or taken away by the browser, it does nothing', async () => {
    await show(DECEMBER);
    await drag(day(18), 10, 200);
    await lift();
    await drag(day(18), -200);
    await mouse.cancel();
    await settle();
    expect([sent(), title(), list(), pulled()]).toEqual([[], 'Title of 2026-12', null, 0]);
  });

  test('at the end of what can be opened the page gives way a little and springs back', async () => {
    await show({ ...DECEMBER, next: null });
    await drag(day(18), -400);
    expect(pulled()).toBeGreaterThan(0);
    expect(pulled()).toBeLessThan(0.1);
    await lift();
    await settle();
    expect([sent(), pulled(), button('Next month').ariaDisabled, button('Previous month').ariaDisabled]).toEqual([[], 0, 'true', 'false']);
  });

  test('a finger that stops a page on its way opens no day', async () => {
    await show(DECEMBER);
    await click('Next month');
    await receive(JANUARY);
    now += 16;
    await act(async () => frames.tick(now));
    now += 16;
    await act(async () => frames.tick(now));
    expect(pulled()).toBeLessThan(0);
    await drag(day(5), 0);
    await lift();
    expect(list()).toBeNull();
    await settle();
    await drag(day(5), 0);
    await lift();
    expect(plain(list()?.querySelector('h2')?.textContent)).toBe('Day 5');
  });

  test('its month may come while the next finger is down: that one goes on', async () => {
    await show(DECEMBER);
    await click('Next month');
    await settle();
    await drag(front(), -200);
    await receive(JANUARY);
    expect(pulled()).toBeCloseTo(0.4);
    await lift(200);
    expect(sent()).toEqual([OPEN('2027-01'), OPEN('2027-02')]);
  });

  test('a page that goes back while a finger holds it lets go of the finger', async () => {
    await show(DECEMBER);
    await click('Next month');
    await settle();
    await drag(front(), -200);
    await receive('{"type":"month_refused","month":"2027-01","reason":"No."}');
    await lift(200);
    await settle();
    expect([title(), pulled(), sent()]).toEqual(['Title of 2026-12', 0, [OPEN('2027-01')]]);
    await drag(day(18), 0);
    await lift();
    expect(list()).not.toBeNull();
  });
});

describe('a month that is still read', () => {
  test('its name shows at once on an empty grid, until its days come', async () => {
    await show(DECEMBER);
    await click('Next month');
    expect([title(), days(), front().textContent, group().ariaBusy]).toEqual(['January 2027', [], 'January 2027Reading…', 'true']);
    await receive(JANUARY);
    expect([title(), days().length, group().ariaBusy]).toEqual(['Title of 2027-01', 31, 'false']);
  });

  test('beyond it is a month whose name only Jarvis knows, so none is made up', async () => {
    await show(DECEMBER);
    await click('Next month');
    await click('Next month');
    expect([title(), sent()]).toEqual(['After January 2027', [OPEN('2027-01')]]);
    await receive(JANUARY);
    expect([title(), sent()]).toEqual(['February 2027', [OPEN('2027-01'), OPEN('2027-02')]]);
    await receive(FEBRUARY);
    await settle();
    expect([title(), days().length, pulled()]).toEqual(['Title of 2027-02', 31, 0]);
  });

  test('the month he comes back to shows its days at once', async () => {
    await show(DECEMBER);
    await click('Previous month');
    await click('Next month');
    expect([title(), days().length]).toEqual(['Title of 2026-12', 31]);
    await receive(NOVEMBER);
    expect(title()).toBe('Title of 2026-12');
  });

  test('the month he leaves keeps its days until it is out of sight, and is then forgotten', async () => {
    await show(busy({ 3: [event('Dentist')] }));
    await click('Next month');
    await receive(JANUARY);
    expect(container.querySelectorAll('[aria-label="Day 3, 1 event"]')).toHaveLength(1);
    await settle();
    expect(container.querySelectorAll('[aria-label="Day 3, 1 event"]')).toHaveLength(0);
  });

  test('refused, the month before is back and the reason is said', async () => {
    await show(DECEMBER);
    await click('Next month');
    await receive('{"type":"month_refused","month":"2027-01","reason":"I can\'t <b>reach</b> it."}');
    expect([title(), days().length, find('[role="status"]').textContent]).toEqual(['Title of 2026-12', 31, "I can't <b>reach</b> it."]);
  });
});

describe('the way to the week', () => {
  test('asks for the ring, and is busy until it comes', async () => {
    await show(DECEMBER);
    await click('Week');
    expect([sent(), button('Week').ariaBusy, title()]).toEqual([[OPEN_WEEK], 'true', 'Title of 2026-12']);
  });
});

describe('the keys', () => {
  /** The day the keys stand on, as a screen reader hears it. */
  const active = () => document.getElementById(group().getAttribute('aria-activedescendant') ?? '')?.ariaLabel;

  test('begin on today and go over the days, never past an end', async () => {
    await show(DECEMBER);
    expect([document.activeElement, active()]).toEqual([group(), 'Day 29, today, nothing planned']);
    const seen: (string | undefined)[] = [];
    for (const name of ['ArrowDown', 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowUp', 'ArrowLeft']) {
      await key(name);
      seen.push(active()?.split(',')[0]);
    }
    expect(seen).toEqual(['Day 29', 'Day 30', 'Day 31', 'Day 31', 'Day 24', 'Day 23']);
  });

  test('begin on the 1st of a month without today', async () => {
    await show(JANUARY);
    expect(active()).toBe('Day 1, nothing planned');
  });

  test('Enter opens the day, Escape goes back, and the arrows still work', async () => {
    await show(DECEMBER);
    await key('ArrowRight');
    await key('Enter');
    expect(plain(list()?.querySelector('h2')?.textContent)).toBe('Day 30');
    await key('Escape');
    expect([list(), document.activeElement]).toEqual([null, group()]);
    await key('ArrowRight');
    expect(active()).toBe('Day 31, nothing planned');
  });

  test('Page Up and Page Down change the month, and keep the keys', async () => {
    await show(DECEMBER);
    await key('PageDown');
    expect([title(), document.activeElement]).toEqual(['January 2027', group()]);
    await key('Enter');
    expect(list()).toBeNull();
    await key('PageUp');
    await key('PageUp');
    expect([title(), sent()]).toEqual(['November 2026', [OPEN('2027-01'), OPEN('2026-12'), OPEN('2026-11')]]);
  });
});

describe('at rest', () => {
  test('no frame is asked for before, between or after what moves', async () => {
    await show(DECEMBER);
    expect(frames.pending).toBe(0);
    await click('Next month');
    await settle();
    expect(frames.pending).toBe(0);
    await receive(JANUARY);
    await settle();
    expect(frames.pending).toBe(0);
    expect(cssSource('panels/month/month.css')).not.toMatch(/infinite/);
  });

  test('with reduced motion the next month is there at once', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    await show(DECEMBER);
    await click('Next month');
    expect(await settle()).toBe(1);
    expect([title(), pulled()]).toEqual(['January 2027', 0]);
  });
});
