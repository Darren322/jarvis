import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { applyBoard, type BoardEvent, type BoardView, openBoard } from '../../../src/link/board';
import type { BoardCard, BoardColumn, BoardPanel } from '../../../src/link/protocol';
import type { Moment } from '../../../src/orb/moment';
import { Board } from '../../../src/panels/board/Board';
import { ManualFrames } from '../../orb/fakes';
import { cssSource } from '../cssSource';
import { FakeResizeObserver, pointer, swipe } from '../ring/fakes';
import { middleOf, Mouse, stubLayout } from './mouse';

let container: HTMLDivElement;
let root: Root;
let frames: ManualFrames;
let now: number;
let view: BoardView;
/** What the board asked of Jarvis: "a to doing", "a 2 met". */
let asked: string[];
let used: number;
/** What the board said about its cards. */
let moments: Moment[];
const onMoment = (moment: Moment) => void moments.push(moment);

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  frames = new ManualFrames();
  now = 0;
  asked = [];
  used = 0;
  moments = [];
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

const card = (title: string, more: Partial<BoardCard> = {}): BoardCard => ({
  id: title.toLowerCase().replaceAll(/[^a-z0-9]+/g, '-'),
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
    { number: 4, text: 'Darren has seen it', met: false },
    { number: 1, text: 'It opens over the camera', met: true },
  ],
  met: 2,
  total: 4,
});
const BOARD: BoardPanel = {
  asOf: 'Files of 29 December',
  todo: column([card('Rename a timer'), card('Touching the Panels', { area: 'Planned' })], 5),
  doing: column([]),
  waiting: column([CALENDAR]),
  done: column([card('A week is a ring of days', { area: 'Google Calendar 07' }), card('Say when a timer ends')], 70),
  bin: column([card('Two Panels side by side')]),
};

function render() {
  root.render(
    <Board
      view={view}
      onMove={(id, to) => {
        asked.push(`${id} to ${to}`);
        change({ type: 'move', id, to, nowMs: 0 });
      }}
      onTick={(id, check, met) => {
        asked.push(`${id} ${check.number} ${met ? 'met' : 'open'}`);
        change({ type: 'tick', id, check, met, nowMs: 0 });
      }}
      onUse={() => {
        used += 1;
      }}
      onMoment={onMoment}
      frames={frames}
    />,
  );
}

/** What the link does with a change: the board shows it at once. */
function change(event: BoardEvent) {
  view = applyBoard(view, event);
  render();
}

async function show(panel: BoardPanel = BOARD) {
  view = openBoard(panel);
  await act(async () => render());
}

