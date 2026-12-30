import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { applyMemory, type MemoryEvent, openMemory } from '../../../src/link/memory';
import type { Fact, MemoryPanel } from '../../../src/link/protocol';
import { Memory } from '../../../src/panels/memory/Memory';
import { cssSource } from '../cssSource';
import { ManualFrames } from '../../orb/fakes';
import { FakeResizeObserver, swipe } from '../ring/fakes';

const COAT: Fact = { id: 21, text: 'The user is wearing a coat.', origin: 'noted', day: '30 December' };
const TEA: Fact = { id: 5, text: 'The user likes tea.', origin: 'told', day: '28 December' };
const JOB: Fact = { id: 2, text: 'The user has a job.', origin: 'noted', day: '26 November' };
const WEAK = { id: 16, text: 'The user is weak.' };

let container: HTMLDivElement;
let root: Root;
/** What was asked for, in order. */
let wishes: string[];

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('ResizeObserver', FakeResizeObserver);
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
  container = document.createElement('div');
  document.body.append(container);
  root = createRoot(container);
  wishes = [];
});

afterEach(async () => {
  await act(async () => root.unmount());
  container.remove();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

const FRAMES = new ManualFrames();

/** The page with this list, after these events. */
const show = (facts: readonly Fact[], removed: MemoryPanel['removed'] = null, ...events: readonly MemoryEvent[]) =>
  act(async () =>
    root.render(
      <Memory
        view={events.reduce(applyMemory, openMemory({ facts, removed }))}
        onForget={(id) => wishes.push(`forget ${id}`)}
        onRestore={(id) => wishes.push(`restore ${id}`)}
        frames={FRAMES}
      />,
    ),
  );

const words = () => (container.textContent ?? '').replaceAll('\u00a0', ' ');
const rows = () => [...container.querySelectorAll('li')].map((row) => (row.textContent ?? '').replaceAll('\u00a0', ' '));

function button(name: string): HTMLButtonElement {
  const found = [...container.querySelectorAll('button')].find((each) => each.getAttribute('aria-label') === name);
  if (found === undefined) {
    throw new Error(`no button named ${name}`);
  }
  return found;
}

/** A finger's tap: what lands, lifts and clicks. */
async function tap(target: Element): Promise<void> {
  await swipe(target, [740, 200], [740, 200], 0);
  const click = new MouseEvent('click', { bubbles: true, detail: 1 });
  // jsdom's own clock is not the one the tests move.
  Object.defineProperty(click, 'timeStamp', { value: performance.now() });
  await act(async () => target.dispatchEvent(click));
}

const pass = (ms: number) => act(async () => vi.advanceTimersByTimeAsync(ms));

describe('the list', () => {
  test('shows each fact as Jarvis sent it, in his order, and in words who it is from', async () => {
    await show([COAT, TEA]);
    expect(rows()).toEqual(['The user is wearing a coat.Noted by Jarvis · 30 December', 'The user likes tea.Told by you · 28 December']);
    expect(words()).toContain('2 facts');
  });

  test('a fact is text, never markup', async () => {
    await show([{ ...COAT, text: '<img src="x"> <b>coat</b>' }], { id: 1, text: '<i>weak</i>' });
    expect(words()).toContain('<img src="x"> <b>coat</b>');
    expect(words()).toContain('<i>weak</i>');
    expect(container.querySelector('img, b, i')).toBeNull();
  });

  test.each([
    ['with facts', [COAT], '1 fact'],
    ['empty', [], 'Nothing remembered'],
  ])('%s it says so, and how to add one', async (_, facts, shown) => {
    await show(facts, WEAK);
    expect(words()).toContain(shown);
    expect(words()).toContain('To add one, say “Remember that …”');
  });
});

describe('deleting', () => {
  test('is one tap on the button of that fact; a tap on the rest of the row does nothing', async () => {
    await show([COAT, TEA]);
    await pass(400);
    await tap(container.querySelectorAll('li p')[2] ?? container);
    expect(wishes).toEqual([]);
    await tap(button('Delete: The user likes tea.'));
    expect(wishes).toEqual(['forget 5']);
  });

  test('a finger that scrolls does not delete what it started on', async () => {
    await show([COAT, TEA]);
    await pass(400);
    const target = button('Delete: The user likes tea.');
    await swipe(target, [740, 200], [740, 150], 100);
    await act(async () => target.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 })));
    expect(wishes).toEqual([]);
  });

  test('a fact that waits says so, and the others do not', async () => {
    await show([COAT, TEA], null, { type: 'wish', kind: 'forget', id: 21, nowMs: 0 });
    expect(rows()).toEqual(['The user is wearing a coat.Deleting…', 'The user likes tea.Told by you · 28 December']);
    expect(['Delete: The user is wearing a coat.', 'Delete: The user likes tea.'].map((name) => button(name).getAttribute('aria-busy'))).toEqual(['true', 'false']);
  });

  test('two facts one right after the other, before the rows move, are two', async () => {
    await show([COAT, TEA]);
    await pass(400);
    await tap(button('Delete: The user is wearing a coat.'));
    await tap(button('Delete: The user likes tea.'));
    expect(wishes).toEqual(['forget 21', 'forget 5']);
  });

  test.each<[string, readonly Fact[]]>([
    ['a row went', [TEA, JOB]],
    ['a fact was noted', [{ ...COAT, id: 22 }, COAT, TEA, JOB]],
  ])('a tap within 400 ms after %s deletes nothing: it was meant for the row that stood there', async (_, next) => {
    await show([COAT, TEA, JOB]);
    await pass(400);
    await show(next);
    await pass(399);
    await tap(button('Delete: The user likes tea.'));
    expect(wishes).toEqual([]);
    await pass(1);
    await tap(button('Delete: The user likes tea.'));
    expect(wishes).toEqual(['forget 5']);
  });

  test('a list that moves no row does not stop a tap', async () => {
    await show([COAT, TEA]);
    await pass(400);
    await show([COAT, TEA], WEAK);
    await tap(button('Delete: The user likes tea.'));
    expect(wishes).toEqual(['forget 5']);
  });

  test('by key every press counts', async () => {
    await show([COAT, TEA]);
    await act(async () => button('Delete: The user is wearing a coat.').click());
    await act(async () => button('Delete: The user likes tea.').click());
    expect(wishes).toEqual(['forget 21', 'forget 5']);
  });
});

