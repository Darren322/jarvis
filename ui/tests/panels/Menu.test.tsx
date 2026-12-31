import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { JarvisLink, OPEN_WAIT, RECONNECT_DELAY } from '../../src/link/link';
import { Screen } from '../../src/panels/Screen';
import { latest, socketFactory } from '../link/fakeSocket';
import { DECEMBER, monthLine } from '../link/months';
import { fakeRenderers, ManualFrames } from '../orb/fakes';
import { Mouse } from './board/mouse';
import { cssSource } from './cssSource';
import { FakeResizeObserver, pointer, swipe } from './ring/fakes';

const SHOW = {
  Stats: '{"type":"show_panel","panel":"stats"}',
  Camera: '{"type":"show_panel","panel":"camera"}',
  Calendar:
    '{"type":"show_calendar","view":"list","title":"Today","days":[{"label":"Today","events":[]}],"has_more":false}',
  Board:
    '{"type":"show_board","as_of":"Files of today","todo":{"total":0,"cards":[]},"doing":{"total":0,"cards":[]},"waiting":{"total":0,"cards":[]},"done":{"total":0,"cards":[]},"bin":{"total":0,"cards":[]}}',
  Activity: '{"type":"show_activity","today":{"answers":0,"failed":0},"answers":[]}',
  Memory: '{"type":"show_memory","facts":[]}',
  Alerts: '{"type":"show_alerts","alerts":[],"has_more":false}',
  Conversations: '{"type":"show_conversations","conversations":[],"has_more":false}',
};
const SHOW_BUILT = '{"type":"show_built_panel","title":"Pi","parts":[{"kind":"gauge","source":"cpu"}]}';
const HIDE_PANEL = '{"type":"hide_panel"}';
const STATS =
  '{"type":"stats","cpu_percent":12.5,"ram_used_bytes":2469606195,"ram_total_bytes":8464105472,"llama":"up","bge":"down"}';
const PANEL_CLOSED = '{"type":"panel_closed"}';
const PANELS = ['Conversations', 'Board', 'Calendar', 'Stats', 'Camera', 'Activity', 'Memory', 'Alerts'] as const;
const open = (name: string) => `{"type":"open_panel","panel":"${name.toLowerCase()}"}`;

let container: HTMLDivElement;
let root: Root;
let link: JarvisLink;
let sockets: ReturnType<typeof socketFactory>;

beforeEach(async () => {
  vi.useFakeTimers();
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  sockets = socketFactory();
  link = new JarvisLink({ createSocket: sockets.create });
  link.start();
  await act(async () =>
    root.render(<Screen source={link} onTap={link.tap} createRenderer={fakeRenderers().create} frames={new ManualFrames()} />),
  );
});

afterEach(async () => {
  await act(async () => root.unmount());
  link.stop();
  container.remove();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const connect = () => act(async () => latest(sockets.sockets).open());
const drop = () => act(async () => latest(sockets.sockets).fail());
const receive = (line: string) => act(async () => latest(sockets.sockets).receive(line));
/** In steps, as a timer may start only once React has drawn what the one before it changed. */
async function pass(ms: number) {
  for (let left = ms; left > 0; left -= 100) {
    await act(async () => vi.advanceTimersByTimeAsync(Math.min(100, left)));
  }
}
const sent = () => latest(sockets.sockets).sent;

/** Longer than any slide, and than what counts as a quick tap, in milliseconds. */
const SETTLED = 1000;
const QUICK = 150;
/** A tap that comes this long after another one is one of its own. */
const NOT_QUICK = 400;
const UNTOUCHED = 10_000;
const TAP = '{"type":"tap"}';
const TIMERS = '{"type":"timers","timers":[{"id":4,"ends_at_ms":0,"state":"ended"}]}';

const find = (selector: string) => container.querySelector<HTMLElement>(selector);

function get(selector: string): HTMLElement {
  const found = find(selector);
  if (found === null) {
    throw new Error(`no ${selector}`);
  }
  return found;
}

const handle = () => get('button[aria-label="Menu"]');
const isOpen = () => handle().getAttribute('aria-expanded') === 'true';
/** Takes every tap beside the sidebar. */
const beside = () => get('.menu-beside');
const edge = () => get('.menu-edge');
const buttons = () => [...container.querySelectorAll<HTMLButtonElement>('nav[aria-label="Panels"] .menu-entry')];
const names = () => buttons().map((element) => element.textContent);

function button(name: string): HTMLButtonElement {
  const found = buttons().find((element) => element.textContent === name);
  if (found === undefined) {
    throw new Error(`no button named ${name}`);
  }
  return found;
}

/** A finger on `target`: it lands, lifts, and the click comes. */
const tap = (target: Element) =>
  act(async () => {
    for (const type of ['pointerdown', 'pointerup']) {
      target.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 1 }));
    }
    target.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }));
  });

