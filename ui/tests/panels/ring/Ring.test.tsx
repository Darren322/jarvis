import { act, Profiler } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { CalendarDay, CalendarEvent, CalendarPanel } from '../../../src/link/protocol';
import { Calendar } from '../../../src/panels/Calendar';
import { ManualFrames } from '../../orb/fakes';
import { cssSource } from '../cssSource';
import { FakeResizeObserver, pointer, swipe } from './fakes';

/** The front card's width in the wide Panel; a day is then about 258 px of finger. */
const CARD_WIDTH = 252;
const LABELS = ['Today', 'Tomorrow', 'Thursday 31 December', 'Friday 1 January', 'Saturday 2 January', 'Sunday 3 January', 'Monday 4 January', 'Tuesday 5 January'];

let container: HTMLDivElement;
let root: Root;
let frames: ManualFrames;
let now: number;
let commits: number;

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(CARD_WIDTH);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  frames = new ManualFrames();
  now = 0;
  commits = 0;
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function event(title: string, more: Partial<CalendarEvent> = {}): CalendarEvent {
  return { time: 'All day', title, place: null, next: false, ...more };
}

/** A ring of `count` days; each has one event, named after its number, unless `days` says otherwise. */
function ring(count: number, days: Readonly<Record<number, readonly CalendarEvent[]>> = {}, hasMore = false): CalendarPanel {
  const all = LABELS.slice(0, count).map((label, day): CalendarDay => ({ label, events: days[day] ?? [event(`Event ${day}`)] }));
  return { view: 'ring', title: 'This week', days: all, hasMore };
}

async function show(panel: CalendarPanel, onSpin?: () => void) {
  await act(async () =>
    root.render(
      <Profiler id="ring" onRender={() => (commits += 1)}>
        <Calendar panel={panel} onSpin={onSpin} frames={frames} />
      </Profiler>,
    ),
  );
}

/** Lets `seconds` pass at 60 frames a second, as long as the ring asks for frames. */
async function pass(seconds: number) {
  await act(async () => {
    for (let frame = 0; frame < seconds * 60 && frames.pending > 0; frame += 1) {
      now += 1000 / 60;
      frames.tick(now);
    }
  });
}

const plain = (text: string | null | undefined) => (text ?? '').replaceAll('\u00a0', ' ');

function find<T extends Element = HTMLElement>(selector: string): T {
  const found = container.querySelector<T>(selector);
  if (found === null) {
    throw new Error(`no ${selector}`);
  }
  return found;
}

const theRing = () => find('[role="group"]');
const card = (day: number) => find(`article:nth-of-type(${day + 1})`);
const button = (name: 'Previous day' | 'Next day') => find<HTMLButtonElement>(`button[aria-label="${name}"]`);

/** The days a screen reader can reach: their labels. */
const readable = () => [...container.querySelectorAll('article:not([aria-hidden="true"]) h3')].map((label) => plain(label.textContent));
/** What the footer names, and what was said aloud. */
const footer = () => plain(find('footer p').textContent);
const said = () => plain(find('[role="status"]').textContent);

async function press(name: 'Previous day' | 'Next day') {
  await act(async () => button(name).click());
}

async function key(name: string, target: Element = theRing()) {
  const down = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true });
  await act(async () => {
    target.dispatchEvent(down);
  });
  return down;
}

describe('what it shows', () => {
  test('it opens at the first day, the only one that is read, and stands still', async () => {
    await show(ring(7));
    expect(find('h2').textContent).toBe('This week');
    expect(readable()).toEqual(['Today']);
    expect([footer(), said()]).toEqual(['Today', 'Today']);
    expect(frames.pending).toBe(0);
  });

  test('the front day shows its events with time, title, place and which is next', async () => {
    await show(ring(2, { 0: [event('Dentist', { time: '2:00 PM to 3:00 PM', place: 'Gurney Plaza', next: true }), event('Busy')] }));
    expect([...card(0).querySelectorAll('li')].map((item) => [...item.querySelectorAll('p')].map((text) => plain(text.textContent)))).toEqual([
      ['2:00 PM to 3:00 PM', 'Next Dentist', 'Gurney Plaza'],
      ['All day', 'Busy'],
    ]);
  });

  test('a day without events says so', async () => {
    await show(ring(3, { 1: [] }));
    expect(card(1).textContent).toBe('TomorrowNothing planned');
  });

  test('a label breaks before its number and never after it', async () => {
    await show(ring(3));
    expect(card(2).querySelector('h3')?.textContent).toBe('Thursday 31\u00a0December');
  });

  test('the heading says that not everything is shown, without a number, and nothing when it is', async () => {
    await show(ring(3, {}, true));
    expect(find('h2').textContent).toBe('This weekNot everything is shown');
    await show(ring(3));
    expect(find('h2').textContent).toBe('This week');
  });

  test("a stranger's title and place are text, never markup", async () => {
    await show(ring(2, { 0: [event('<img src=x onerror=alert(1)>', { place: '<b>here</b>' })] }));
    expect(card(0).textContent).toContain('<img src=x onerror=alert(1)><b>here</b>');
    expect(container.querySelector('img, b')).toBeNull();
  });

  test('the ring has a name', async () => {
    await show(ring(7));
    expect(theRing().getAttribute('aria-label')).toBe('This week, day by day');
  });
});

