import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import type { CalendarEvent, CalendarPanel } from '../../src/link/protocol';
import { Calendar } from '../../src/panels/Calendar';
import { FakeResizeObserver } from './ring/fakes';

let container: HTMLDivElement;
let root: Root;

beforeEach(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  container = document.createElement('div');
  root = createRoot(container);
});

afterEach(async () => {
  await act(async () => root.unmount());
});

async function show(panel: CalendarPanel) {
  await act(async () => root.render(<Calendar panel={panel} />));
}

function event(time: string, title: string, more: Partial<CalendarEvent> = {}): CalendarEvent {
  return { time, title, place: null, next: false, ...more };
}

/** The texts under `element` in reading order, with plain spaces. */
function texts(element: ParentNode | null | undefined): string[] {
  return [...(element?.querySelectorAll('h3, p') ?? [])].map((text) => (text.textContent ?? '').replaceAll('\u00a0', ' '));
}

test('each day shows its label, then its events with their time, title, place and which is next', async () => {
  await show({
    view: 'list',
    title: 'This week',
    days: [
      {
        label: 'Today',
        events: [
          event('All day', "Mum's birthday"),
          event('2:00 PM to 3:00 PM', 'Dentist', { place: 'Gurney Plaza', next: true }),
        ],
      },
      { label: 'Friday 1 January', events: [event('All day', 'Busy')] },
    ],
    hasMore: false,
  });
  expect(container.querySelector('h2')?.textContent).toBe('This week');
  expect([...(container.querySelector('ul')?.children ?? [])].map(texts)).toEqual([
    ['Today', 'All day', "Mum's birthday", '2:00 PM to 3:00 PM', 'Dentist', 'Gurney Plaza', 'Next'],
    ['Friday 1 January', 'All day', 'Busy'],
  ]);
});

const today = (title: string, hasMore = false): CalendarPanel => ({
  view: 'list',
  title,
  days: [{ label: 'Today', events: [event('All day', 'Busy')] }],
  hasMore,
});

test('a single day that the title already names is not named twice', async () => {
  await show(today('Today'));
  expect(texts(container)).toEqual(['All day', 'Busy']);
  await show(today('Today, afternoon'));
  expect(texts(container)).toEqual(['Today', 'All day', 'Busy']);
});

test('the heading says that only the first events are shown, and nothing when all are', async () => {
  await show(today('Today', true));
  expect(container.querySelector('h2')?.textContent).toBe('TodayFirst 1 shown');
  await show(today('Today', false));
  expect(container.querySelector('h2')?.textContent).toBe('Today');
});

test("a stranger's title and place are shown as text, never as markup", async () => {
  await show({
    view: 'list',
    title: 'Today',
    days: [{ label: 'Today', events: [event('All day', '<img src=x onerror=alert(1)>', { place: '<b>here</b>' })] }],
    hasMore: false,
  });
  expect(texts(container)).toEqual(['All day', '<img src=x onerror=alert(1)>', '<b>here</b>']);
  expect(container.querySelector('img, b')).toBeNull();
});

const nothingOn = (title: string, label: string): CalendarPanel => ({ view: 'list', title, days: [{ label, events: [] }], hasMore: false });

test('a day without events says that nothing is planned, and its day once', async () => {
  await show(nothingOn('Today', 'Today'));
  expect([container.querySelector('h2')?.textContent, ...texts(container)]).toEqual(['Today', 'Nothing planned']);
  await show(nothingOn('Friday, afternoon', 'Friday 1 January'));
  expect(texts(container)).toEqual(['Nothing planned', 'Friday 1 January']);
});

test('between days with events, one without says so in its place', async () => {
  await show({
    view: 'list',
    title: 'Next events',
    days: [
      { label: 'Today', events: [] },
      { label: 'Tomorrow', events: [event('All day', 'Busy')] },
    ],
    hasMore: false,
  });
  expect(texts(container)).toEqual(['Today', 'Nothing planned', 'Tomorrow', 'All day', 'Busy']);
});

test('Jarvis says whether it is a list or a ring, whatever the days', async () => {
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  await show({ ...today('Today'), view: 'ring' });
  expect(container.querySelector('[aria-roledescription="ring of days"]')).not.toBeNull();
  await show(today('Today'));
  expect(container.querySelector('[aria-roledescription="ring of days"]')).toBeNull();
  vi.unstubAllGlobals();
});
