import { act, Profiler } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { JarvisLink } from '../../src/link/link';
import { Screen } from '../../src/panels/Screen';
import { latest, socketFactory } from '../link/fakeSocket';
import { DECEMBER, JANUARY, monthLine } from '../link/months';
import { fakeRenderers, ManualFrames } from '../orb/fakes';
import { allValues } from './dashboardQueries';
import { middleOf, Mouse, stubLayout } from './board/mouse';
import { FakeResizeObserver, pointer, swipe } from './ring/fakes';

const TAP = '{"type":"tap"}';
const PANEL_CLOSED = '{"type":"panel_closed"}';
const PANEL_TOUCHED = '{"type":"panel_touched"}';
const SHOW_STATS = '{"type":"show_panel","panel":"stats"}';
const SHOW_CAMERA = '{"type":"show_panel","panel":"camera"}';
const HIDE_PANEL = '{"type":"hide_panel"}';
const SHOW_BUILT =
  '{"type":"show_built_panel","title":"Pi","parts":[{"kind":"gauge","source":"cpu"},{"kind":"card","title":"Note","text":"<b>bold</b>"}]}';
const SHOW_CALENDAR =
  '{"type":"show_calendar","view":"list","title":"Today","days":[{"label":"Today","events":[{"time":"2:00 PM to 3:00 PM","title":"<b>Dentist</b>","next":true}]}],"has_more":false}';
const SHOW_RING =
  '{"type":"show_calendar","view":"ring","title":"This week","days":[{"label":"Today","events":[]},{"label":"Tomorrow","events":[]},{"label":"Day 3","events":[]},{"label":"Day 4","events":[]},{"label":"Day 5","events":[]},{"label":"Day 6","events":[]},{"label":"Day 7","events":[]}],"has_more":false}';
const SHOW_BOARD =
  '{"type":"show_board","as_of":"Files of today","todo":{"total":1,"cards":[{"id":"panel-touch","area":"Planned","title":"Touching the Panels","checks":[],"met":0,"total":0}]},"doing":{"total":0,"cards":[]},"waiting":{"total":0,"cards":[]},"done":{"total":0,"cards":[]},"bin":{"total":0,"cards":[]}}';
const STATS =
  '{"type":"stats","cpu_percent":12.5,"ram_used_bytes":2469606195,"ram_total_bytes":8464105472,"llama":"up","bge":"down"}';

let container: HTMLDivElement;
let root: Root;
let links: JarvisLink[] = [];

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  for (const link of links) {
    link.stop();
  }
  links = [];
});

/** Mounts the Screen on a connected link with a fake socket and a fake renderer; counts React commits. */
async function mountScreen() {
  const sockets = socketFactory();
  const link = new JarvisLink({ createSocket: sockets.create });
  links.push(link);
  let commits = 0;
  const renderers = fakeRenderers();
  const frames = new ManualFrames();
  await act(async () => {
    root.render(
      <Profiler id="screen" onRender={() => (commits += 1)}>
        <Screen source={link} onTap={link.tap} createRenderer={renderers.create} frames={frames} />
      </Profiler>,
    );
  });
  link.start();
  const socket = latest(sockets.sockets);
  await act(async () => socket.open());
  /** Jarvis sends these lines, inside `act` so React catches up. */
  const receive = async (...lines: string[]) => {
    await act(async () => {
      for (const line of lines) {
        socket.receive(line);
      }
    });
  };
  return { link, socket, receive, commits: () => commits, renderers: renderers.made, frames };
}

function orb(): HTMLElement {
  const element = container.querySelector<HTMLElement>('[aria-label="Jarvis orb: tap to talk"]');
  if (element === null) {
    throw new Error('no Orb');
  }
  return element;
}

/** The Orb's place as its props set it: left, top, width, height. */
function orbBox(): string[] {
  const { left, top, width, height } = orb().style;
  return [left, top, width, height];
}

function panel(): HTMLElement | null {
  return container.querySelector<HTMLElement>('section[aria-label="Stats"]');
}

function builtPanel(): HTMLElement | null {
  return container.querySelector<HTMLElement>('section[aria-label="Built panel"]');
}

function calendarPanel(): HTMLElement | null {
  return container.querySelector<HTMLElement>('section[aria-label="Calendar"]');
}

function boardPanel(): HTMLElement | null {
  return container.querySelector<HTMLElement>('section[aria-label="Work board"]');
}

function cameraPanel(): HTMLElement | null {
  return container.querySelector<HTMLElement>('section[aria-label="Camera"]');
}

/** The camera's picture, failing the test if it is not shown. */
function picture(): HTMLImageElement {
  const image = cameraPanel()?.querySelector('img');
  if (image === null || image === undefined) {
    throw new Error('no camera picture');
  }
  return image;
}

async function pointerDown(target: Element) {
  await act(async () => {
    target.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
  });
}

async function pointerUp(target: Element) {
  await act(async () => {
    target.dispatchEvent(new PointerEvent('pointerup', { bubbles: true }));
  });
}

const FULL = () => ['0px', '0px', `${window.innerWidth}px`, `${window.innerHeight}px`];
const CORNER = ['12px', '12px', '160px', '160px'];