const key = (name: string) =>
  act(async () => {
    (document.activeElement ?? document.body).dispatchEvent(new KeyboardEvent('keydown', { key: name, bubbles: true }));
  });

/** Has the menu stand open: whatever still moved it is over first. */
async function openMenu() {
  await pass(SETTLED);
  if (!isOpen()) {
    await tap(handle());
    await pass(SETTLED);
  }
}

/** A finger on `name` in the open menu. */
async function press(name: string) {
  await openMenu();
  await tap(button(name));
}

const busy = () => buttons().filter((element) => element.getAttribute('aria-busy') === 'true').map((element) => element.textContent);
const marked = () => buttons().filter((element) => element.hasAttribute('aria-current')).map((element) => element.textContent);

describe('the menu', () => {
  test('is only a handle until that is tapped, with and without a Panel', async () => {
    await connect();
    for (const line of [HIDE_PANEL, SHOW.Stats]) {
      await receive(line);
      expect([names(), find('.menu-beside'), isOpen()]).toEqual([[], null, false]);
    }
    await openMenu();
    expect([names(), isOpen()]).toEqual([['Home', ...PANELS], true]);
    expect(sent()).toEqual([]);
  });

  test.each(PANELS)('%s asks for its Panel and sends nothing else, from home, from another Panel and from itself', async (name) => {
    await connect();
    await press(name);
    expect(sent()).toEqual([open(name)]);
    await receive(SHOW_BUILT);
    await press(name);
    expect(sent()).toEqual([open(name), open(name)]);
    await receive(SHOW[name]);
    await press(name);
    expect(sent()).toEqual([open(name), open(name), open(name)]);
  });

  test('Home closes the Panel, once, and with no Panel sends nothing; the menu goes either way', async () => {
    await connect();
    await receive(SHOW.Camera);
    for (let times = 0; times < 2; times += 1) {
      await press('Home');
      await pass(SETTLED);
      expect([sent(), link.shownPanel, isOpen()]).toEqual([[PANEL_CLOSED], null, false]);
    }
  });

  test('marks the Panel that shows, Home without one, and none for a built one', async () => {
    await connect();
    await openMenu();
    expect(marked()).toEqual(['Home']);
    for (const name of PANELS) {
      await receive(SHOW[name]);
      expect(marked()).toEqual([name]);
    }
    await receive(monthLine(DECEMBER));
    expect(marked()).toEqual(['Calendar']);
    await receive(SHOW_BUILT);
    expect(marked()).toEqual([]);
  });
});

describe('a new conversation', () => {
  const NEW_CONVERSATION = '{"type":"new_conversation"}';
  const newConversation = () => get('.menu-new') as HTMLButtonElement;

  test('is asked for once by a double tap, leaves the Panel, and the menu goes', async () => {
    await connect();
    await receive(SHOW.Stats);
    await openMenu();
    expect(newConversation().textContent).toBe('New conversation');
    await tap(newConversation());
    await pass(QUICK);
    await tap(newConversation());
    expect([sent(), isOpen()]).toEqual([[NEW_CONVERSATION], true]);
    await pass(SETTLED);
    expect([sent(), link.shownPanel, isOpen()]).toEqual([[NEW_CONVERSATION], 'stats', false]);
  });

  test('cannot be asked for while Jarvis is away', async () => {
    await connect();
    await drop();
    await openMenu();
    expect(newConversation().disabled).toBe(true);
    expect(link.newConversation()).toBe(false);
  });
});

