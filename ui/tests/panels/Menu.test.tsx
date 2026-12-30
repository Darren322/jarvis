import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { JarvisLink, OPEN_WAIT, RECONNECT_DELAY } from '../../src/link/link';
import { Screen } from '../../src/panels/Screen';
import { latest, socketFactory } from '../link/fakeSocket';
import { DECEMBER, monthLine } from '../link/months';
import { fakeRenderers, ManualFrames } from '../orb/fakes';
import { FakeResizeObserver } from './ring/fakes';

const SHOW = {
  Stats: '{"type":"show_panel","panel":"stats"}',
  Camera: '{"type":"show_panel","panel":"camera"}',
  Calendar:
    '{"type":"show_calendar","view":"list","title":"Today","days":[{"label":"Today","events":[]}],"has_more":false}',
  Board:
    '{"type":"show_board","as_of":"Files of today","todo":{"total":0,"cards":[]},"doing":{"total":0,"cards":[]},"waiting":{"total":0,"cards":[]},"done":{"total":0,"cards":[]},"bin":{"total":0,"cards":[]}}',
  Activity: '{"type":"show_activity","today":{"answers":0,"failed":0},"answers":[]}',
  Memory: '{"type":"show_memory","facts":[]}',
};
const SHOW_BUILT = '{"type":"show_built_panel","title":"Pi","parts":[{"kind":"gauge","source":"cpu"}]}';
const HIDE_PANEL = '{"type":"hide_panel"}';
const STATS =
  '{"type":"stats","cpu_percent":12.5,"ram_used_bytes":2469606195,"ram_total_bytes":8464105472,"llama":"up","bge":"down"}';
const PANEL_CLOSED = '{"type":"panel_closed"}';
const PANELS = ['Board', 'Calendar', 'Stats', 'Camera', 'Activity', 'Memory'] as const;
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
const pass = (ms: number) => act(async () => vi.advanceTimersByTimeAsync(ms));
const sent = () => latest(sockets.sockets).sent;

const buttons = () => [...container.querySelectorAll<HTMLButtonElement>('nav[aria-label="Panels"] button')];

function button(name: string): HTMLButtonElement {
  const found = buttons().find((element) => element.textContent === name);
  if (found === undefined) {
    throw new Error(`no button named ${name}`);
  }
  return found;
}

/** A finger on `name`: what lands on the button and passes on up, then the click. */
const press = (name: string) =>
  act(async () => {
    const target = button(name);
    for (const type of ['pointerdown', 'pointerup']) {
      target.dispatchEvent(new PointerEvent(type, { bubbles: true }));
    }
    target.click();
  });

const busy = () => buttons().filter((element) => element.getAttribute('aria-busy') === 'true').map((element) => element.textContent);
const marked = () => buttons().filter((element) => element.hasAttribute('aria-current')).map((element) => element.textContent);

describe('the menu', () => {
  test('has the six Panels, and Home above them while a Panel shows', async () => {
    await connect();
    expect(buttons().map((element) => element.textContent)).toEqual([...PANELS]);
    await receive(SHOW.Stats);
    expect(buttons().map((element) => element.textContent)).toEqual(['Home', ...PANELS]);
    await receive(HIDE_PANEL);
    expect(buttons().map((element) => element.textContent)).toEqual([...PANELS]);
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

  test('Home closes the Panel, once', async () => {
    await connect();
    await receive(SHOW.Camera);
    await press('Home');
    expect(sent()).toEqual([PANEL_CLOSED]);
    expect(link.shownPanel).toBeNull();
  });

  test('marks the Panel that shows, and none for a built one', async () => {
    await connect();
    expect(marked()).toEqual([]);
    for (const name of PANELS) {
      await receive(SHOW[name]);
      expect(marked()).toEqual([name]);
    }
    await receive(monthLine(DECEMBER));
    expect(marked()).toEqual(['Calendar']);
    await receive(SHOW_BUILT);
    expect(marked()).toEqual([]);
  });

  test('keeps the focus on the pressed button when its Panel opens', async () => {
    await connect();
    button('Stats').focus();
    await press('Stats');
    await receive(SHOW.Stats);
    expect(document.activeElement).toBe(button('Stats'));
  });
});

describe('a button that waits for its Panel', () => {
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

  test('stops when the Panel that is already open comes again', async () => {
    await receive(SHOW.Stats);
    await press('Stats');
    expect(busy()).toEqual(['Stats']);
    await receive(SHOW.Stats);
    expect(busy()).toEqual([]);
  });

  test('stops when Jarvis closes the Panel', async () => {
    await receive(SHOW.Stats);
    await press('Calendar');
    await receive(HIDE_PANEL);
    expect(busy()).toEqual([]);
  });

  test('stops after 13 seconds without an answer, counted from the last press', async () => {
    await press('Calendar');
    await pass(OPEN_WAIT - 1);
    expect(busy()).toEqual(['Calendar']);
    await press('Calendar');
    await pass(OPEN_WAIT - 1);
    expect(busy()).toEqual(['Calendar']);
    await pass(1);
    expect(busy()).toEqual([]);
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

describe('while Jarvis is away', () => {
  test('the buttons are off, and on again when Jarvis is back', async () => {
    const off = () => buttons().map((element) => element.disabled);
    const all = (isOff: boolean) => PANELS.map(() => isOff);
    expect(off()).toEqual(all(true));
    await connect();
    expect(off()).toEqual(all(false));
    await press('Calendar');
    await drop();
    expect([off(), busy()]).toEqual([all(true), []]);
    await press('Stats');
    expect(sent()).toEqual([open('Calendar')]);
    await pass(RECONNECT_DELAY);
    await connect();
    expect([off(), busy()]).toEqual([all(false), []]);
  });
});
