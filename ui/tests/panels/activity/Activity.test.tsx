import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { ActivityPanel, Answer } from '../../../src/link/protocol';
import { Activity } from '../../../src/panels/activity/Activity';
import { ManualFrames } from '../../orb/fakes';
import { FakeResizeObserver } from '../ring/fakes';

const FRIDAY: Answer = {
  id: 491,
  day: 'Today',
  time: '2:31 PM',
  kind: 'question',
  outcome: 'answered',
  asked: 'What do I have on Friday?',
  replied: 'You have two events, sir.',
  totalMs: 8727,
  firstSoundMs: 9100,
  steps: [
    { kind: 'model', ms: 1200 },
    { kind: 'tool', name: 'Calendar', ms: 5000, outcome: 'done' },
    { kind: 'model', ms: 2000 },
  ],
  code: null,
};
const CODE: Answer = {
  ...FRIDAY,
  kind: 'code',
  time: '2:28 PM',
  asked: 'How do timers work?',
  steps: [],
  code: { model: 'deepseek', requests: 6, inputTokens: 45_185, outputTokens: null, files: ['src/a.rs', 'src/b.rs'], moreFiles: 3 },
};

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

const show = (answers: readonly Answer[], today: Partial<ActivityPanel['today']> = {}) =>
  act(async () =>
    root.render(<Activity panel={{ today: { answers: 12, failed: 1, averageMs: 3400, ...today }, answers }} frames={new ManualFrames()} />),
  );

/** What is written there, as it reads: no-break spaces are spaces and breaks within a path are nothing. */
const words = (element: Element | null | undefined) => (element?.textContent ?? '').replaceAll('\u00a0', ' ').replaceAll('\u200b', '');
const rows = () => [...container.querySelectorAll<HTMLButtonElement>('button')];
const detail = () => container.querySelector<HTMLElement>('[role="region"]');
const steps = () => [...(detail()?.querySelectorAll('ol li') ?? [])].map(words);
/** Each fact by its name. */
const facts = () => Object.fromEntries([...(detail()?.querySelectorAll('dl > div') ?? [])].map((fact) => [words(fact.querySelector('dt')), words(fact.querySelector('dd'))]));

describe('the list', () => {
  test('shows when each was, how long it took and what was asked, under its day', async () => {
    await show([FRIDAY, { ...FRIDAY, day: 'Yesterday', totalMs: null, asked: 'What time is it?' }]);
    expect(rows().map(words)).toEqual(['2:31 PM8.7 sWhat do I have on Friday?', '2:31 PMnot measuredWhat time is it?']);
    expect([...container.querySelectorAll('section h3')].map(words)).toEqual(['Today', 'Yesterday']);
  });

  test.each([
    ['question', 'Question'],
    ['reminder', 'Reminder'],
    ['code', 'Code question'],
  ] as const)('a %s without its words shows what it was', async (kind, name) => {
    await show([{ ...FRIDAY, kind, asked: null }]);
    expect(words(rows()[0])).toBe(`2:31 PM8.7 s${name}`);
  });

  test.each([
    ['failed', 'Failed'],
    ['stopped', 'Stopped'],
  ] as const)('an answer that %s says so, with a sign', async (outcome, word) => {
    await show([{ ...FRIDAY, outcome }]);
    expect(words(rows()[0])).toContain(word);
    expect(rows()[0]?.querySelector('svg')).not.toBeNull();
    expect(words(detail()?.querySelector('h3'))).toBe(`Question${word}`);
  });

  test('starts with the newest, and a tap shows another, also with the same id', async () => {
    await show([FRIDAY, CODE]);
    const chosen = () => rows().map((row) => row.getAttribute('aria-current'));
    expect([chosen(), detail()?.getAttribute('aria-label')]).toEqual([['true', null], 'Question, Today, 2:31 PM']);
    await act(async () => rows()[1]?.click());
    expect([chosen(), detail()?.getAttribute('aria-label')]).toEqual([[null, 'true'], 'Code question, Today, 2:28 PM']);
  });

  test('a tap on the chosen one brings its times back in sight', async () => {
    await show([FRIDAY]);
    const before = detail();
    if (before === null) {
      throw new Error('no answer');
    }
    before.scrollTop = 300;
    await act(async () => rows()[0]?.click());
    expect(detail()?.scrollTop).toBe(0);
  });
});

