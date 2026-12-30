import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { JarvisLink, RECONNECT_DELAY } from '../../src/link/link';
import { Screen } from '../../src/panels/Screen';
import { latest, socketFactory } from '../link/fakeSocket';
import { fakeRenderers, ManualFrames } from '../orb/fakes';
import { cssSource } from './cssSource';

const status = (name: string) => `{"type":"wake_word","status":"${name}"}`;
const ask = (on: boolean) => `{"type":"set_wake_word","on":${on}}`;
const SHOW_STATS = '{"type":"show_panel","panel":"stats"}';
const FOUR_TIMERS = JSON.stringify({ type: 'timers', timers: [1, 2, 3, 4].map((id) => ({ id, ends_at_ms: 5, state: 'pending' })) });

let container: HTMLDivElement;
let root: Root;
let link: JarvisLink;
let sockets: ReturnType<typeof socketFactory>;

beforeEach(async () => {
  vi.useFakeTimers();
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
  vi.useRealTimers();
});

const connect = () => act(async () => latest(sockets.sockets).open());
const drop = () => act(async () => latest(sockets.sockets).fail());
const receive = (line: string) => act(async () => latest(sockets.sockets).receive(line));
const pass = (ms: number) => act(async () => vi.advanceTimersByTimeAsync(ms));
const sent = () => latest(sockets.sockets).sent;

/** The button by what a screen reader calls it. */
const find = () => [...container.querySelectorAll('button')].find((element) => element.getAttribute('aria-label')?.includes('his name'));

function button(): HTMLButtonElement {
  const found = find();
  if (found === undefined) {
    throw new Error('no button for the wake word');
  }
  return found;
}

/** A finger on it: what lands on the button and passes on up, then the click. */
const press = () =>
  act(async () => {
    const target = button();
    for (const type of ['pointerdown', 'pointerup']) {
      target.dispatchEvent(new PointerEvent(type, { bubbles: true }));
    }
    target.click();
  });

const isBusy = () => button().getAttribute('aria-busy') === 'true';

test('there is no button before Jarvis has said anything of it', async () => {
  expect(find()).toBeUndefined();
  await connect();
  await receive(SHOW_STATS);
  expect(find()).toBeUndefined();
  await drop();
  expect(find()).toBeUndefined();
});

describe.each([
  // [status, the word, what the name says besides, pressed, what a tap asks for]
  ['on', 'On', /^On\. Jarvis listens .* stop/, 'true', false],
  ['off', 'Off', /^Off\. Jarvis does not listen .* start/, 'false', true],
  ['failed', 'Failed', /^Failed\. Jarvis cannot listen .* try again/, 'false', true],
] as const)('%s', (name, word, label, pressed, wanted) => {
  beforeEach(async () => {
    await connect();
    await receive(status(name));
  });

  test('is written, and named with what it means and what a tap does', () => {
    expect(button().textContent).toBe(word);
    expect(button().getAttribute('aria-label')).toMatch(label);
    expect([button().getAttribute('aria-pressed'), button().disabled, isBusy()]).toEqual([pressed, false, false]);
  });

  test('a tap asks for the other thing, waits as it is, and is nothing else', async () => {
    await receive(SHOW_STATS);
    await press();
    expect(sent()).toEqual([ask(wanted)]);
    expect([button().textContent, isBusy(), link.shownPanel]).toEqual([word, true, 'stats']);
    await receive(status(name));
    expect([button().textContent, isBusy()]).toEqual([word, false]);
  });
});

test('each state has its own drawing', async () => {
  await connect();
  const drawings = new Set<string | undefined>();
  for (const name of ['on', 'off', 'failed']) {
    await receive(status(name));
    drawings.add(button().querySelector('svg')?.innerHTML);
  }
  await drop();
  drawings.add(button().querySelector('svg')?.innerHTML);
  expect(drawings.size).toBe(4);
});

test('a status that nobody asked for shows too', async () => {
  await connect();
  await receive(status('on'));
  await receive(status('failed'));
  expect([button().textContent, isBusy()]).toEqual(['Failed', false]);
});

test('it is the same button at the same place in every view, and keeps the focus', async () => {
  await connect();
  await receive(status('on'));
  const first = button();
  const place = first.getAttribute('style');
  first.focus();
  for (const line of [SHOW_STATS, FOUR_TIMERS, '{"type":"hide_panel"}', status('off')]) {
    await receive(line);
    expect([button() === first, first.getAttribute('style'), document.activeElement === first]).toEqual([true, place, true]);
  }
});

test('while Jarvis is away it is off and says no state; back without a status there is none', async () => {
  await connect();
  await receive(status('on'));
  await press();
  await drop();
  expect([button().textContent, button().disabled, isBusy(), button().getAttribute('aria-pressed')]).toEqual(['Away', true, false, 'false']);
  await press();
  expect(sent()).toEqual([ask(false)]);
  await pass(RECONNECT_DELAY);
  expect(button().disabled).toBe(true);
  await connect();
  expect(find()).toBeUndefined();
  await receive(status('off'));
  expect([button().textContent, button().disabled]).toEqual(['Off', false]);
});

test('with less motion, what waits stands still', () => {
  expect(cssSource('panels/wakeWord.css')).not.toMatch(/animation|transition/);
  expect(cssSource('panels/menu.css')).toMatch(/prefers-reduced-motion: reduce\) \{\s*\.menu-button\[aria-busy='true'\]::after \{\s*animation: none;/);
});