/** Something comes from Jarvis, or the time passes. */
const receive = (event: BoardEvent) => act(async () => change(event));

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
    expect(texts(find('footer')).map((text) => text?.replaceAll('\u00a0', ' '))).toEqual(['Done 70', 'Bin 1', 'Files of 29 December']);
  });

  test('every text of a file is text, never markup', async () => {
    const markup = '<b>x</b>';
    const hostile = card(markup, { id: 'x', area: markup, note: markup, goal: markup, checks: [{ number: 1, text: markup, met: false }], total: 1 });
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
    expect([...(card?.querySelectorAll('[role=checkbox]') ?? [])].map((row) => row.getAttribute('aria-checked'))).toEqual(['false', 'true']);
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

/** Every place that shows the card: exactly one, or none while Done or the bin is closed. */
const where = (id: string) =>
  [...container.querySelectorAll<HTMLElement>(`[data-card="${id}"]`)].map((each) => each.closest('section')?.getAttribute('aria-label'));
const count = (place: string) => find('.panel-heading-note, strong', find(`[data-place=${place}]`)).textContent;
const ghost = () => container.querySelector<HTMLElement>('.board-ghost');
const over = () => container.querySelector<HTMLElement>('.board-over')?.dataset.place;
const said = () => container.querySelector('[role=status]')?.textContent;
const alarm = () => container.querySelector('[role=alert]')?.textContent;

describe('a card under a finger, which arrives as a mouse', () => {
  const RENAME = 'rename-a-timer';
  let mouse: Mouse;
  /** The cards that fly, each until its `onfinish` is called. jsdom animates nothing. */
  let flights: { readonly frames: readonly Keyframe[]; onfinish: (() => void) | null; cancel(): void }[];

  beforeEach(() => {
    flights = [];
    Element.prototype.animate = (keyframes) => {
      const flight = { frames: keyframes as Keyframe[], onfinish: null, cancel: () => undefined };
      flights.push(flight);
      return flight as unknown as Animation;
    };
    vi.useFakeTimers();
    mouse = new Mouse();
    stubLayout();
  });

  afterEach(() => {
    Reflect.deleteProperty(Element.prototype, 'animate');
    mouse.restore();
    vi.useRealTimers();
  });

  /** Where "Rename a timer" is touched: 90 px from its left edge, 45 px under its top. */
  const HERE = [290, 105] as const;
  const wait = (ms: number) => act(async () => vi.advanceTimersByTime(ms));

  async function pickUp(title = 'Rename a timer') {
    await mouse.down(button(title), HERE);
    await mouse.move([HERE[0] + 10, HERE[1]]);
  }

  async function carryTo(place: string, title?: string) {
    await pickUp(title);
    await mouse.move(middleOf(place));
  }

  test('that goes sideways is held at once, and the card follows the finger', async () => {
    await show();
    await pickUp();
    expect(ghost()?.style.transform).toBe('translate3d(210px, 60px, 0px)');
    await mouse.move([480, 300]);
    expect([ghost()?.style.transform, ghost()?.textContent, over()]).toEqual(['translate3d(390px, 255px, 0px)', 'Timers 11Rename a timer', 'doing']);
  });

  test('that goes to another column in one step, faster than the screen draws, is dropped there', async () => {
    await show();
    await mouse.down(button('Rename a timer'), HERE);
    await mouse.move(middleOf('waiting'));
    await mouse.up();
    expect(asked).toEqual([`${RENAME} to waiting`]);
  });

  test('that rests for 300 ms is held; one that lifts before that taps', async () => {
    await show();
    await mouse.down(button('Rename a timer'), HERE);
    await wait(299);
    expect(ghost()).toBeNull();
    await mouse.up();
    expect(opened()).not.toBeNull();
    await press('Escape', document.activeElement ?? document.body);
    await mouse.down(button('Rename a timer'), HERE);
    await wait(300);
    expect(ghost()).not.toBeNull();
    // Let go where it was: it is no tap any more, and nothing moves.
    await mouse.up();
    expect([ghost(), opened(), asked, where(RENAME)]).toEqual([null, null, [], ['To do']]);
  });

  test('that goes up or down scrolls, and never picks it up', async () => {
    await show();
    await mouse.down(button('Rename a timer'), HERE);
    await mouse.move([HERE[0], 60]);
    await wait(1000);
    await mouse.move([480, 60]);
    expect([ghost(), list('To do').scrollTop]).toEqual([null, 45]);
    await mouse.up();
    expect([opened(), asked]).toEqual([null, []]);
  });

  test('that holds a card does not scroll what it came from', async () => {
    await show();
    await mouse.down(button('Rename a timer'), HERE);
    await wait(300);
    await mouse.move([HERE[0], 200]);
    expect([ghost() !== null, list('To do').scrollTop]).toEqual([true, 0]);
  });

  test.each([
    ['doing', ['In progress'], '1'],
    ['waiting', ['For you'], '2'],
    ['done', [], '71'],
    ['bin', [], '2'],
  ])('lets go over %s: Jarvis is asked once, and the card is there at once and opens nothing', async (place, shown, total) => {
    await show();
    await carryTo(place);
    expect(over()).toBe(place);
    await mouse.up();
    expect([asked, where(RENAME), count(place), count('todo')]).toEqual([[`${RENAME} to ${place}`], shown, total, '4']);
    expect([ghost(), over(), opened()]).toEqual([null, undefined, null]);
  });

  test.each([
    ['its own column', middleOf('todo')],
    ['the Orb', [90, 90] as const],
    ['the menu', [90, 440] as const],
  ])('lets go over %s: it is back, and Jarvis hears nothing', async (_, spot) => {
    await show();
    await pickUp();
    await mouse.move(spot);
    expect(over()).toBeUndefined();
    await mouse.up();
    expect([asked, where(RENAME), ghost()]).toEqual([[], ['To do'], null]);
  });

  test.each<[string, () => Promise<unknown>]>([
    ['the browser takes the finger away', () => mouse.cancel()],
    ['the window is left', () => act(async () => window.dispatchEvent(new Event('blur')))],
    ['the lift was missed', () => mouse.move([300, 300], 0)],
  ])('when %s, the card is back and the next finger works', async (_, lose) => {
    await show();
    await carryTo('doing');
    await lose();
    expect([ghost(), asked, where(RENAME), vi.getTimerCount(), frames.pending]).toEqual([null, [], ['To do'], 0, 0]);
    await mouse.cancel();
    await carryTo('doing');
    await mouse.up();
    expect(asked).toEqual([`${RENAME} to doing`]);
  });

  test.each<[string, string, readonly Moment[]]>([
    ['Done', 'done', ['held', 'near', 'done', 'let-go']],
    ['the bin', 'bin', ['held', 'binned', 'let-go']],
    ['a column', 'doing', ['held', 'let-go']],
    ['its own column', 'todo', ['held', 'let-go']],
  ])('says so, and that it went to %s', async (_, place, expected) => {
    await show();
    await pickUp();
    expect(moments).toEqual(['held']);
    await mouse.move(middleOf(place));
    await mouse.up();
    expect(moments).toEqual(expected);
  });

  test('says that it is near only over Done, and once', async () => {
    await show();
    await carryTo('done');
    await mouse.move([middleOf('done')[0] + 5, middleOf('done')[1]]);
    await mouse.move(middleOf('bin'));
    await mouse.cancel();
    expect(moments).toEqual(['held', 'near', 'held', 'let-go']);
  });

  test('says that it is let go when it is gone, or the board is', async () => {
    await show();
    await carryTo('done');
    await receive({ type: 'sent', panel: { ...BOARD, todo: column([]) } });
    expect(moments.splice(0)).toEqual(['held', 'near', 'let-go']);
    await mouse.cancel();
    await show();
    await carryTo('done');
    await act(async () => root.unmount());
    root = createRoot(container);
    expect(moments).toEqual(['held', 'near', 'let-go']);
  });

  test('says that one came out of the bin, by a finger or Undo, and that a change was taken back', async () => {
    await show();
    await carryTo('bin');
    await mouse.up();
    moments = [];
    await act(async () => button('Undo').click());
    expect(moments.splice(0)).toEqual(['unbinned']);
    await receive({ type: 'refused', id: RENAME, reason: 'No.', nowMs: 0 });
    await receive({ type: 'time', nowMs: 1 });
    expect(moments).toEqual(['refused']);
  });

  test('a board that closes while a card is held leaves no timer, no frame and no listener', async () => {
    const added = vi.spyOn(window, 'addEventListener');
    const removed = vi.spyOn(window, 'removeEventListener');
    const blurs = (spy: { readonly mock: { readonly calls: readonly (readonly unknown[])[] } }) => spy.mock.calls.filter(([type]) => type === 'blur').length;
    await show();
    await pickUp();
    await mouse.move([480, 385]);
    expect([frames.pending, vi.getTimerCount(), blurs(added), blurs(removed)]).toEqual([1, 1, 1, 0]);
    await act(async () => root.render(null));
    expect([frames.pending, vi.getTimerCount(), blurs(removed)]).toEqual([0, 0, 1]);
    expect([asked, used]).toEqual([[], 0]);
  });

  test('a card held still says every 5 s that the board is in use, and stops when it is let go', async () => {
    await show();
    await pickUp();
    await wait(4999);
    expect(used).toBe(0);
    await wait(5001);
    expect(used).toBe(2);
    await mouse.up();
    await wait(20_000);
    expect(used).toBe(2);
  });

  test('an update that moves the held card leaves it in the hand, and it goes where it is dropped', async () => {
    await show();
    await carryTo('waiting');
    const held = ghost();
    await receive({ type: 'sent', panel: { ...BOARD, todo: column([]), doing: column([card('Rename a timer')]) } });
    expect([ghost() === held, where(RENAME)]).toEqual([true, ['In progress']]);
    await mouse.up();
    expect([asked, where(RENAME), count('doing')]).toEqual([[`${RENAME} to waiting`], ['For you'], '0']);
  });

  test('an update without the held card ends the carrying', async () => {
    await show();
    await carryTo('waiting');
    await receive({ type: 'sent', panel: { ...BOARD, todo: column([]) } });
    expect([ghost(), vi.getTimerCount()]).toEqual([null, 0]);
    await mouse.up();
    expect([asked, where(RENAME)]).toEqual([[], []]);
  });

  test('a refusal sends it back to its place once, with the reason', async () => {
    await show();
    await carryTo('done');
    await mouse.up();
    await receive({ type: 'refused', id: RENAME, reason: 'Not done yet. 1 check is still open.', nowMs: 0 });
    expect([where(RENAME), count('todo'), count('done'), alarm()]).toEqual([['To do'], '5', '70', 'Not done yet. 1 check is still open.']);
  });

  test('a refusal while the card is held again sends back only its place', async () => {
    await show();
    await carryTo('doing');
    await mouse.up();
    await mouse.down(button('Rename a timer'), [480, 105]);
    await mouse.move(middleOf('waiting'));
    await receive({ type: 'refused', id: RENAME, reason: 'No.', nowMs: 0 });
    expect([ghost() !== null, where(RENAME)]).toEqual([true, ['To do']]);
    await mouse.up();
    expect([asked.at(-1), where(RENAME)]).toEqual([`${RENAME} to waiting`, ['For you']]);
  });

  test('no answer for 3 s sends it back too, in our own words', async () => {
    await show();
    await carryTo('doing');
    await mouse.up();
    await receive({ type: 'time', nowMs: 3000 });
    expect([where(RENAME), alarm()]).toEqual([['To do'], 'Jarvis did not answer, so it is back as it was.']);
  });

  test('Undo takes the card out of the bin and puts it back where it was; after 9 s it is gone', async () => {
    await show();
    await carryTo('bin', 'Touching the Panels');
    await mouse.up();
    await tap(button('Undo'));
    expect([asked, where('touching-the-panels'), texts(find('ul', list('To do'))).at(1)]).toEqual([
      ['touching-the-panels to bin', 'touching-the-panels to todo'],
      ['To do'],
      'PlannedTouching the Panels',
    ]);
    expect(container.textContent).not.toContain('Undo');
    await carryTo('bin');
    await mouse.up();
    await receive({ type: 'time', nowMs: 9000 });
    expect(container.textContent).not.toContain('Undo');
  });

  test('flies from where it was let go to its new place, and is there when it lands', async () => {
    await show();
    await pickUp();
    await mouse.move([480, 300]);
    await mouse.up();
    const flight = flights[0];
    expect(flight?.frames.map(({ transform }) => transform)).toEqual([
      expect.stringMatching(/^translate3d/),
      'translate3d(390px, 60px, 0) scale(1)',
    ]);
    expect(button('Rename a timer').className).toContain('board-card-flying');
    await act(async () => flight?.onfinish?.());
    expect([button('Rename a timer').className, container.querySelector('.board-flyer')]).toEqual(['board-card', null]);
  });

  test('that Jarvis no longer sends while it flies is forgotten: later it is just there', async () => {
    await show();
    await carryTo('doing');
    await mouse.up();
    await receive({ type: 'sent', panel: { ...BOARD, todo: column([], 3), doing: column([], 13) } });
    await receive({ type: 'sent', panel: { ...BOARD, todo: column([], 3), doing: column([card('Rename a timer')], 13) } });
    expect([flights.length, container.querySelector('.board-flyer'), button('Rename a timer').className]).toEqual([1, null, 'board-card']);
  });

  test('a refused card flies back from the place that did not take it', async () => {
    await show();
    await carryTo('doing');
    await mouse.up();
    await act(async () => flights[0]?.onfinish?.());
    await receive({ type: 'refused', id: RENAME, reason: 'No.', nowMs: 0 });
    expect(flights[1]?.frames.map(({ transform }) => transform)).toEqual([
      'translate3d(390px, 60px, 0) scale(1)',
      'translate3d(200px, 60px, 0) scale(1)',
    ]);
  });

  test('with reduced motion nothing flies: it is there at once', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: true }));
    await show();
    await carryTo('doing');
    await mouse.up();
    expect([flights, button('Rename a timer').className, container.querySelector('.board-flyer')]).toEqual([[], 'board-card', null]);
  });

  test('held at the end of a column scrolls it, until it goes away from there', async () => {
    await show();
    await pickUp();
    await mouse.move([480, 385]);
    await pass(1);
    const scrolled = list('In progress').scrollTop;
    expect([scrolled > 200, list('To do').scrollTop, frames.pending]).toEqual([true, 0, 1]);
    await mouse.move([480, 200]);
    await pass(0.5);
    expect([list('In progress').scrollTop, frames.pending]).toEqual([scrolled, 0]);
  });

  test('that passes the end of a column on its way to the foot does not scroll it', async () => {
    await show();
    await pickUp();
    await mouse.move([290, 385]);
    await pass(0.15);
    await mouse.move(middleOf('done'));
    await pass(0.5);
    expect([list('To do').scrollTop, over(), frames.pending]).toEqual([0, 'done', 0]);
  });

  test('dropped on a column that was scrolled is in sight: the column is at its top again', async () => {
    await show({ ...BOARD, doing: column(['a', 'b', 'c', 'd', 'e'].map((title) => card(title))) });
    list('In progress').scrollTop = 150;
    await carryTo('doing');
    await mouse.up();
    expect(list('In progress').scrollTop).toBe(0);
  });

  test('put back where all of it can be seen scrolls nothing', async () => {
    await show();
    list('To do').scrollTop = 80;
    await pickUp('Touching the Panels');
    await mouse.move([90, 90]);
    await mouse.up();
    expect(list('To do').scrollTop).toBe(80);
  });

  test('out of Done: the list makes way while it is held, and is there again when it is put back', async () => {
    await show();
    await tap(button('Done'));
    const done = find('section[aria-label="Done"]');
    await pickUp('A week is a ring');
    expect([done.hasAttribute('inert'), find('.board').hasAttribute('inert')]).toEqual([true, false]);
    await mouse.move([90, 90]);
    await mouse.up();
    expect([find('section[aria-label="Done"]') === done, done.hasAttribute('inert'), find('.board').hasAttribute('inert')]).toEqual([true, false, true]);
    await carryTo('doing', 'A week is a ring');
    await mouse.up();
    // Now he sees it land.
    expect([asked, where('a-week-is-a-ring-of-days'), container.querySelector('section[aria-label="Done"]')]).toEqual([
      ['a-week-is-a-ring-of-days to doing'],
      ['In progress'],
      null,
    ]);
  });
});