describe('the Orb and the Panel', () => {
  test('with no Panel the Orb fills the window under the menu', async () => {
    await mountScreen();
    expect(orbBox()).toEqual(FULL());
    expect(panel()).toBeNull();
    expect(container.querySelector('.panel-outside')).toBeNull();
  });

  test('ShowPanel stats moves the Orb to its corner size and HidePanel moves it back', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_STATS);
    expect(orbBox()).toEqual(CORNER);
    expect(panel()).not.toBeNull();
    await receive(HIDE_PANEL);
    expect(orbBox()).toEqual(FULL());
    expect(panel()).toBeNull();
  });

  test('the Orb is drawn after the Panel, so it stays on top', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_STATS);
    const order = [...container.children].map((element) => element.getAttribute('aria-label') ?? element.className);
    expect(order).toEqual(['panel-outside', 'Stats', 'Jarvis orb: tap to talk', 'Panels']);
  });

  test('the Dashboard waits for its first reading, then renders it', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_STATS);
    expect(allValues(container).CPU).toBe('—');
    await receive(STATS);
    expect(allValues(container)).toEqual({
      CPU: '13%',
      Temperature: 'Unavailable',
      Memory: '2.3 / 7.9 GB',
      Storage: 'Unavailable',
      llama: 'Up',
      BGE: 'Down',
    });
  });

  test('the Dashboard shows the backup while Jarvis sends one, and goes back to what it was without', async () => {
    vi.stubGlobal('ResizeObserver', FakeResizeObserver);
    const { receive } = await mountScreen();
    const backup =
      '"backup":{"database":{"state":"old","last":"Monday 28 December, 3:30 AM","copies":12},"files":{"state":"none","copies":0}},"disk":{"available_bytes":970662608896,"total_bytes":983349346304}';
    await receive(SHOW_STATS, STATS.replace('}', `,${backup}}`));
    expect(allValues(container)).toMatchObject({
      "Pi's own disk": 'Unavailable',
      'USB disk': '13 / 983 GB',
      "Jarvis's memory": 'Too old',
      'Your files': 'No copy yet',
    });
    await receive(STATS);
    expect(Object.keys(allValues(container))).toEqual(['CPU', 'Temperature', 'Memory', 'Storage', 'llama', 'BGE']);
    vi.unstubAllGlobals();
  });

  test('a dropped connection hides the Panel and gives the Orb the window back', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_STATS, STATS);
    await act(async () => socket.fail());
    expect(panel()).toBeNull();
    expect(orbBox()).toEqual(FULL());
  });
});

describe('the camera Panel', () => {
  test('ShowPanel camera shows the picture from the camera URL with the Orb in its corner', async () => {
    const { link, receive } = await mountScreen();
    await receive(SHOW_CAMERA);
    expect(orbBox()).toEqual(CORNER);
    expect(panel()).toBeNull();
    const source = new URL(picture().getAttribute('src') ?? '');
    expect(`${source.origin}${source.pathname}`).toBe(link.cameraUrl);
    expect(source.searchParams.get('showing')).not.toBeNull();
    expect(picture().getAttribute('alt')).toBe('Camera');
  });

  test('showing the camera again asks for a new picture, so it is never the last still frame', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_CAMERA);
    const first = picture().getAttribute('src');
    await receive(HIDE_PANEL);
    await receive(SHOW_CAMERA);
    expect(picture().getAttribute('src')).not.toBe(first);
  });

  test('a render while the camera shows keeps the same picture request', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_CAMERA);
    const first = picture().getAttribute('src');
    await receive(SHOW_CAMERA);
    expect(picture().getAttribute('src')).toBe(first);
  });

  test('the Orb is drawn after the camera Panel, so it stays on top', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_CAMERA);
    const order = [...container.children].map((element) => element.getAttribute('aria-label') ?? element.className);
    expect(order).toEqual(['panel-outside', 'Camera', 'Jarvis orb: tap to talk', 'Panels']);
  });

  test('the stats replace the camera and the camera replaces the stats', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_STATS, STATS);
    await receive(SHOW_CAMERA);
    expect(panel()).toBeNull();
    expect(cameraPanel()).not.toBeNull();
    await receive(SHOW_STATS);
    expect(cameraPanel()).toBeNull();
    expect(allValues(container).CPU).toBe('—');
  });

  test('HidePanel removes the picture, which ends its request, and gives the Orb the window back', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_CAMERA);
    await receive(HIDE_PANEL);
    expect(cameraPanel()).toBeNull();
    expect(container.querySelector('img')).toBeNull();
    expect(orbBox()).toEqual(FULL());
  });

  test('a tap outside the camera Panel sends one PanelClosed and hides it', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_CAMERA);
    const outside = container.querySelector('.panel-outside');
    if (outside === null) {
      throw new Error('nothing catches taps outside the Panel');
    }
    await pointerDown(outside);
    expect(socket.sent).toEqual([PANEL_CLOSED]);
    expect(cameraPanel()).toBeNull();
  });

  test('a tap on the picture only says that it was touched, and the camera stays', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_CAMERA);
    await pointerDown(picture());
    expect(socket.sent).toEqual([PANEL_TOUCHED]);
    expect(cameraPanel()).not.toBeNull();
  });

  test('a dropped connection hides the camera Panel', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_CAMERA);
    await act(async () => socket.fail());
    expect(cameraPanel()).toBeNull();
    expect(orbBox()).toEqual(FULL());
  });

  test('state and level messages cause no React render while the camera shows', async () => {
    const { receive, commits } = await mountScreen();
    await receive(SHOW_CAMERA);
    const before = commits();
    await receive(
      '{"type":"state","state":"listening"}',
      ...Array.from({ length: 50 }, (_, index) => JSON.stringify({ type: 'level', level: index / 50, source: 'mic' })),
      STATS,
    );
    expect(commits()).toBe(before);
  });
});