describe('turning', () => {
  test('the buttons go a day on and a day back', async () => {
    await show(ring(7));
    await press('Next day');
    await press('Next day');
    await pass(3);
    expect([readable(), footer(), said()]).toEqual([['Thursday 31 December'], 'Thursday 31 December', 'Thursday 31 December']);
    await press('Previous day');
    await pass(3);
    expect(readable()).toEqual(['Tomorrow']);
    expect(frames.pending).toBe(0);
  });

  test('seven days go round, and no button is disabled', async () => {
    await show(ring(7));
    expect(button('Previous day').getAttribute('aria-disabled')).toBe('false');
    await press('Previous day');
    await pass(3);
    expect(footer()).toBe('Monday 4 January');
    expect(button('Next day').getAttribute('aria-disabled')).toBe('false');
  });

  test('six days end at both sides, where the button is disabled and does nothing', async () => {
    await show(ring(6));
    const ends = () => [button('Previous day'), button('Next day')].map((end) => end.getAttribute('aria-disabled'));
    expect(ends()).toEqual(['true', 'false']);
    await press('Previous day');
    await pass(3);
    expect(footer()).toBe('Today');
    for (let day = 0; day < 5; day += 1) {
      await press('Next day');
    }
    await pass(5);
    expect([footer(), ends()]).toEqual(['Sunday 3 January', ['false', 'true']]);
  });

  test('a single day has nowhere to go', async () => {
    await show(ring(1));
    expect([button('Previous day'), button('Next day')].map((end) => end.getAttribute('aria-disabled'))).toEqual(['true', 'true']);
    await swipe(theRing(), [600, 200], [200, 200], 80);
    await pass(5);
    expect(footer()).toBe('Today');
  });

  test('the arrow keys turn it at once after it opens, also from a button and at an end', async () => {
    await show(ring(2));
    expect(document.activeElement).toBe(theRing());
    const down = await key('ArrowRight');
    await pass(3);
    expect([footer(), down.defaultPrevented]).toEqual(['Tomorrow', true]);
    button('Next day').focus();
    await key('ArrowRight', button('Next day'));
    await pass(3);
    expect([footer(), document.activeElement]).toEqual(['Tomorrow', button('Next day')]);
    await key('ArrowLeft', button('Next day'));
    await pass(3);
    expect(footer()).toBe('Today');
    expect((await key('a')).defaultPrevented).toBe(false);
  });

  test('it takes the focus from nothing else', async () => {
    const other = document.createElement('button');
    document.body.append(other);
    other.focus();
    await show(ring(2));
    expect(document.activeElement).toBe(other);
    other.remove();
  });

  test('a tap on a day beside the front one brings it to the front, and on the front one does nothing', async () => {
    await show(ring(7));
    const tap = async (day: number) => {
      const at = { x: 300, y: 200, timeMs: 0 };
      await pointer(card(day), 'pointerdown', at);
      await pointer(card(day), 'pointerup', { ...at, timeMs: 50 });
      await pass(3);
    };
    await tap(1);
    expect(footer()).toBe('Tomorrow');
    await tap(0);
    expect(footer()).toBe('Today');
    await tap(6);
    expect(footer()).toBe('Monday 4 January');
    await tap(6);
    expect(footer()).toBe('Monday 4 January');
  });

  test('a finger drags it: the footer follows, and it is said only when it stands', async () => {
    await show(ring(7));
    await pointer(card(0), 'pointerdown', { x: 600, y: 200, timeMs: 0 });
    await pointer(theRing(), 'pointermove', { x: 430, y: 205, timeMs: 500 });
    await pass(1);
    expect([footer(), said(), frames.pending]).toEqual(['Tomorrow', 'Today', 0]);
    await pointer(theRing(), 'pointerup', { x: 430, y: 205, timeMs: 1000 });
    await pass(3);
    expect([footer(), said()]).toEqual(['Tomorrow', 'Tomorrow']);
  });

  test('a short drag falls back, a throw runs on past the next days', async () => {
    await show(ring(7));
    await pointer(card(0), 'pointerdown', { x: 600, y: 200, timeMs: 0 });
    await pointer(theRing(), 'pointermove', { x: 500, y: 200, timeMs: 500 });
    await pointer(theRing(), 'pointerup', { x: 500, y: 200, timeMs: 1000 });
    await pass(3);
    expect(footer()).toBe('Today');
    await swipe(theRing(), [600, 200], [400, 200], 100);
    await pass(5);
    expect(['Friday 1 January', 'Saturday 2 January', 'Sunday 3 January']).toContain(footer());
  });

  test('a second finger is ignored, and a finger the browser takes away lets go', async () => {
    await show(ring(7));
    await pointer(card(0), 'pointerdown', { x: 600, y: 200, timeMs: 0 });
    await pointer(card(0), 'pointerdown', { x: 100, y: 200, timeMs: 10, pointerId: 2 });
    await pointer(theRing(), 'pointermove', { x: 900, y: 200, timeMs: 20, pointerId: 2 });
    await pointer(theRing(), 'pointerup', { x: 900, y: 200, timeMs: 30, pointerId: 2 });
    await pointer(theRing(), 'pointermove', { x: 400, y: 200, timeMs: 400 });
    await pointer(theRing(), 'pointercancel', { x: 0, y: 0, timeMs: 410 });
    await pass(3);
    expect(footer()).toBe('Tomorrow');
  });

  test('a finger that goes mostly down scrolls the front day and does not turn', async () => {
    await show(ring(7));
    const list = card(0).querySelector('ul');
    await pointer(card(0), 'pointerdown', { x: 400, y: 300, timeMs: 0 });
    await pointer(theRing(), 'pointermove', { x: 370, y: 180, timeMs: 500 });
    await pass(1);
    expect(list?.scrollTop).toBe(120);
    await pointer(theRing(), 'pointermove', { x: 100, y: 180, timeMs: 600 });
    await pointer(theRing(), 'pointerup', { x: 100, y: 180, timeMs: 1000 });
    await pass(3);
    expect([footer(), list?.scrollTop]).toEqual(['Today', 120]);
  });

  test('React renders when another day comes to the front, not for a frame', async () => {
    await show(ring(7));
    await pointer(card(0), 'pointerdown', { x: 600, y: 200, timeMs: 0 });
    const before = commits;
    for (let x = 599; x > 490; x -= 1) {
      await pointer(theRing(), 'pointermove', { x, y: 200, timeMs: 600 - x });
      await pass(0.02);
    }
    expect(find('.ring-rig').style.transform).not.toContain('rotateY(0rad)');
    expect(commits).toBe(before);
  });
});