describe('Done and the bin', () => {
  test('hold no card in the page until they are opened', async () => {
    await show();
    expect(where('a-week-is-a-ring-of-days')).toEqual([]);
    await tap(button('Done'));
    expect([where('a-week-is-a-ring-of-days'), find('.board').hasAttribute('inert')]).toEqual([['Done'], true]);
    expect(find('section[aria-label="Done"]').textContent).toContain('68 more not shown');
    await tap(button('Back to the board'));
    expect([where('a-week-is-a-ring-of-days'), find('.board').hasAttribute('inert')]).toEqual([[], false]);
    expect(document.activeElement).toBe(button('Done'));
  });

  test('open their cards, which go back to the list, and Escape goes back one step at a time', async () => {
    await show();
    await tap(button('Bin'));
    await tap(button('Two Panels side by side'));
    expect([opened()?.querySelector('h3')?.textContent, button('Back to the bin') !== undefined]).toEqual(['Two Panels side by side', true]);
    await press('Escape', document.activeElement ?? document.body);
    expect([opened(), where('two-panels-side-by-side')]).toEqual([null, ['Bin']]);
    expect(document.activeElement).toBe(button('Two Panels side by side'));
    await press('Escape', document.activeElement ?? document.body);
    expect(where('two-panels-side-by-side')).toEqual([]);
  });
});