describe('taps', () => {
  test('a tap outside the Panel sends one PanelClosed, hides the Panel and moves the Orb back', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_STATS, STATS);
    const outside = container.querySelector('.panel-outside');
    if (outside === null) {
      throw new Error('nothing catches taps outside the Panel');
    }
    await pointerDown(outside);
    expect(socket.sent).toEqual([PANEL_CLOSED]);
    expect(panel()).toBeNull();
    expect(orbBox()).toEqual(FULL());
  });

  test('the tap that closes the Panel is none on the Orb, which grows under the finger', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_STATS);
    const outside = container.querySelector('.panel-outside');
    if (outside === null) {
      throw new Error('nothing catches taps outside the Panel');
    }
    await pointerDown(outside);
    expect(orbBox()).toEqual(FULL());
    await pointerUp(orb());
    expect(socket.sent).toEqual([PANEL_CLOSED]);
  });

  test('a tap inside the Panel only says that it was touched, and the Panel stays', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_STATS, STATS);
    const shown = panel();
    const value = container.querySelector('.dashboard-figure');
    if (shown === null || value === null) {
      throw new Error('the Dashboard did not render');
    }
    await pointerDown(value);
    expect(socket.sent).toEqual([PANEL_TOUCHED]);
    expect(panel()).not.toBeNull();
  });

  test.each([
    ['the stats', SHOW_STATS],
    ['the camera', SHOW_CAMERA],
    ['a built Panel', SHOW_BUILT],
    ['a calendar', SHOW_CALENDAR],
    ['the board', SHOW_BOARD],
  ])('a touch or a new key on %s says so, a key held down does not say it again', async (_, showIt) => {
    vi.stubGlobal('ResizeObserver', FakeResizeObserver);
    const { socket, receive } = await mountScreen();
    const clock = vi.spyOn(performance, 'now').mockReturnValue(10_000);
    await receive(showIt);
    const frame = container.querySelector('.panel');
    if (frame === null) {
      throw new Error('no Panel');
    }
    const key = (repeat: boolean) => act(async () => void frame.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', bubbles: true, repeat })));
    await pointerDown(frame);
    expect(socket.sent).toEqual([PANEL_TOUCHED]);
    clock.mockReturnValue(12_000);
    await key(true);
    expect(socket.sent).toHaveLength(1);
    await key(false);
    expect(socket.sent).toEqual([PANEL_TOUCHED, PANEL_TOUCHED]);
    clock.mockRestore();
    vi.unstubAllGlobals();
  });

  test('a tap on the Orb sends one Tap and the Panel stays', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_STATS);
    await pointerDown(orb());
    await pointerUp(orb());
    expect(socket.sent).toEqual([TAP]);
    expect(panel()).not.toBeNull();
    expect(orbBox()).toEqual(CORNER);
  });
});

describe('re-renders', () => {
  test('state and level messages cause no React render while the Dashboard shows', async () => {
    const { receive, commits } = await mountScreen();
    await receive(SHOW_STATS, STATS);
    const before = commits();
    await receive(
      '{"type":"state","state":"speaking"}',
      ...Array.from({ length: 100 }, (_, index) =>
        JSON.stringify({ type: 'level', level: (index + 1) / 100, source: 'speech' }),
      ),
      '{"type":"state","state":"idle"}',
    );
    expect(commits()).toBe(before);
  });

  test('a reading re-renders the Dashboard once', async () => {
    const { receive, commits } = await mountScreen();
    await receive(SHOW_STATS);
    const before = commits();
    await receive(STATS);
    expect(commits()).toBe(before + 1);
  });
});

describe('the built Panel', () => {
  test('ShowBuiltPanel shows its parts with the Orb in its corner, drawn on top', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_BUILT);
    expect(orbBox()).toEqual(CORNER);
    expect(builtPanel()?.querySelector('h2')?.textContent).toBe('Pi');
    expect(builtPanel()?.querySelector('p')?.textContent).toBe('<b>bold</b>');
    expect(builtPanel()?.querySelector('b')).toBeNull();
    const order = [...container.children].map((element) => element.getAttribute('aria-label') ?? element.className);
    expect(order).toEqual(['panel-outside', 'Built panel', 'Jarvis orb: tap to talk', 'Panels']);
  });

  test('its gauge waits for a reading, then shows the latest one', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_BUILT);
    expect(allValues(container)).toEqual({ CPU: '—' });
    await receive(STATS);
    expect(allValues(container)).toEqual({ CPU: '13%' });
  });

  test('a reading re-renders the built Panel once', async () => {
    const { receive, commits } = await mountScreen();
    await receive(SHOW_BUILT);
    const before = commits();
    await receive(STATS);
    expect(commits()).toBe(before + 1);
  });

  test('a tap outside it sends one PanelClosed and hides it', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_BUILT);
    const outside = container.querySelector('.panel-outside');
    if (outside === null) {
      throw new Error('nothing catches taps outside the Panel');
    }
    await pointerDown(outside);
    expect(socket.sent).toEqual([PANEL_CLOSED]);
    expect(builtPanel()).toBeNull();
    expect(orbBox()).toEqual(FULL());
  });

  test('a tap inside it only says that it was touched, and it stays', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_BUILT);
    const shown = builtPanel();
    if (shown === null) {
      throw new Error('the built Panel did not render');
    }
    await pointerDown(shown);
    expect(socket.sent).toEqual([PANEL_TOUCHED]);
    expect(builtPanel()).not.toBeNull();
  });

  test('the stats and the camera replace it, and HidePanel closes it', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_BUILT, STATS);
    await receive(SHOW_STATS);
    expect(builtPanel()).toBeNull();
    expect(allValues(container).CPU).toBe('—');
    await receive(SHOW_BUILT);
    await receive(SHOW_CAMERA);
    expect(builtPanel()).toBeNull();
    expect(cameraPanel()).not.toBeNull();
    await receive(SHOW_BUILT);
    await receive(HIDE_PANEL);
    expect(builtPanel()).toBeNull();
    expect(orbBox()).toEqual(FULL());
  });

  test('a new built Panel replaces the one shown', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_BUILT);
    await receive('{"type":"show_built_panel","title":"Shopping","parts":[{"kind":"list","title":"To buy","items":["milk","eggs"]}]}');
    expect(builtPanel()?.querySelector('h2')?.textContent).toBe('Shopping');
    expect([...container.querySelectorAll('li')].map((item) => item.textContent)).toEqual(['milk', 'eggs']);
  });
});

