import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { BoardCard, BoardColumn, BoardPanel } from '../../../src/link/protocol';
import { Board } from '../../../src/panels/board/Board';
import { ManualFrames } from '../../orb/fakes';
import { cssSource } from '../cssSource';
import { FakeResizeObserver, pointer, swipe } from '../ring/fakes';

let container: HTMLDivElement;
let root: Root;
let frames: ManualFrames;
let now: number;

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  frames = new ManualFrames();
  now = 0;
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const card = (title: string, more: Partial<BoardCard> = {}): BoardCard => ({
  area: 'Timers 11',
  title,
  note: null,
  goal: null,
  checks: [],
  met: 0,
  total: 0,
  ...more,
});
const column = (cards: readonly BoardCard[], total = cards.length): BoardColumn => ({ total, cards });

const CALENDAR = card('The Calendar Panel', {
  area: 'Google Calendar 04',
  note: 'after the deploy',
  goal: 'a Panel made for events.',
  checks: [
    { text: 'Darren has seen it', met: false },
    { text: 'It opens over the camera', met: true },
  ],
  met: 2,
  total: 4,
});
const BOARD: BoardPanel = {
  asOf: 'Files of 29 December',
  todo: column([card('Rename a timer'), card('Touching the Panels', { area: 'Planned' })], 5),
  doing: column([]),
  waiting: column([CALENDAR]),
  done: 70,
};

async function show(panel: BoardPanel = BOARD) {
  await act(async () => root.render(<Board panel={panel} frames={frames} />));
}

/** Lets `seconds` pass at 60 frames a second, as long as something asks for frames. */
async function pass(seconds: number) {
  await act(async () => {
    for (let frame = 0; frame < seconds * 60 && frames.pending > 0; frame += 1) {
      now += 1000 / 60;
      frames.tick(now);
    }
  });
}

function find<T extends Element = HTMLElement>(selector: string, within: ParentNode = container): T {
  const found = within.querySelector<T>(selector);
  if (found === null) {
    throw new Error(`no ${selector}`);
  }
  return found;
}

const theColumn = (name: string) => find(`section[aria-label="${name}"]`);
const list = (name: string) => find('.scroll-content', theColumn(name));
/** The texts of the elements directly in `element` that hold any. */
const texts = (element: Element) => [...element.children].map((child) => child.textContent).filter((text) => text !== '');
const button = (title: string) => {
  const found = [...container.querySelectorAll('button')].find((each) => each.textContent?.includes(title));
  if (found === undefined) {
    throw new Error(`no button with ${title}`);
  }
  return found;
};
const opened = () => container.querySelector('article');

/** The click a browser sends after a finger, which has a `detail` and a key's has not. */
async function click(target: Element) {
  await act(async () => {
    target.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }));
  });
}

async function tap(target: Element, pointerId = 1) {
  await pointer(target, 'pointerdown', { x: 100, y: 100, timeMs: 1000, pointerId });
  await pointer(target, 'pointerup', { x: 100, y: 100, timeMs: 1050, pointerId });
  await click(target);
}

async function press(key: string, target: Element) {
  await act(async () => {
    target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
  });
}

describe('the columns', () => {
  test('each says how many cards it has, and its cards their area, title and progress', async () => {
    await show();
    expect([...container.querySelectorAll('section h2')].map((heading) => heading.textContent)).toEqual(['To do5', 'In progress0', 'For you1']);
    expect(texts(button('The Calendar Panel'))).toEqual(['Google Calendar 04', 'The Calendar Panel', '2 of 4']);
    expect(find('.board-meter > span').style.getPropertyValue('--fill')).toBe('0.5');
  });

  test('a card without checks has no bar', async () => {
    await show();
    expect(texts(button('Touching the Panels'))).toEqual(['Planned', 'Touching the Panels']);
  });

  test('the end of a column says how many cards were not sent, and an empty one that nothing is here', async () => {
    await show();
    expect(texts(list('To do')).at(-1)).toBe('3 more not shown');
    expect(texts(list('In progress'))).toEqual(['Nothing here']);
    expect(list('For you').textContent).not.toContain('not shown');
  });

  test('the bottom says how many are done and of which day the board is', async () => {
    await show();
    expect(texts(find('footer')).map((text) => text?.replaceAll('\u00a0', ' '))).toEqual(['Done 70', 'Files of 29 December']);
  });

  test('every text of a file is text, never markup', async () => {
    const markup = '<b>x</b>';
    const hostile = card(markup, { area: markup, note: markup, goal: markup, checks: [{ text: markup, met: false }], total: 1 });
    await show({ ...BOARD, asOf: markup, todo: column([hostile]) });
    await tap(button(markup));
    expect(opened()?.textContent?.split(markup)).toHaveLength(6);
    expect(container.querySelector('b')).toBeNull();
  });
});

