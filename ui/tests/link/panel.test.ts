import { expect, test } from 'vitest';
import { openMemory } from '../../src/link/memory';
import { applyPanelMessage, NO_PANEL, type PanelView } from '../../src/link/panel';
import { openMonth } from '../../src/link/month';
import { DECEMBER } from './months';
import { openBoard } from '../../src/link/board';
import { openConversations } from '../../src/link/conversations';
import type { ActivityPanel, AlertsPanel, BoardPanel, BuiltPanel, CalendarPanel, ConversationsPanel, MemoryPanel, PanelMessage, SearchPanel, Stats } from '../../src/link/protocol';

const FIRST: Stats = {
  cpuPercent: 12.5,
  temperatureC: 55,
  ramUsedBytes: 2,
  ramTotalBytes: 8,
  storage: null,
  backup: null,
  disk: null,
  llama: 'up',
  bge: 'down',
};
const SECOND: Stats = { ...FIRST, cpuPercent: 40 };

const SHOW = { type: 'show_panel', panel: 'stats' } as const;
const SHOW_CAMERA = { type: 'show_panel', panel: 'camera' } as const;
const HIDE = { type: 'hide_panel' } as const;
const reading = (stats: Stats) => ({ type: 'stats', stats }) as const;

const WAITING: PanelView = { kind: 'stats', reading: null };
const CAMERA: PanelView = { kind: 'camera' };

test.each([
  // [what happens, before, message, after]
  ['ShowPanel opens the Dashboard with no reading yet', NO_PANEL, SHOW, WAITING],
  ['a reading while the Dashboard shows becomes its reading', WAITING, reading(FIRST), { kind: 'stats', reading: FIRST }],
  ['a newer reading replaces the older one', { kind: 'stats', reading: FIRST }, reading(SECOND), { kind: 'stats', reading: SECOND }],
  ['a reading while no Panel shows is dropped', NO_PANEL, reading(FIRST), NO_PANEL],
  ['HidePanel closes the Dashboard and drops its reading', { kind: 'stats', reading: FIRST }, HIDE, NO_PANEL],
  ['HidePanel with no Panel shown changes nothing', NO_PANEL, HIDE, NO_PANEL],
  ['ShowPanel camera opens the camera', NO_PANEL, SHOW_CAMERA, CAMERA],
  ['the camera replaces the Dashboard and drops its reading', { kind: 'stats', reading: FIRST }, SHOW_CAMERA, CAMERA],
  ['the Dashboard replaces the camera and waits for a reading', CAMERA, SHOW, WAITING],
  ['a reading while the camera shows is dropped', CAMERA, reading(FIRST), CAMERA],
  ['HidePanel closes the camera', CAMERA, HIDE, NO_PANEL],
] as const)('%s', (_, before, message, after) => {
  expect(applyPanelMessage(before, message)).toEqual(after);
});

test('showing the Dashboard while it shows keeps its reading and returns the same view', () => {
  const view: PanelView = { kind: 'stats', reading: FIRST };
  expect(applyPanelMessage(view, SHOW)).toBe(view);
});

test('showing the camera while it shows returns the same view, so nothing re-renders', () => {
  const view: PanelView = { kind: 'camera' };
  expect(applyPanelMessage(view, SHOW_CAMERA)).toBe(view);
  expect(applyPanelMessage(view, reading(FIRST))).toBe(view);
});

test('reopening after HidePanel never shows the old reading', () => {
  let view: PanelView = NO_PANEL;
  for (const message of [SHOW, reading(FIRST), HIDE, SHOW]) {
    view = applyPanelMessage(view, message);
  }
  expect(view).toEqual(WAITING);
});

test('a dropped reading or a repeated HidePanel returns the same view, so nothing re-renders', () => {
  expect(applyPanelMessage(NO_PANEL, reading(FIRST))).toBe(NO_PANEL);
  expect(applyPanelMessage(NO_PANEL, HIDE)).toBe(NO_PANEL);
});

const FACTS: BuiltPanel = { title: 'Facts', parts: [{ kind: 'list', title: 'Facts', items: ['Darren likes tea'] }] };
const GAUGES: BuiltPanel = { title: 'Pi', parts: [{ kind: 'gauge', source: 'cpu' }] };
const build = (panel: BuiltPanel) => ({ type: 'show_built_panel', panel }) as const;
const BUILT_WAITING: PanelView = { kind: 'built', panel: GAUGES, reading: null };

test.each([
  ['ShowBuiltPanel opens its parts with no reading yet', NO_PANEL, build(GAUGES), BUILT_WAITING],
  ['a reading while a built Panel shows feeds its gauges', BUILT_WAITING, reading(FIRST), { ...BUILT_WAITING, reading: FIRST }],
  ['a built Panel replaces the Dashboard and drops its reading', { kind: 'stats', reading: FIRST }, build(GAUGES), BUILT_WAITING],
  ['a built Panel replaces the camera', CAMERA, build(GAUGES), BUILT_WAITING],
  ['a new built Panel replaces the old one and its reading', { ...BUILT_WAITING, reading: FIRST }, build(FACTS), { kind: 'built', panel: FACTS, reading: null }],
  ['the Dashboard replaces a built Panel', { ...BUILT_WAITING, reading: FIRST }, SHOW, WAITING],
  ['the camera replaces a built Panel', BUILT_WAITING, SHOW_CAMERA, CAMERA],
  ['HidePanel closes a built Panel', { ...BUILT_WAITING, reading: FIRST }, HIDE, NO_PANEL],
] as const)('%s', (_, before, message, after) => {
  expect(applyPanelMessage(before, message)).toEqual(after);
});