describe('Undo', () => {
  test('is there only for a fact that can come back, and names it', async () => {
    await show([COAT]);
    expect(words()).not.toContain('Undo');
    await show([COAT], WEAK);
    expect(button('Undo: The user is weak.').textContent).toBe('UndoThe user is weak.');
    await act(async () => button('Undo: The user is weak.').click());
    expect(wishes).toEqual(['restore 16']);
  });

  test('is there after the only fact was deleted', async () => {
    await show([], WEAK);
    expect(button('Undo: The user is weak.').disabled).toBe(false);
  });

  test('waits for the answer, and is off while a fact is being deleted', async () => {
    await show([COAT], WEAK, { type: 'wish', kind: 'restore', id: 16, nowMs: 0 });
    expect(button('Undo: The user is weak.').getAttribute('aria-busy')).toBe('true');
    await show([COAT], WEAK, { type: 'wish', kind: 'forget', id: 21, nowMs: 0 });
    expect(button('Undo: The user is weak.').disabled).toBe(true);
  });
});

describe('a wish that did not come true', () => {
  const alert = () => container.querySelector('[role="alert"]')?.textContent;

  test("shows Jarvis's words, and the row is whole again", async () => {
    await show([COAT], WEAK, { type: 'wish', kind: 'forget', id: 21, nowMs: 0 }, { type: 'refused', reason: 'I cannot <b>now</b>.', nowMs: 0 });
    expect([alert(), rows()]).toEqual(['I cannot <b>now</b>.', ['The user is wearing a coat.Noted by Jarvis · 30 December']]);
    expect(button('Undo: The user is weak.').disabled).toBe(false);
  });

  test('without an answer says so', async () => {
    await show([COAT], null, { type: 'wish', kind: 'forget', id: 21, nowMs: 0 }, { type: 'time', nowMs: 3000 });
    expect([alert(), rows()]).toEqual(['Jarvis did not answer. Try again.', ['The user is wearing a coat.Noted by Jarvis · 30 December']]);
  });
});

test('its buttons are large enough for a finger, and the foot has one height with and without Undo', () => {
  const css = cssSource('panels/memory/memory.css');
  const size = (rule: string, property: string) => Number(new RegExp(`\\n\\.${rule} \\{[^}]*?\\n  ${property}: (\\d+)px`).exec(css)?.[1]);
  expect(Math.min(size('memory-delete', 'width'), size('memory-delete', 'height'), size('memory-undo', 'height'))).toBeGreaterThanOrEqual(48);
  expect(size('memory-foot', 'height')).toBe(size('memory-undo', 'height'));
});