describe('today in words', () => {
  test.each<[string, Partial<ActivityPanel['today']>, string]>([
    ['several', {}, '12 answers today · 1 failed · 3.4 s on average'],
    ['one', { answers: 1, failed: 0 }, '1 answer today · none failed · 3.4 s on average'],
    ['no average', { averageMs: null }, '12 answers today · 1 failed · average not measured'],
    ['none', { answers: 0, failed: 0, averageMs: null }, 'No answers today'],
  ])('%s', async (_, today, shown) => {
    await show([FRIDAY], today);
    expect(words(container)).toContain(shown);
  });

  test('without any answer it says so, and there is nothing to choose', async () => {
    await show([], { answers: 0, failed: 0, averageMs: null });
    expect(words(container)).toContain('No answers yet');
    expect(rows()).toEqual([]);
  });
});

describe('the chosen answer', () => {
  test('shows its times, each step in words with the slowest marked, and what is left over', async () => {
    await show([FRIDAY]);
    expect(facts()).toEqual({ Total: '8.7 s', 'First sound': '9.1 s' });
    expect(steps()).toEqual(['Model1.2 s', 'CalendarSlowest5.0 s', 'Model2.0 s', 'Other527 ms']);
  });

  test('what was not measured says so, never 0, and has no bar', async () => {
    await show([{ ...FRIDAY, totalMs: null, firstSoundMs: null, steps: [{ kind: 'memory', ms: null }] }]);
    expect(facts()).toEqual({ Total: 'not measured', 'First sound': 'not measured' });
    expect(steps()).toEqual(['Memorynot measured']);
    expect(words(detail())).not.toContain('0');
  });

  test.each([
    ['failed', 'Failed'],
    ['refused', 'Refused'],
    ['not_finished', 'Not finished'],
  ] as const)('a tool that %s says so', async (outcome, word) => {
    await show([{ ...FRIDAY, totalMs: null, steps: [{ kind: 'tool', name: 'Calendar', ms: 12_000, outcome }] }]);
    expect(steps()).toEqual([`Calendar${word}12.0 s`]);
  });

  test('shows the question and the reply whole and as they are, never as markup', async () => {
    const replied = '<b>Two</b> events:\n- lunch\n- the dentist';
    await show([{ ...FRIDAY, asked: '<img src="x"> and?', replied }]);
    expect([...(detail()?.querySelectorAll('h4 + p') ?? [])].map((each) => each.textContent)).toEqual(['<img src="x"> and?', replied]);
    expect(container.querySelector('b, img')).toBeNull();
  });

  test.each<[string, Partial<Answer>, string]>([
    ['no reply', { replied: null }, 'Jarvis did not reply.'],
    ['a reminder', { kind: 'reminder', asked: null }, 'Jarvis saidYou have two events, sir.'],
    ['neither', { asked: null, replied: null }, 'No words were kept.'],
    ['no steps', { steps: [] }, 'No steps were kept.'],
    ['an old code question', { kind: 'code', steps: [] }, 'What it sent was not kept.'],
  ])('says what is not there: %s', async (_, changes, shown) => {
    await show([{ ...FRIDAY, ...changes }]);
    expect(words(detail())).toContain(shown);
  });

  test('a code question shows what it sent and the files it read, and no bars', async () => {
    await show([CODE]);
    expect(facts()).toMatchObject({ Model: 'deepseek', Requests: '6', 'Tokens sent': '45,185', 'Tokens received': 'not measured' });
    expect([...(detail()?.querySelectorAll('ul li') ?? [])].map(words)).toEqual(['src/a.rs', 'src/b.rs']);
    expect(words(detail())).toContain('Files read: 5');
    expect(words(detail())).toContain('And 3 more');
    expect(steps()).toEqual([]);
  });
});