describe('how many alerts are not seen', () => {
  const UNSEEN = (count: number) => `{"type":"alerts_unseen","count":${count}}`;
  /** The entry of the alerts, always the last: what it shows, and its name for a screen reader. */
  const alerts = () => [buttons().at(-1)?.textContent, buttons().at(-1)?.getAttribute('aria-label')];

  beforeEach(connect);

  test('stands on its entry, in its name too, and changes while the menu is open', async () => {
    await openMenu();
    expect(alerts()).toEqual(['Alerts', null]);
    for (const count of [1, 99]) {
      await receive(UNSEEN(count));
      expect(alerts()).toEqual([`Alerts${count}`, `Alerts, ${count} not seen`]);
    }
    expect(names().slice(0, -1)).toEqual(['Home', ...PANELS.slice(0, -1)]);
    await receive(UNSEEN(0));
    expect(alerts()).toEqual(['Alerts', null]);
  });

  test('opens the alerts all the same, and stays until Jarvis says another number', async () => {
    await receive(UNSEEN(2));
    await openMenu();
    await tap(buttons().at(-1) ?? container);
    await receive(SHOW.Alerts);
    expect([sent(), alerts()[0]]).toEqual([[open('Alerts')], 'Alerts2']);
  });

  test('is not known while Jarvis is away', async () => {
    await receive(UNSEEN(2));
    await drop();
    await openMenu();
    expect(alerts()).toEqual(['Alerts', null]);
  });
});

describe('once Jarvis has answered', () => {
  beforeEach(connect);

  test('it goes, and not before', async () => {
    await press('Calendar');
    await pass(3000);
    expect([isOpen(), busy()]).toEqual([true, ['Calendar']]);
    await receive(SHOW.Calendar);
    await pass(SETTLED);
    expect([isOpen(), names()]).toEqual([false, []]);
  });

  test('it goes too when the Panel that is open comes again', async () => {
    await receive(SHOW.Stats);
    await press('Stats');
    await receive(SHOW.Stats);
    await pass(SETTLED);
    expect(isOpen()).toBe(false);
  });

  test.each([['the same', 'Board', [open('Board')]], ['another', 'Stats', [open('Board'), open('Stats')]]])(
    'a second quick tap on %s entry finds it there, and the last one asked for wins',
    async (_, second, asked) => {
      await press('Board');
      await receive(SHOW.Board);
      await pass(QUICK);
      await tap(button(second));
      expect(sent()).toEqual(asked);
      if (second === 'Stats') {
        await receive(SHOW.Stats);
      }
      await pass(SETTLED);
      expect([link.shownPanel, isOpen()]).toEqual([second.toLowerCase(), false]);
    },
  );

  test('a second quick tap on Home does not reach what is under it', async () => {
    await receive(SHOW.Stats);
    await press('Home');
    await pass(QUICK);
    await tap(button('Home'));
    expect([sent(), find('.menu-beside')]).toEqual([[PANEL_CLOSED], beside()]);
    await pass(SETTLED);
    expect(find('.menu-beside')).toBeNull();
  });

  test('it stays for as long as a second tap would be a quick one, and takes every tap as long again', async () => {
    await press('Board');
    await receive(SHOW.Board);
    await pass(NOT_QUICK - 1);
    expect(isOpen()).toBe(true);
    await pass(1);
    expect([isOpen(), find('.menu-beside')]).toEqual([false, beside()]);
    await pass(NOT_QUICK - 1);
    expect(find('.menu-beside')).not.toBeNull();
    await pass(1);
    expect(find('.menu-beside')).toBeNull();
  });

  test('Home takes back a Panel that Jarvis still reads', async () => {
    await press('Calendar');
    await pass(QUICK);
    await tap(button('Home'));
    expect(sent()).toEqual([open('Calendar'), PANEL_CLOSED]);
    expect([busy(), link.openingPanel]).toEqual([[], null]);
  });
});

test.each([
  [NOT_QUICK - 1, []],
  [NOT_QUICK, [open('Stats')]],
])('%i ms after a tap on the handle, one on the entry that came under it asks for %j', async (ms, asked) => {
  await connect();
  await tap(handle());
  await pass(ms);
  await tap(button('Stats'));
  expect([sent(), isOpen()]).toEqual([asked, true]);
});

test('the second of two quick taps on the handle does not take back the first', async () => {
  await connect();
  await tap(handle());
  await pass(NOT_QUICK - 1);
  await tap(handle());
  expect(isOpen()).toBe(true);
  await openMenu();
  await tap(handle());
  await pass(NOT_QUICK - 1);
  await tap(handle());
  await pass(SETTLED);
  expect([isOpen(), names()]).toEqual([false, []]);
});