describe('the calendar Panel', () => {
  test('ShowCalendar shows its events with the Orb in its corner, drawn on top', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_CALENDAR);
    expect(orbBox()).toEqual(CORNER);
    expect(calendarPanel()?.textContent).toContain('<b>Dentist</b>');
    const order = [...container.children].map((element) => element.getAttribute('aria-label') ?? element.className);
    expect(order).toEqual(['panel-outside', 'Calendar', 'Jarvis orb: tap to talk', 'Panels']);
  });

  test.each([
    ['the stats', SHOW_STATS, panel],
    ['the camera', SHOW_CAMERA, cameraPanel],
    ['a built Panel', SHOW_BUILT, builtPanel],
  ])('it opens over %s, and each opens over it', async (_, showOther, other) => {
    const { receive } = await mountScreen();
    await receive(showOther);
    await receive(SHOW_CALENDAR);
    expect([other(), calendarPanel() !== null]).toEqual([null, true]);
    await receive(showOther);
    expect([other() !== null, calendarPanel()]).toEqual([true, null]);
  });

  test('a tap outside it sends one PanelClosed and hides it, and a tap inside does not', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_CALENDAR);
    const event = calendarPanel()?.querySelector('li');
    const outside = container.querySelector('.panel-outside');
    if (event === null || event === undefined || outside === null) {
      throw new Error('the calendar did not render');
    }
    await pointerDown(event);
    expect(socket.sent).toEqual([PANEL_TOUCHED]);
    await pointerDown(outside);
    expect(socket.sent).toEqual([PANEL_TOUCHED, PANEL_CLOSED]);
    expect(calendarPanel()).toBeNull();
  });

  test('HidePanel closes it', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_CALENDAR, HIDE_PANEL);
    expect(calendarPanel()).toBeNull();
    expect(orbBox()).toEqual(FULL());
  });
});

describe('the calendar as a month', () => {
  beforeEach(() => vi.stubGlobal('ResizeObserver', FakeResizeObserver));
  afterEach(() => vi.unstubAllGlobals());

  const button = (name: string) => {
    const found = [...container.querySelectorAll('button')].find((each) => (each.ariaLabel ?? each.textContent) === name);
    if (found === undefined) {
      throw new Error(`no button ${name}`);
    }
    return found;
  };
  const press = (name: string) => act(async () => button(name).click());
  const heading = () => calendarPanel()?.querySelector('h2')?.textContent;
  const isDayOpen = () => calendarPanel()?.querySelector('article[aria-label="Day 3"]') !== null;

  test('it leads to the ring and the ring back to it; what shows stays until the other one comes', async () => {
    const { socket, receive } = await mountScreen();
    await receive(monthLine(DECEMBER));
    await press('Week');
    expect([socket.sent, heading(), button('Week').ariaBusy]).toEqual([['{"type":"open_panel","panel":"calendar_week"}'], 'Title of 2026-12', 'true']);
    await receive(SHOW_RING);
    expect([heading(), button('Month').ariaBusy]).toEqual(['This week', 'false']);
    await press('Month');
    expect([socket.sent.at(-1), heading(), button('Month').ariaBusy]).toEqual(['{"type":"open_panel","panel":"calendar"}', 'This week', 'true']);
    await receive(monthLine(DECEMBER));
    expect(heading()).toBe('Title of 2026-12');
  });

  test('a list of events has no way to the month: it answers a question', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_CALENDAR);
    expect(calendarPanel()?.querySelector('button')).toBeNull();
  });

  test('the menu opens this month anew, with no day open; the same month sent again leaves the day open', async () => {
    const { link, receive } = await mountScreen();
    await receive(monthLine(DECEMBER));
    await press('Day 3, nothing planned');
    await receive(monthLine(DECEMBER));
    expect(isDayOpen()).toBe(true);
    link.openPanel('calendar');
    await receive(monthLine(DECEMBER));
    expect([isDayOpen(), heading()]).toEqual([false, 'Title of 2026-12']);
  });

  test('a turn is told to Jarvis as a touch too, so the Panel stays, and its month comes into the same Panel', async () => {
    const { socket, receive } = await mountScreen();
    await receive(monthLine(DECEMBER));
    await pointerDown(button('Next month'));
    await press('Next month');
    await receive(monthLine(JANUARY));
    expect([socket.sent, heading(), orbBox()]).toEqual([[PANEL_TOUCHED, '{"type":"open_month","month":"2027-01"}'], 'Title of 2027-01', CORNER]);
  });
});

