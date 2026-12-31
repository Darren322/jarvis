import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { JarvisLink, RECONNECT_DELAY } from '../../src/link/link';
import { Screen } from '../../src/panels/Screen';
import { latest, socketFactory } from '../link/fakeSocket';
import { fakeRenderers, ManualFrames } from '../orb/fakes';
import { cssSource } from './cssSource';

const GONE = '{"type":"internet","gone":true}';
const BACK = '{"type":"internet","gone":false}';
const VIEWS = [
  '{"type":"show_panel","panel":"stats"}',
  JSON.stringify({ type: 'timers', timers: [{ id: 1, ends_at_ms: 5, state: 'pending' }] }),
  '{"type":"alerts_unseen","count":3}',
  '{"type":"hide_panel"}',
];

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
const receive = (line: string) => act(async () => latest(sockets.sockets).receive(line));

const find = () => container.querySelector('[role="status"]');
/** What the sign says, also to a screen reader; `null` without one. */
const sign = () => find()?.textContent ?? null;

test('nothing shows until Jarvis says that the internet is gone, and nothing once it is back', async () => {
  expect(sign()).toBeNull();
  await connect();
  expect(sign()).toBeNull();
  await receive(GONE);
  expect(sign()).toBe('No internet');
  await receive(BACK);
  expect(sign()).toBeNull();
});

test('it stays as it is with a Panel, timers and alerts, and there is nothing to press', async () => {
  await connect();
  const buttons = () => container.querySelectorAll('button').length;
  const before = buttons();
  await receive(GONE);
  expect(buttons()).toBe(before);
  const first = find();
  for (const view of VIEWS) {
    await receive(view);
    expect([sign(), find() === first]).toEqual(['No internet', true]);
  }
  expect(latest(sockets.sockets).sent).toEqual([]);
});

test('when Jarvis goes away the sign goes, and it is back only when he says it again', async () => {
  await connect();
  await receive(GONE);
  await act(async () => latest(sockets.sockets).fail());
  expect(sign()).toBeNull();
  await act(async () => vi.advanceTimersByTimeAsync(RECONNECT_DELAY));
  await connect();
  expect(sign()).toBeNull();
  await receive(GONE);
  expect(sign()).toBe('No internet');
});

test('a finger goes through it, and nothing in it moves', () => {
  const css = cssSource('panels/noInternet.css');
  expect(css).toMatch(/\.no-internet \{[^}]*pointer-events: none;/);
  expect(css).not.toMatch(/animation|transition/);
});