const calendar = (title: string): CalendarPanel => ({
  view: 'list',
  title,
  days: [{ label: 'Today', events: [{ time: 'All day', title: 'Busy', place: null, next: false }] }],
  hasMore: false,
});
const showCalendar = (title: string) => ({ type: 'show_calendar', panel: calendar(title) }) as const;
const TODAY: PanelView = { kind: 'calendar', panel: calendar('Today') };

test.each([
  ['ShowCalendar opens the calendar', NO_PANEL, showCalendar('Today'), TODAY],
  ['the calendar replaces the Dashboard', { kind: 'stats', reading: FIRST }, showCalendar('Today'), TODAY],
  ['the calendar replaces the camera', CAMERA, showCalendar('Today'), TODAY],
  ['the calendar replaces a built Panel', BUILT_WAITING, showCalendar('Today'), TODAY],
  ['a new calendar replaces the old one', TODAY, showCalendar('Friday'), { kind: 'calendar', panel: calendar('Friday') }],
  ['a reading while the calendar shows is dropped', TODAY, reading(FIRST), TODAY],
  ['the Dashboard replaces the calendar', TODAY, SHOW, WAITING],
  ['the camera replaces the calendar', TODAY, SHOW_CAMERA, CAMERA],
  ['a built Panel replaces the calendar', TODAY, build(GAUGES), BUILT_WAITING],
  ['HidePanel closes the calendar', TODAY, HIDE, NO_PANEL],
] as const)('%s', (_, before, message, after) => {
  expect(applyPanelMessage(before, message)).toEqual(after);
});

const board = (asOf: string): BoardPanel => {
  const empty = { total: 0, cards: [] };
  return { asOf, todo: empty, doing: empty, waiting: empty, done: empty, bin: empty };
};
const showBoard = (asOf: string) => ({ type: 'show_board', panel: board(asOf) }) as const;
const BOARD: PanelView = { kind: 'board', view: openBoard(board('Files of today')) };

// One object, so the token of the opening is the same on both sides.
const MONTH: PanelView = { kind: 'month', view: openMonth(DECEMBER) };

test.each([
  ['a reading while a month shows is dropped', MONTH, reading(FIRST), MONTH],
  ['ShowCalendar takes the place of a month', MONTH, showCalendar('Today'), TODAY],
  ['the board takes the place of a month', MONTH, showBoard('Files of today'), BOARD],
  ['HidePanel closes a month', MONTH, HIDE, NO_PANEL],
  ['ShowBoard opens the board', NO_PANEL, showBoard('Files of today'), BOARD],
  ['the board replaces the Dashboard', { kind: 'stats', reading: FIRST }, showBoard('Files of today'), BOARD],
  ['the board replaces the camera', CAMERA, showBoard('Files of today'), BOARD],
  ['the board replaces a built Panel', BUILT_WAITING, showBoard('Files of today'), BOARD],
  ['the board replaces the calendar', TODAY, showBoard('Files of today'), BOARD],
  ['a new board updates the one that shows', BOARD, showBoard('Files of Friday'), { kind: 'board', view: openBoard(board('Files of Friday')) }],
  ['a reading while the board shows is dropped', BOARD, reading(FIRST), BOARD],
  ['the Dashboard replaces the board', BOARD, SHOW, WAITING],
  ['the camera replaces the board', BOARD, SHOW_CAMERA, CAMERA],
  ['a built Panel replaces the board', BOARD, build(GAUGES), BUILT_WAITING],
  ['the calendar replaces the board', BOARD, showCalendar('Today'), TODAY],
  ['HidePanel closes the board', BOARD, HIDE, NO_PANEL],
] as const)('%s', (_, before, message, after) => {
  expect(applyPanelMessage(before, message)).toEqual(after);
});

const activity = (answers: number): ActivityPanel => ({ today: { answers, failed: 0, averageMs: null }, answers: [] });
const showActivity = (answers: number) => ({ type: 'show_activity', panel: activity(answers) }) as const;
const ACTIVITY: PanelView = { kind: 'activity', panel: activity(1) };