describe('the board Panel', () => {
  beforeEach(() => vi.stubGlobal('ResizeObserver', FakeResizeObserver));
  afterEach(() => vi.unstubAllGlobals());

  const card = () => {
    const found = boardPanel()?.querySelector('li button');
    if (!(found instanceof HTMLElement)) {
      throw new Error('the board did not render');
    }
    return found;
  };
  const isOpened = () => boardPanel()?.querySelector('article') !== null;

  test.each([
    ['the stats', SHOW_STATS, panel],
    ['the camera', SHOW_CAMERA, cameraPanel],
    ['a built Panel', SHOW_BUILT, builtPanel],
    ['the calendar', SHOW_CALENDAR, calendarPanel],
  ])('it opens over %s, and each opens over it', async (_, showOther, other) => {
    const { receive } = await mountScreen();
    await receive(showOther);
    await receive(SHOW_BOARD);
    expect([other(), boardPanel() !== null, orbBox()]).toEqual([null, true, CORNER]);
    await receive(showOther);
    expect([other() !== null, boardPanel()]).toEqual([true, null]);
  });

  test('a tap outside closes it; a finger that starts inside and ends outside does not', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_BOARD);
    const outside = container.querySelector('.panel-outside');
    if (outside === null) {
      throw new Error('nothing catches taps outside the Panel');
    }
    await pointer(card(), 'pointerdown', { x: 300, y: 300, timeMs: 0 });
    await pointer(outside, 'pointermove', { x: 790, y: 470, timeMs: 100 });
    await pointer(outside, 'pointerup', { x: 790, y: 470, timeMs: 200 });
    expect([boardPanel() !== null, socket.sent]).toEqual([true, [PANEL_TOUCHED]]);
    await pointerDown(outside);
    expect([boardPanel(), socket.sent]).toEqual([null, [PANEL_TOUCHED, PANEL_CLOSED]]);
  });

  test('a timer and an updated board leave an opened card open; a board that opens again starts with none', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_BOARD);
    await act(async () => card().click());
    await receive('{"type":"timers","timers":[{"id":1,"ends_at_ms":1763830800000,"state":"running"}]}');
    expect(isOpened()).toBe(true);
    await receive(SHOW_BOARD);
    expect(isOpened()).toBe(true);
    await receive(HIDE_PANEL);
    await receive(SHOW_BOARD);
    expect(isOpened()).toBe(false);
  });

  describe('and the Orb', () => {
    const hungry = 0.2;
    let mouse: Mouse;

    beforeEach(() => {
      mouse = new Mouse();
      stubLayout();
      // jsdom animates nothing.
      Element.prototype.animate = () => ({ onfinish: null, cancel: () => undefined }) as unknown as Animation;
    });

    afterEach(() => {
      Reflect.deleteProperty(Element.prototype, 'animate');
      mouse.restore();
      vi.restoreAllMocks();
    });

    /** Holds the board's card over Done; `mouth` is how far the Orb's is open after a while. */
    async function holdOverDone() {
      const mounted = await mountScreen();
      let now = 0;
      const mouth = async (seconds = 0.6) => {
        await act(async () => {
          for (let time = 0; time < seconds; time += 1 / 30) {
            now += 1000 / 30;
            mounted.frames.tick(now);
          }
        });
        return mounted.renderers[0]?.last.mouthOpen ?? 0;
      };
      await mounted.receive('{"type":"state","state":"idle"}', SHOW_BOARD);
      await mouth(2);
      await mouse.down(card(), [290, 105]);
      await mouse.move([300, 105]);
      await mouse.move(middleOf('done'));
      return { ...mounted, mouth };
    }

    test('it opens its mouth for a card over Done, and swallows it', async () => {
      const { mouth, socket } = await holdOverDone();
      expect(await mouth()).toBeGreaterThan(hungry);
      await mouse.up();
      expect(await mouth(0.4)).toBeLessThan(hungry / 2);
      expect(socket.sent).toContain('{"type":"move_card","card":"panel-touch","to":"done"}');
    });

    test.each([
      ['another Panel', SHOW_STATS],
      ['nothing', HIDE_PANEL],
    ])('it closes its mouth when %s takes the place of the board while the card is held', async (_, message) => {
      const { receive, mouth } = await holdOverDone();
      expect(await mouth()).toBeGreaterThan(hungry);
      await receive(message);
      expect(await mouth()).toBeLessThan(hungry / 2);
    });
  });

  test('HidePanel closes it', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_BOARD, HIDE_PANEL);
    expect([boardPanel(), orbBox()]).toEqual([null, FULL()]);
  });
});