describe('it closes, and does nothing else', () => {
  beforeEach(async () => {
    await connect();
    await receive(SHOW.Stats);
    await receive(TIMERS);
    await openMenu();
  });

  afterEach(async () => {
    expect(isOpen()).toBe(false);
    expect([sent(), link.shownPanel]).toEqual([[], 'stats']);
    // It takes the taps until it is out.
    expect(find('.menu-beside')).not.toBeNull();
    await pass(SETTLED);
    expect([find('.menu-beside'), names()]).toEqual([null, []]);
  });

  test('on a tap beside it', () => tap(beside()));
  test('on a tap on its handle', () => tap(handle()));
  test('on Escape', () => key('Escape'));
  test('on a finger that draws it back from an entry, which is no tap on that', async () => {
    const entry = button('Board');
    await swipe(entry, [150, 90], [30, 90], 100);
    await act(async () => entry.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 })));
  });

  test('10 seconds after the last touch, wherever that was', async () => {
    await pass(UNTOUCHED - SETTLED - 1);
    await act(async () => get('.menu-edge').dispatchEvent(new PointerEvent('pointerup', { bubbles: true })));
    await pass(UNTOUCHED - 1);
    expect(isOpen()).toBe(true);
    await key('ArrowDown');
    await pass(UNTOUCHED - 1);
    expect(isOpen()).toBe(true);
    await pass(1);
  });

  test('not under a finger, however long that rests', async () => {
    const entry = button('Board');
    await pointer(entry, 'pointerdown', { x: 90, y: 90, timeMs: 0 });
    await pass(3 * UNTOUCHED);
    expect(isOpen()).toBe(true);
    await pointer(entry, 'pointercancel', { x: 90, y: 90, timeMs: 0 });
    await pass(UNTOUCHED);
  });
});

describe('a finger from the left edge', () => {
  beforeEach(connect);

  /** Lands on `target` and draws to `x`. */
  async function draw(target: Element, x: number) {
    await pointer(target, 'pointerdown', { x: 5, y: 400, timeMs: 1000 });
    await pointer(target, 'pointermove', { x, y: 400, timeMs: 1500 });
  }

  test.each([['the edge', () => edge()], ['the handle', () => handle()]])('draws the menu in from %s, and is no tap', async (_, target) => {
    await draw(target(), 150);
    expect([names().length, isOpen()]).toEqual([PANELS.length + 1, false]);
    await pointer(target(), 'pointerup', { x: 150, y: 400, timeMs: 2000 });
    await act(async () => target().dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 })));
    await pass(SETTLED);
    expect([isOpen(), sent()]).toEqual([true, []]);
  });

  test('that goes back leaves it closed', async () => {
    await draw(edge(), 150);
    await pointer(edge(), 'pointermove', { x: 40, y: 400, timeMs: 2000 });
    await pointer(edge(), 'pointerup', { x: 40, y: 400, timeMs: 2500 });
    await pass(SETTLED);
    expect([isOpen(), names(), find('.menu-beside'), sent()]).toEqual([false, [], null, []]);
  });

  test('whose lift was missed leaves it as it was', async () => {
    const mouse = new Mouse();
    try {
      await mouse.down(edge(), [5, 400]);
      await mouse.move([150, 400]);
      await mouse.move([150, 400], 0);
      await pass(SETTLED);
      expect([isOpen(), names(), find('.menu-beside')]).toEqual([false, [], null]);
    } finally {
      mouse.restore();
    }
  });

  test('that only taps the edge does nothing', async () => {
    await tap(edge());
    await pass(SETTLED);
    expect([isOpen(), sent()]).toEqual([false, []]);
  });

  test('counts alone: a second finger opens nothing meanwhile', async () => {
    await draw(edge(), 150);
    await pointer(button('Board'), 'pointerdown', { x: 90, y: 90, timeMs: 1600, pointerId: 2 });
    await pointer(button('Board'), 'pointerup', { x: 90, y: 90, timeMs: 1700, pointerId: 2 });
    await act(async () => button('Board').dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 })));
    expect(sent()).toEqual([]);
  });
});