describe('a check', () => {
  const rows = () => [...container.querySelectorAll('[role=checkbox]')].map((row) => `${row.textContent} ${row.getAttribute('aria-checked')}`);

  test('is ticked and unticked by a tap on its row, which stays where it is', async () => {
    await show();
    await tap(button('The Calendar Panel'));
    await tap(button('Darren has seen it'));
    expect([asked, rows()]).toEqual([['the-calendar-panel 4 met'], ['Darren has seen it true', 'It opens over the camera true']]);
    // Jarvis sends open checks first, met ones in the order of the file.
    const checks = [{ number: 1, text: 'It opens over the camera', met: true }, { number: 4, text: 'Darren has seen it', met: true }];
    await receive({ type: 'sent', panel: { ...BOARD, waiting: column([{ ...CALENDAR, checks, met: 3 }]) } });
    expect([rows(), find('article h2').textContent]).toEqual([['Darren has seen it true', 'It opens over the camera true'], 'Google Calendar 043 of 4']);
    await tap(button('Darren has seen it'));
    expect([asked.at(-1), rows()[0]]).toEqual(['the-calendar-panel 4 open', 'Darren has seen it false']);
  });

  test('that Jarvis refuses is as it was, and the reason shows over the opened card', async () => {
    await show();
    await tap(button('The Calendar Panel'));
    await tap(button('Darren has seen it'));
    await receive({ type: 'refused', id: CALENDAR.id, reason: 'I cannot save that right now.', nowMs: 0 });
    expect([rows()[0], alarm()]).toEqual(['Darren has seen it false', 'I cannot save that right now.']);
  });
});