describe('the activity Panel', () => {
  beforeEach(() => vi.stubGlobal('ResizeObserver', FakeResizeObserver));
  afterEach(() => vi.unstubAllGlobals());

  const activityPanel = () => container.querySelector<HTMLElement>('section[aria-label="Activity"]');
  const answer = (id: number, asked: string) => ({ id, day: 'Today', time: '1:00 PM', kind: 'question', outcome: 'answered', asked, steps: [] });
  const show = (...asked: string[]) =>
    JSON.stringify({ type: 'show_activity', today: { answers: 2, failed: 0 }, answers: asked.map((words, index) => answer(index, words)) });
  const chosen = () => activityPanel()?.querySelector('button[aria-current]')?.textContent;

  test('it opens over another Panel, and another opens over it', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_STATS);
    await receive(show('One?'));
    expect([panel(), activityPanel() !== null, orbBox()]).toEqual([null, true, CORNER]);
    await receive(SHOW_BOARD);
    expect([activityPanel(), boardPanel() !== null]).toEqual([null, true]);
  });

  test('a timer keeps the chosen answer; answers sent anew start at the newest', async () => {
    const { receive } = await mountScreen();
    await receive(show('Newest?', 'Older?'));
    expect(chosen()).toContain('Newest?');
    await act(async () => activityPanel()?.querySelectorAll<HTMLElement>('li button')[1]?.click());
    await receive('{"type":"timers","timers":[{"id":1,"ends_at_ms":1763830800000,"state":"running"}]}');
    expect(chosen()).toContain('Older?');
    await receive(show('Newest?', 'Older?'));
    expect(chosen()).toContain('Newest?');
  });
});

describe('the memory Panel', () => {
  beforeEach(() => vi.stubGlobal('ResizeObserver', FakeResizeObserver));
  afterEach(() => vi.unstubAllGlobals());

  const memoryPanel = () => container.querySelector<HTMLElement>('section[aria-label="Memory"]');
  const show = (ids: readonly number[], removed?: number) =>
    JSON.stringify({
      type: 'show_memory',
      facts: ids.map((id) => ({ id, text: `Fact ${id}`, origin: 'noted', day: 'Today' })),
      ...(removed === undefined ? {} : { removed: { id: removed, text: `Fact ${removed}` } }),
    });
  const facts = () => [...(memoryPanel()?.querySelectorAll('li') ?? [])].map((row) => row.querySelector('p')?.textContent);
  const press = (name: string) => act(async () => memoryPanel()?.querySelector<HTMLElement>(`button[aria-label="${name}"]`)?.click());

  test('it opens over another Panel, and another opens over it', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_STATS);
    await receive(show([1]));
    expect([panel(), memoryPanel() !== null, orbBox()]).toEqual([null, true, CORNER]);
    await receive(SHOW_BOARD);
    expect([memoryPanel(), boardPanel() !== null]).toEqual([null, true]);
  });

  test('a delete and Undo ask Jarvis, his lists change the page, and it keeps its place', async () => {
    const { receive, socket } = await mountScreen();
    await receive(show([3, 2, 1]));
    const area = memoryPanel()?.querySelector('.scroll-content');
    if (area === null || area === undefined) {
      throw new Error('nothing scrolls');
    }
    area.scrollTop = 120;
    await press('Delete: Fact 2');
    expect([socket.sent, facts()]).toEqual([['{"type":"forget_fact","id":2}'], ['Fact 3', 'Fact 2', 'Fact 1']]);
    await receive(show([3, 1], 2));
    expect(facts()).toEqual(['Fact 3', 'Fact 1']);
    await press('Undo: Fact 2');
    await receive(show([3, 2, 1]));
    expect([socket.sent.at(-1), facts()]).toEqual(['{"type":"restore_fact","id":2}', ['Fact 3', 'Fact 2', 'Fact 1']]);
    expect([memoryPanel()?.querySelector('.scroll-content') === area, area.scrollTop]).toEqual([true, 120]);
  });
});

describe('a search', () => {
  beforeEach(() => vi.stubGlobal('ResizeObserver', FakeResizeObserver));
  afterEach(() => vi.unstubAllGlobals());

  test('opens as a Panel with a name, and another one starts anew with nothing opened', async () => {
    const search = (id: number) =>
      JSON.stringify({ type: 'show_search', id, results: ['a', 'b'].map((title) => ({ title, site: 'example.com', text: '', picture: true })) });
    const { receive } = await mountScreen();
    await receive(search(1));
    const panelOf = () => container.querySelector<HTMLElement>('section[aria-label="Web search"]');
    expect([...(panelOf()?.querySelectorAll('img') ?? [])].map((image) => image.src)).toEqual(['http://127.0.0.1:8765/picture/1/0', 'http://127.0.0.1:8765/picture/1/1']);
    await act(async () => panelOf()?.querySelector<HTMLButtonElement>('.search-tile')?.click());
    expect(panelOf()?.querySelector('.search-open')).not.toBeNull();
    await receive(search(2));
    expect(panelOf()?.querySelector('.search-open')).toBeNull();
    expect(panelOf()?.querySelector('img')?.src).toBe('http://127.0.0.1:8765/picture/2/0');
  });
});

describe('the alerts Panel', () => {
  beforeEach(() => vi.stubGlobal('ResizeObserver', FakeResizeObserver));
  afterEach(() => vi.unstubAllGlobals());

  const alertsPanel = () => container.querySelector<HTMLElement>('section[aria-label="Alerts"]');
  const show = (texts: readonly string[]) =>
    JSON.stringify({ type: 'show_alerts', alerts: texts.map((text) => ({ kind: 'notice', text, day: 'Today', time: '1:30 PM', new: true })), has_more: false });

  test('it opens over another Panel, and one that arrives while it shows comes on top and keeps the place', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_STATS);
    await receive(show(['Old']));
    expect([panel(), alertsPanel() !== null, orbBox()]).toEqual([null, true, CORNER]);
    const area = alertsPanel()?.querySelector('.scroll-content');
    if (area === null || area === undefined) {
      throw new Error('nothing scrolls');
    }
    area.scrollTop = 120;
    await receive(show(['Newer', 'Old']));
    expect([...area.querySelectorAll('.alert-text')].map((text) => text.textContent)).toEqual(['Newer', 'Old']);
    expect([alertsPanel()?.querySelector('.scroll-content') === area, area.scrollTop]).toEqual([true, 120]);
  });
});