describe('the Orb', () => {
  test('is made dizzy once by a hard throw, and not by a small one', async () => {
    const onSpin = vi.fn();
    await show(ring(7), onSpin);
    await swipe(theRing(), [600, 200], [400, 200], 100);
    await pass(5);
    expect(onSpin).not.toHaveBeenCalled();
    await swipe(theRing(), [700, 200], [200, 200], 100);
    await pass(5);
    expect(onSpin).toHaveBeenCalledTimes(1);
  });
});

describe('with reduced motion', () => {
  test('it is at the day in the next frame', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    await show(ring(7));
    await press('Next day');
    await pass(1 / 60);
    expect([footer(), said(), frames.pending]).toEqual(['Tomorrow', 'Tomorrow', 0]);
  });

  test('it does not swing open', () => {
    expect(cssSource('panels/ring/ring.css')).toMatch(/prefers-reduced-motion: reduce\) \{\s*\.ring-middle \{\s*animation: none;/);
  });
});

test('a day with more than fits says so, until its last event shows', async () => {
  vi.spyOn(Element.prototype, 'scrollHeight', 'get').mockReturnValue(400);
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(230);
  await show(ring(2));
  expect(card(0).textContent).toContain('More');
  const list = card(0).querySelector('ul');
  if (list === null) {
    throw new Error('no events');
  }
  await act(async () => {
    list.scrollTop = 170;
    list.dispatchEvent(new Event('scroll'));
  });
  expect(card(0).textContent).not.toContain('More');
});