describe('an updated board', () => {
  const UPDATE = { ...BOARD, todo: column([card('Something new'), ...BOARD.todo.cards]) };

  test('keeps the opened list, the card opened over it, and how far each is scrolled', async () => {
    await show();
    list('To do').scrollTop = 40;
    await tap(button('Done'));
    const done = find('.scroll-content', find('section[aria-label="Done"]'));
    done.scrollTop = 70;
    await tap(button('A week is a ring'));
    await receive({ type: 'sent', panel: UPDATE });
    expect([opened()?.querySelector('h3')?.textContent, done.isConnected, done.scrollTop, list('To do').scrollTop]).toEqual(['A week is a ring of days', true, 70, 40]);
    expect(where('something-new')).toEqual(['To do']);
  });

  test('without the opened card closes it', async () => {
    await show();
    await tap(button('Rename a timer'));
    await receive({ type: 'sent', panel: { ...BOARD, todo: column([]) } });
    expect([opened(), find('.board').hasAttribute('inert')]).toEqual([null, false]);
  });

  test('that makes a column longer than it shows brings the sign for more', async () => {
    vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(300);
    vi.spyOn(Element.prototype, 'scrollHeight', 'get').mockImplementation(function height(this: Element) {
      return this.querySelectorAll('li').length * 100;
    });
    await show({ ...BOARD, todo: column(['a', 'b', 'c'].map((title) => card(title))) });
    expect(theColumn('To do').querySelector('.scroll-sign')).toBeNull();
    await receive({ type: 'sent', panel: { ...BOARD, todo: column(['a', 'b', 'c', 'd'].map((title) => card(title))) } });
    expect(theColumn('To do').querySelector('.scroll-sign')).not.toBeNull();
  });
});

