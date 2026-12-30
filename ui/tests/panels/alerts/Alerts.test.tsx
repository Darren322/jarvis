import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { Alert } from '../../../src/link/protocol';
import { Alerts } from '../../../src/panels/alerts/Alerts';
import { ManualFrames } from '../../orb/fakes';
import { cssSource } from '../cssSource';
import { FakeResizeObserver } from '../ring/fakes';

const DENTIST: Alert = { kind: 'event', text: 'Dentist, 2:00 PM', day: 'Today', time: '1:30 PM', isNew: true };
const PASTA: Alert = { kind: 'timer', text: 'Your pasta is ready, sir.', day: 'Today', time: '12:47 PM', isNew: false };
const OFFLINE: Alert = { kind: 'notice', text: 'I have no internet, sir.', day: 'Yesterday', time: '4:05 PM', isNew: false };
const MORNING: Alert = { kind: 'summary', text: 'Good morning, sir.', day: 'Yesterday', time: '8:41 AM', isNew: false };

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
});

const FRAMES = new ManualFrames();
const show = (alerts: readonly Alert[], hasMore = false) => act(async () => root.render(<Alerts panel={{ alerts, hasMore }} frames={FRAMES} />));

const plain = (element: Element | null | undefined) => (element?.textContent ?? '').replaceAll('\u00a0', ' ');
/** What stands on the page, line by line. */
const lines = () => [...container.querySelectorAll('h2 > span:not([aria-hidden]), h3, p:not([aria-hidden])')].map(plain);
const rowOf = ({ text }: Alert) => [...container.querySelectorAll('li')].find((row) => plain(row).includes(text));

describe('the list', () => {
  test('shows each alert as Jarvis sent it, in his order, under its day once, with its time and its kind in a word', async () => {
    await show([DENTIST, PASTA, OFFLINE, MORNING]);
    expect(lines()).toEqual([
      ...['Alerts', '1 new'],
      ...['Today', '1:30 PM', 'Event', 'Dentist, 2:00 PM', 'New'],
      ...['12:47 PM', 'Timer', 'Your pasta is ready, sir.'],
      ...['Yesterday', '4:05 PM', 'Notice', 'I have no internet, sir.'],
      ...['8:41 AM', 'Summary', 'Good morning, sir.'],
    ]);
  });

  test('says so when nothing is new, and when older ones were left out', async () => {
    await show([PASTA], true);
    expect(lines()).toEqual(['Alerts', 'Nothing new', 'Today', '12:47 PM', 'Timer', 'Your pasta is ready, sir.', 'Older ones are not shown']);
  });

  test('says in one line that there is none', async () => {
    await show([]);
    expect(lines()).toEqual(['Alerts', 'No alerts']);
  });

  test('an alert is text, never markup', async () => {
    await show([{ ...DENTIST, text: '<img src="x"> <b>Dentist</b>' }]);
    expect(lines()).toContain('<img src="x"> <b>Dentist</b>');
    expect(container.querySelector('img, b')).toBeNull();
  });

  test('can be scrolled by key: it is a tab stop with a name', async () => {
    await show([DENTIST]);
    expect(container.querySelector<HTMLElement>('[role="region"][aria-label="What Jarvis told you"]')?.tabIndex).toBe(0);
  });
});

// The browser keeps the place in the list by the rows that stay the same elements.
describe('the rows that are there stay themselves', () => {
  const NEWEST: Alert = { ...DENTIST, text: 'Lunch, 3:00 PM', time: '2:30 PM' };

  test.each<[string, readonly Alert[], readonly Alert[]]>([
    ['a newer one comes', [NEWEST, DENTIST, PASTA, OFFLINE], [DENTIST, PASTA, OFFLINE]],
    ['a newer one comes and the oldest goes', [NEWEST, DENTIST, PASTA], [DENTIST, PASTA]],
    ['they are no longer new', [{ ...DENTIST, isNew: false }, PASTA, OFFLINE], [DENTIST, PASTA, OFFLINE]],
    ['their day is another by now', [NEWEST, { ...DENTIST, day: 'Yesterday' }, { ...PASTA, day: 'Yesterday' }, OFFLINE], [DENTIST, PASTA, OFFLINE]],
  ])('when %s', async (_, next, kept) => {
    await show([DENTIST, PASTA, OFFLINE]);
    const area = container.querySelector('.scroll-content');
    const before = kept.map(rowOf);
    await show(next);
    expect(kept.map(rowOf).every((row, index) => row !== undefined && row === before[index])).toBe(true);
    expect(container.querySelector('.scroll-content')).toBe(area);
  });

  // As an event of every day does.
  test.each<[string, readonly Alert[], readonly Alert[]]>([
    ['', [PASTA, OFFLINE], [PASTA, PASTA, OFFLINE]],
    [', and the oldest of them goes', [PASTA, OFFLINE, PASTA, MORNING, PASTA], [PASTA, PASTA, OFFLINE, PASTA, MORNING]],
  ])('when the newer one reads the same as others%s', async (_, first, next) => {
    await show(first);
    const before = [...container.querySelectorAll('li')];
    await show(next);
    const rows = [...container.querySelectorAll('li')];
    expect(rows.slice(1).map((row) => before.indexOf(row))).toEqual(next.slice(1).map((_row, index) => index));
    expect(before).not.toContain(rows[0]);
  });

  test('a list with nothing of the one before is all new', async () => {
    await show([DENTIST, PASTA]);
    const before = [...container.querySelectorAll('li')];
    await show([OFFLINE, MORNING]);
    expect([...container.querySelectorAll('li')].filter((row) => before.includes(row))).toEqual([]);
  });
});

test('a finger holds the list itself, as the row under it may go, and nothing moves by itself', () => {
  const css = cssSource('panels/alerts/alerts.css').replace(/\/\*[^]*?\*\//g, '');
  expect(css).toMatch(/\.alerts-list \{\s*pointer-events: none;/);
  expect(css).not.toMatch(/animation|transition|@keyframes|filter|:hover/);
});