describe('the conversations Panel', () => {
  beforeEach(() => vi.stubGlobal('ResizeObserver', FakeResizeObserver));
  afterEach(() => vi.unstubAllGlobals());

  const page = () => container.querySelector<HTMLElement>('section[aria-label="Conversations"]');
  const list = (...ids: readonly number[]) =>
    JSON.stringify({ type: 'show_conversations', conversations: ids.map((id) => ({ id, title: `talk ${id}`, day: 'Today', time: '1:30 PM', present: false })), total: ids.length });
  const click = (element: Element | null | undefined) => act(async () => void element?.dispatchEvent(new MouseEvent('click', { bubbles: true })));

  test('a tapped one opens over the list, Back shows the list at its place, and a new list starts at the newest', async () => {
    const { receive } = await mountScreen();
    await receive(list(2, 1));
    const area = page()?.querySelector('.scroll-content');
    if (area === null || area === undefined) {
      throw new Error('nothing scrolls');
    }
    area.scrollTop = 120;
    await click(page()?.querySelectorAll('.conversations-row')[1]);
    await receive('{"type":"show_conversation","id":1,"exchanges":[{"asked":"hello"}],"has_more":false}');
    expect(page()?.querySelector('article h2')?.textContent).toBe('talk 1');
    await click(page()?.querySelector('.conversation-back'));
    expect([page()?.querySelector('article'), page()?.querySelector('.scroll-content') === area, area.scrollTop]).toEqual([null, true, 120]);
    await receive(list(3, 2, 1));
    expect([page()?.querySelector('.scroll-content') === area, page()?.querySelectorAll('.conversations-row').length]).toEqual([false, 3]);
  });

  test('the bin takes one off the list at once, which keeps its place, and Undo brings it back', async () => {
    const { receive, socket } = await mountScreen();
    await receive(list(3, 2, 1));
    const area = page()?.querySelector('.scroll-content') as Element;
    area.scrollTop = 120;
    const titles = () => [...(page()?.querySelectorAll('.conversations-title') ?? [])].map((title) => title.textContent);
    await click(page()?.querySelectorAll('.conversations-row')[1]);
    await receive('{"type":"show_conversation","id":2,"exchanges":[{"asked":"hello"}],"has_more":false}');
    await click(page()?.querySelector('.conversation-delete'));
    expect([page()?.querySelector('article'), titles()]).toEqual([null, ['talk 3', 'talk 1']]);
    await receive(list(3, 1).replace('"total":2', '"total":2,"removed":{"kind":"one","id":2,"title":"talk 2"}'));
    await click(page()?.querySelector('.conversations-undo'));
    await receive(list(3, 2, 1));
    expect([titles(), page()?.querySelector('.conversations-undo')]).toEqual([['talk 3', 'talk 2', 'talk 1'], null]);
    expect([page()?.querySelector('.scroll-content') === area, area.scrollTop]).toEqual([true, 120]);
    expect(socket.sent.slice(-2)).toEqual(['{"type":"delete_conversation","id":2}', '{"type":"restore_conversation","id":2}']);
  });

  test('Delete all takes a second tap, empties the list at once, and Undo brings all back', async () => {
    const { receive, socket } = await mountScreen();
    await receive(list(3, 2, 1));
    const rows = () => page()?.querySelectorAll('.conversations-row').length;
    const button = (name: string) => [...(page()?.querySelectorAll('button') ?? [])].find((each) => each.textContent === name);
    const before = socket.sent.length;
    await click(button('Delete all'));
    expect([socket.sent.length - before, rows()]).toEqual([0, 3]);
    await click(button('Delete'));
    expect(rows()).toBe(0);
    await receive('{"type":"show_conversations","conversations":[],"total":0,"removed":{"kind":"all","count":3}}');
    await click(page()?.querySelector('.conversations-undo'));
    await receive(list(3, 2, 1));
    expect([rows(), page()?.querySelector('.conversations-undo')]).toEqual([3, null]);
    expect(socket.sent.slice(before)).toEqual(['{"type":"delete_all_conversations"}', '{"type":"restore_all_conversations"}']);
  });
});