describe('an opened card', () => {
  test('shows all of it, the checks in the order Jarvis sent them, and how many were not sent', async () => {
    await show();
    await tap(button('The Calendar Panel'));
    const card = opened();
    expect(card?.querySelector('h2')?.textContent).toBe('Google Calendar 042 of 4');
    expect([...(card?.querySelectorAll('h3, p, li') ?? [])].map((each) => each.textContent)).toEqual([
      'The Calendar Panel',
      'after the deploy',
      'a Panel made for events.',
      'Darren has seen it',
      'It opens over the camera',
      '2 more not shown',
    ]);
    expect([...(card?.querySelectorAll('li svg') ?? [])].map((tick) => tick.getAttribute('aria-label'))).toEqual(['Open', 'Met']);
  });

  test('of a planned spec shows only what there is', async () => {
    await show();
    await tap(button('Touching the Panels'));
    expect(opened()?.textContent).toBe('PlannedTouching the PanelsBack to the board');
  });

  test.each([
    ['its button', () => tap(button('Back to the board'))],
    ['Escape', () => press('Escape', document.activeElement ?? document.body)],
  ])('%s goes back to the same place in the columns, and to the card', async (_, goBack) => {
    await show();
    const area = list('To do');
    area.scrollTop = 40;
    await tap(button('Rename a timer'));
    expect(find('.board').hasAttribute('inert')).toBe(true);
    expect(opened()?.contains(document.activeElement)).toBe(true);
    await goBack();
    expect(opened()).toBeNull();
    expect(find('.board').hasAttribute('inert')).toBe(false);
    expect([list('To do') === area, area.scrollTop]).toEqual([true, 40]);
    expect(document.activeElement).toBe(button('Rename a timer'));
  });

  test('another key leaves it open', async () => {
    await show();
    await tap(button('Rename a timer'));
    await press('Enter', document.activeElement ?? document.body);
    expect(opened()).not.toBeNull();
  });

  test('a key opens a card too: its click comes without a finger', async () => {
    await show();
    await act(async () => button('Rename a timer').click());
    expect(opened()).not.toBeNull();
  });
});

describe('a finger on a column', () => {
  test('scrolls only that column, and the card under it stays closed', async () => {
    await show();
    const target = button('Rename a timer');
    await pointer(target, 'pointerdown', { x: 300, y: 300, timeMs: 0 });
    await pointer(target, 'pointermove', { x: 305, y: 200, timeMs: 500 });
    expect([list('To do').scrollTop, list('For you').scrollTop]).toEqual([100, 0]);
    await pointer(target, 'pointerup', { x: 305, y: 200, timeMs: 1000 });
    await click(target);
    await pass(3);
    expect([opened(), list('To do').scrollTop, frames.pending]).toEqual([null, 100, 0]);
  });

  test.each([
    ['less than 8 px is still a tap', 7, true],
    ['8 px is none', 8, false],
  ])('%s, also sideways', async (_, x, opens) => {
    await show();
    const target = button('Rename a timer');
    await pointer(target, 'pointerdown', { x: 100, y: 100, timeMs: 0 });
    await pointer(target, 'pointermove', { x: 100 + x, y: 100, timeMs: 20 });
    await pointer(target, 'pointerup', { x: 100 + x, y: 100, timeMs: 40 });
    await click(target);
    expect([opened() !== null, list('To do').scrollTop]).toEqual([opens, 0]);
  });

  test('a throw runs on and comes to rest; a tap meanwhile only stops it, the next one opens', async () => {
    await show();
    const target = button('Rename a timer');
    await swipe(target, [300, 300], [300, 200], 100);
    await click(target);
    await pass(0.1);
    const moving = list('To do').scrollTop;
    expect([moving > 100, frames.pending]).toEqual([true, 1]);
    await tap(target);
    await pass(3);
    expect([opened(), list('To do').scrollTop, frames.pending]).toEqual([null, moving, 0]);
    await tap(target);
    expect(opened()).not.toBeNull();
  });

  test('a finger the browser takes away opens nothing, also after a tap, and the next finger works', async () => {
    await show();
    const target = button('Rename a timer');
    await tap(target);
    await press('Escape', document.activeElement ?? document.body);
    await pointer(target, 'pointerdown', { x: 100, y: 100, timeMs: 0 });
    await pointer(target, 'pointercancel', { x: 100, y: 100, timeMs: 20 });
    await click(target);
    expect(opened()).toBeNull();
    await tap(target, 2);
    expect(opened()).not.toBeNull();
  });

  test('a second finger is ignored', async () => {
    await show();
    const target = button('Rename a timer');
    await pointer(target, 'pointerdown', { x: 100, y: 300, timeMs: 0 });
    await pointer(target, 'pointerdown', { x: 100, y: 100, timeMs: 10, pointerId: 2 });
    await pointer(target, 'pointermove', { x: 100, y: 10, timeMs: 20, pointerId: 2 });
    expect(list('To do').scrollTop).toBe(0);
    await pointer(target, 'pointermove', { x: 100, y: 250, timeMs: 30 });
    expect(list('To do').scrollTop).toBe(50);
  });

  test('a board that closes while a column runs on leaves no frame behind', async () => {
    await show();
    await swipe(button('Rename a timer'), [300, 300], [300, 200], 100);
    expect(frames.pending).toBe(1);
    await act(async () => root.render(null));
    expect(frames.pending).toBe(0);
  });
});

test('nothing asks for a frame at rest, and with reduced motion an opened card does not fade in', async () => {
  await show();
  await tap(button('The Calendar Panel'));
  expect(frames.pending).toBe(0);
  expect(cssSource('panels/board/board.css')).toMatch(/prefers-reduced-motion: reduce\) \{\s*\.board-open \{\s*animation: none;/);
});