describe('the keys', () => {
  const focused = () => document.activeElement ?? document.body;

  test('Space picks a card up, arrows choose the place, Space drops it, and the focus goes with it', async () => {
    await show();
    button('Rename a timer').focus();
    await press(' ', focused());
    expect(said()).toBe('Rename a timer: To do.');
    await press('ArrowRight', focused());
    await press('ArrowRight', focused());
    expect([over(), said(), asked]).toEqual(['waiting', 'Rename a timer: For you.', []]);
    await press(' ', focused());
    expect([asked, where('rename-a-timer'), said()]).toEqual([['rename-a-timer to waiting'], ['For you'], 'Rename a timer is in For you.']);
    expect(focused()).toBe(button('Rename a timer'));
  });

  test('Escape puts it back, and the focus on it', async () => {
    await show();
    button('Rename a timer').focus();
    await press(' ', focused());
    await press('ArrowRight', focused());
    await press('Escape', focused());
    expect([over(), asked, where('rename-a-timer')]).toEqual([undefined, [], ['To do']]);
    expect(focused()).toBe(button('Rename a timer'));
  });

  test('a card that goes to the bin leaves the focus on the bin, and takes it back when it is refused', async () => {
    await show();
    button('Rename a timer').focus();
    for (const key of [' ', 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowRight', ' ']) {
      await press(key, focused());
    }
    expect([asked, focused()]).toEqual([['rename-a-timer to bin'], button('Bin')]);
  });

  test('arrows go from card to card when none is held', async () => {
    await show({ ...BOARD, doing: column([card('Middle')]) });
    button('Rename a timer').focus();
    const path = [];
    for (const key of ['ArrowDown', 'ArrowRight', 'ArrowRight', 'ArrowLeft', 'ArrowLeft', 'ArrowUp']) {
      await press(key, focused());
      path.push(focused().querySelector('.board-title')?.textContent);
    }
    expect(path).toEqual(['Touching the Panels', 'Middle', 'The Calendar Panel', 'Middle', 'Rename a timer', 'Rename a timer']);
  });

  test('a card held by the keys goes back when the focus leaves the board', async () => {
    await show();
    button('Rename a timer').focus();
    await press(' ', focused());
    await press('ArrowRight', focused());
    await act(async () => (document.activeElement as HTMLElement).blur());
    expect([over(), asked]).toEqual([undefined, []]);
  });
});

test('nothing asks for a frame at rest, and with reduced motion an opened card does not fade in', async () => {
  await show();
  await tap(button('The Calendar Panel'));
  expect(frames.pending).toBe(0);
  expect(cssSource('panels/board/board.css')).toMatch(/prefers-reduced-motion: reduce\) \{\s*\.board-list,\s*\.board-open \{\s*animation: none;/);
});