describe('the ring of days', () => {
  let ringFrames: ManualFrames;
  let now: number;

  beforeEach(() => {
    ringFrames = new ManualFrames();
    now = 0;
    vi.stubGlobal('ResizeObserver', FakeResizeObserver);
    vi.stubGlobal('requestAnimationFrame', (callback: (timeMs: number) => void) => ringFrames.request(callback));
    vi.stubGlobal('cancelAnimationFrame', (id: number) => ringFrames.cancel(id));
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(252);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  /** Lets the ring and the Orb run for `seconds`. */
  const pass = (seconds: number, orbFrames: ManualFrames) =>
    act(async () => {
      for (let frame = 0; frame < seconds * 60; frame += 1) {
        now += 1000 / 60;
        ringFrames.tick(now);
        orbFrames.tick(now);
      }
    });
  const footer = () => container.querySelector('footer p')?.textContent;
  const next = () => act(async () => container.querySelector<HTMLElement>('button[aria-label="Next day"]')?.click());

  test('each ring Jarvis sends opens at its first day, and a timer leaves the day as it is', async () => {
    const { receive, frames } = await mountScreen();
    await receive(SHOW_RING);
    await next();
    await pass(2, frames);
    await receive('{"type":"timers","timers":[{"id":1,"ends_at_ms":1763830800000,"state":"running"}]}');
    expect(footer()).toBe('Tomorrow');
    await receive(SHOW_RING);
    expect(footer()).toBe('Today');
  });

  test('a ring thrown round and round makes the Orb dizzy, and sends no more than one touch', async () => {
    const { receive, socket, renderers, frames } = await mountScreen();
    vi.spyOn(performance, 'now').mockReturnValue(10_000);
    await receive(SHOW_RING);
    await pass(2, frames);
    const ring = container.querySelector('[role="group"]');
    if (ring === null) {
      throw new Error('no ring');
    }
    await swipe(ring, [700, 200], [200, 200], 100);
    expect(renderers[0]?.last.dizzy).toBeLessThan(0.1);
    await pass(2, frames);
    expect(renderers[0]?.last.dizzy).toBeGreaterThan(0.9);
    expect(socket.sent).toEqual([PANEL_TOUCHED]);
  });

  test('closing it while it turns leaves no frame behind', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_RING);
    await next();
    expect(ringFrames.pending).toBe(1);
    await receive(HIDE_PANEL);
    expect(ringFrames.pending).toBe(0);
  });
});

describe('the timer strip', () => {
  const TIMERS =
    '{"type":"timers","timers":[{"id":3,"label":"Time to sleep","ends_at_ms":9007199254740991,"state":"pending"},{"id":4,"ends_at_ms":0,"state":"ended"}]}';
  const NO_TIMERS = '{"type":"timers","timers":[]}';

  function strip(): HTMLElement | null {
    return container.querySelector<HTMLElement>('section[aria-label="Timers"]');
  }

  function order(): string[] {
    return [...container.children].map((element) => element.getAttribute('aria-label') ?? element.className);
  }

  async function click(name: string) {
    const button = [...container.querySelectorAll('button')].find(
      (element) => (element.getAttribute('aria-label') ?? element.textContent) === name,
    );
    if (button === undefined) {
      throw new Error(`no button named ${name}`);
    }
    await act(async () => button.click());
  }

  test('it shows at the top right over the full-size Orb, drawn last so a tap reaches it', async () => {
    const { receive } = await mountScreen();
    await receive(TIMERS);
    expect(order()).toEqual(['Jarvis orb: tap to talk', 'Panels', 'Timers']);
    const { top, right, width } = strip()?.style ?? {};
    expect([top, right, width]).toEqual(['12px', '12px', '160px']);
    expect(orbBox()).toEqual(FULL());
  });

  test('with a Panel it stays, drawn last, and the Panel narrows to leave it room', async () => {
    const { receive } = await mountScreen();
    await receive(SHOW_STATS, TIMERS);
    expect(order()).toEqual(['panel-outside', 'Stats', 'Jarvis orb: tap to talk', 'Panels', 'Timers']);
    expect(panel()?.style.right).toBe('184px');
    expect(panel()?.classList.contains('panel-beside-timers')).toBe(true);
    expect(orbBox()).toEqual(CORNER);
    await receive(NO_TIMERS);
    expect(strip()).toBeNull();
    expect(panel()?.style.right).toBe('20px');
    expect(panel()?.classList.contains('panel-beside-timers')).toBe(false);
  });

  test('taps on the strip while a Panel shows send only the timer answers: the Panel stays open', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_BUILT, TIMERS);
    const box = strip();
    if (box === null) {
      throw new Error('no strip');
    }
    await pointerDown(box);
    await click("Set 'Time to sleep'");
    await click('Timer Ended');
    expect(socket.sent).toEqual(['{"type":"confirm_timer","id":3}', '{"type":"cancel_timer","id":4}']);
    expect(builtPanel()).not.toBeNull();
  });

  test('a tap on the strip with no Panel is not a Tap on the Orb', async () => {
    const { socket, receive } = await mountScreen();
    await receive(TIMERS);
    const box = strip();
    if (box === null) {
      throw new Error('no strip');
    }
    await pointerDown(box);
    await click("Don't set 'Time to sleep'");
    expect(socket.sent).toEqual(['{"type":"reject_timer","id":3}']);
  });

  test('a dropped connection clears the strip until Jarvis sends the timers again', async () => {
    const { socket, receive } = await mountScreen();
    await receive(SHOW_STATS, TIMERS);
    await act(async () => socket.fail());
    expect(strip()).toBeNull();
  });

  test('a timers message is one React commit, and state and level messages cause none while the strip shows', async () => {
    const { receive, commits } = await mountScreen();
    await receive(SHOW_STATS, STATS);
    let before = commits();
    await receive(TIMERS);
    expect(commits()).toBe(before + 1);
    before = commits();
    await receive(
      '{"type":"state","state":"speaking"}',
      ...Array.from({ length: 30 }, (_, index) => JSON.stringify({ type: 'level', level: index / 30, source: 'speech' })),
    );
    expect(commits()).toBe(before);
  });
});