test('a finger arrives as a mouse on the Pi, whose click goes to what it was captured on: a tap is one, a draw none', async () => {
  await connect();
  const mouse = new Mouse();
  try {
    await openMenu();
    await mouse.down(button('Board'), [90, 130]);
    await mouse.move([30, 130]);
    await mouse.up();
    await pass(SETTLED);
    expect(sent()).toEqual([]);
    await openMenu();
    await mouse.down(button('Board'), [90, 130]);
    await mouse.up();
    expect(sent()).toEqual([open('Board')]);
  } finally {
    mouse.restore();
  }
});

describe('the focus', () => {
  beforeEach(connect);

  test('goes to the marked entry, and back to the handle after', async () => {
    await receive(SHOW.Stats);
    handle().focus();
    await openMenu();
    expect(document.activeElement).toBe(button('Stats'));
    await key('Escape');
    expect(document.activeElement).toBe(handle());
    await openMenu();
    await press('Board');
    await receive(SHOW.Board);
    await pass(SETTLED);
    expect(document.activeElement).toBe(handle());
  });

  test('goes in while Jarvis is away too, when no entry can have it', async () => {
    await drop();
    await openMenu();
    expect(get('nav[aria-label="Panels"]').contains(document.activeElement)).toBe(true);
    expect(document.activeElement).not.toBe(handle());
    await key('Escape');
    expect(document.activeElement).toBe(handle());
  });

  test('stays with something else that took it meanwhile', async () => {
    await openMenu();
    const orb = get('[aria-label="Jarvis orb: tap to talk"]');
    orb.focus();
    await key('Escape');
    expect([isOpen(), document.activeElement]).toEqual([false, orb]);
    expect(sent()).not.toContain(TAP);
  });
});

describe('an entry that waits for its Panel', () => {
  beforeEach(connect);

  test('is busy at once, and what shows stays until the answer', async () => {
    await receive(SHOW.Stats);
    await press('Calendar');
    expect([busy(), link.shownPanel]).toEqual([['Calendar'], 'stats']);
    // The readings of the open Dashboard keep coming: they are no answer.
    await receive(STATS);
    expect(busy()).toEqual(['Calendar']);
    await receive(SHOW.Calendar);
    expect([busy(), marked()]).toEqual([[], ['Calendar']]);
  });

  test.each([['Calendar', 'Calendar'], ['Home', undefined]])('is still that when the menu is opened again: %s', async (name, waiting) => {
    await press(name);
    await key('Escape');
    await openMenu();
    expect(busy()).toEqual(waiting === undefined ? [] : [waiting]);
  });

  test('stops after 13 seconds without an answer', async () => {
    await press('Calendar');
    await pass(OPEN_WAIT - 2 * SETTLED - 1);
    await openMenu();
    expect(busy()).toEqual(['Calendar']);
    await pass(SETTLED);
    expect([busy(), isOpen()]).toEqual([[], true]);
  });

  test('stops when another is pressed, or Home', async () => {
    await receive(SHOW.Stats);
    await press('Calendar');
    await press('Board');
    expect(busy()).toEqual(['Board']);
    await press('Home');
    expect(busy()).toEqual([]);
  });
});

test('while Jarvis is away the entries are off, and the menu still opens and closes', async () => {
  const off = () => buttons().map((element) => element.disabled);
  const all = (isOff: boolean) => ['Home', ...PANELS].map(() => isOff);
  await openMenu();
  expect(off()).toEqual(all(true));
  await connect();
  expect(off()).toEqual(all(false));
  await press('Calendar');
  await drop();
  await openMenu();
  expect([off(), busy()]).toEqual([all(true), []]);
  await press('Stats');
  // On whichever connection.
  expect(sockets.sockets.flatMap((socket) => socket.sent)).toEqual([open('Calendar')]);
  await tap(beside());
  await pass(SETTLED);
  expect(names()).toEqual([]);
  await pass(RECONNECT_DELAY);
  await connect();
  await openMenu();
  expect([off(), busy()]).toEqual([all(false), []]);
});

test('its style moves nothing at rest, and only by transform and opacity', () => {
  const css = cssSource('panels/menu.css').replace(/\/\*[^]*?\*\//g, '');
  expect(css).not.toMatch(/transition|filter|:hover/);
  const moved = [...css.matchAll(/@keyframes[^{]+\{([^]*?\})\s*\}/g)].flatMap(([, steps]) => [...(steps ?? '').matchAll(/([a-z-]+):/g)].map(([, name]) => name));
  expect(new Set(moved)).toEqual(new Set(['transform', 'opacity']));
});