test.each([
  ['ShowActivity opens the answers', NO_PANEL, showActivity(1), ACTIVITY],
  ['the answers replace the Dashboard', { kind: 'stats', reading: FIRST }, showActivity(1), ACTIVITY],
  ['the answers replace the board', BOARD, showActivity(1), ACTIVITY],
  ['newer answers replace the ones that show', ACTIVITY, showActivity(2), { kind: 'activity', panel: activity(2) }],
  ['a reading while the answers show is dropped', ACTIVITY, reading(FIRST), ACTIVITY],
  ['the board replaces the answers', ACTIVITY, showBoard('Files of today'), BOARD],
  ['the Dashboard replaces the answers', ACTIVITY, SHOW, WAITING],
  ['HidePanel closes the answers', ACTIVITY, HIDE, NO_PANEL],
] as const)('%s', (_, before, message, after) => {
  expect(applyPanelMessage(before, message)).toEqual(after);
});

const memory = (...ids: readonly number[]): MemoryPanel => ({ facts: ids.map((id) => ({ id, text: 'x', origin: 'told', day: 'Today' })), removed: null });
const showMemory = (...ids: readonly number[]) => ({ type: 'show_memory', panel: memory(...ids) }) as const;
const MEMORY: PanelView = { kind: 'memory', view: openMemory(memory(1)) };
const SAID = { reason: 'No.', until: 6000 };

test.each<[string, PanelView, PanelMessage, PanelView]>([
  ['ShowMemory opens the facts', NO_PANEL, showMemory(1), MEMORY],
  ['the facts replace the board', BOARD, showMemory(1), MEMORY],
  ['another list updates the one that shows', { kind: 'memory', view: { ...openMemory(memory(1)), refusal: SAID } }, showMemory(2, 1), { kind: 'memory', view: { ...openMemory(memory(2, 1)), refusal: SAID } }],
  ['a reading while the facts show is dropped', MEMORY, reading(FIRST), MEMORY],
  ['the Dashboard replaces the facts', MEMORY, SHOW, WAITING],
  ['HidePanel closes the facts', MEMORY, HIDE, NO_PANEL],
])('%s', (_, before, message, after) => {
  expect(applyPanelMessage(before, message)).toEqual(after);
});

const alerts = (text: string): AlertsPanel => ({ alerts: [{ kind: 'notice', text, day: 'Today', time: '1:30 PM', isNew: true }], hasMore: false });
const search = (id: number): SearchPanel => ({ id, results: [{ title: 'a', site: 'b', text: '', hasPicture: true }] });
const SEARCH: PanelView = { kind: 'search', panel: search(1) };
const ALERTS: PanelView = { kind: 'alerts', panel: alerts('a') };

const conversations = (id: number): ConversationsPanel => ({ conversations: [{ id, title: 'a', day: 'Today', time: '1:30 PM', isPresent: true }], total: 1, removed: null });
const listed = (id: number): PanelView => ({ kind: 'conversations', view: openConversations(conversations(id)) });
const ONE_OPENED: PanelView = {
  kind: 'conversations',
  view: { ...openConversations(conversations(1)), opened: { id: 1, exchanges: [], hasMore: false } },
};

test.each<[string, PanelView, PanelMessage, PanelView]>([
  ['ShowConversations opens the list', NO_PANEL, { type: 'show_conversations', panel: conversations(1) }, listed(1)],
  ['another list closes the conversation that is open', ONE_OPENED, { type: 'show_conversations', panel: conversations(2) }, listed(2)],
  [
    'the list after a delete keeps the page that shows',
    ONE_OPENED,
    { type: 'show_conversations', panel: { ...conversations(1), removed: { kind: 'one', id: 2, title: 'b' } } },
    {
      kind: 'conversations',
      view: { ...openConversations(conversations(1)), list: { ...conversations(1), removed: { kind: 'one', id: 2, title: 'b' } }, opened: { id: 1, exchanges: [], hasMore: false } },
    },
  ],
  ['a reading while the conversations show is dropped', ONE_OPENED, reading(FIRST), ONE_OPENED],
  ['HidePanel closes the conversations', ONE_OPENED, HIDE, NO_PANEL],
  ['ShowAlerts opens the alerts', NO_PANEL, { type: 'show_alerts', panel: alerts('a') }, ALERTS],
  ['the alerts replace the board', BOARD, { type: 'show_alerts', panel: alerts('a') }, ALERTS],
  ['another list replaces the one that shows', ALERTS, { type: 'show_alerts', panel: alerts('b') }, { kind: 'alerts', panel: alerts('b') }],
  ['a reading while the alerts show is dropped', ALERTS, reading(FIRST), ALERTS],
  ['the Dashboard replaces the alerts', ALERTS, SHOW, WAITING],
  ['HidePanel closes the alerts', ALERTS, HIDE, NO_PANEL],
  ['ShowSearch opens a search', NO_PANEL, { type: 'show_search', panel: search(1) }, SEARCH],
  ['another search replaces the one that shows', SEARCH, { type: 'show_search', panel: search(2) }, { kind: 'search', panel: search(2) }],
  ['a reading while a search shows is dropped', SEARCH, reading(FIRST), SEARCH],
  ['the Dashboard replaces a search', SEARCH, SHOW, WAITING],
  ['HidePanel closes a search', SEARCH, HIDE, NO_PANEL],
])('%s', (_, before, message, after) => {
  expect(applyPanelMessage(before, message)).toEqual(after);
});
