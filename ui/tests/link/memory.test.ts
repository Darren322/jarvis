import { describe, expect, test } from 'vitest';
import { applyMemory, isWaiting, memoryDeadline, type MemoryEvent, type MemoryView, openMemory } from '../../src/link/memory';
import type { MemoryPanel } from '../../src/link/protocol';

/** A list of these facts, newest first, with this one deleted last. */
const list = (ids: readonly number[], removed: number | null = null): MemoryPanel => ({
  facts: ids.map((id) => ({ id, text: `Fact ${id}`, origin: 'noted', day: 'Today' })),
  removed: removed === null ? null : { id: removed, text: `Fact ${removed}` },
});

const forget = (id: number, nowMs = 0): MemoryEvent => ({ type: 'wish', kind: 'forget', id, nowMs });
const restore = (id: number, nowMs = 0): MemoryEvent => ({ type: 'wish', kind: 'restore', id, nowMs });
const sent = (panel: MemoryPanel): MemoryEvent => ({ type: 'sent', panel });
const refused = (nowMs: number): MemoryEvent => ({ type: 'refused', reason: 'No.', nowMs });
const after = (panel: MemoryPanel, ...events: readonly MemoryEvent[]) => events.reduce(applyMemory, openMemory(panel));
const waiting = (view: MemoryView) => view.waiting.map(({ kind, id }) => `${kind} ${id}`);
const ids = (view: MemoryView) => view.sent.facts.map(({ id }) => id);

describe('a wish', () => {
  test('waits, and the list stays as Jarvis sent it until his next one', () => {
    const view = after(list([3, 2, 1]), forget(2));
    expect([ids(view), waiting(view), isWaiting(view, 'forget', 2), isWaiting(view, 'forget', 3)]).toEqual([[3, 2, 1], ['forget 2'], true, false]);
    const answered = applyMemory(view, sent(list([3, 1], 2)));
    expect([ids(answered), waiting(answered), answered.sent.removed?.id]).toEqual([[3, 1], [], 2]);
  });

  test.each<[string, MemoryPanel, readonly MemoryEvent[], MemoryEvent]>([
    ['a second tap on a fact that waits', list([2, 1]), [forget(2)], forget(2)],
    ['a fact that is not there', list([2, 1], 3), [], forget(3)],
    ['Undo of nothing', list([2, 1]), [], restore(3)],
    ['Undo of another than the last', list([2, 1], 3), [], restore(4)],
    ['a second Undo', list([2, 1], 3), [restore(3)], restore(3)],
    ['Undo while a fact is being deleted, which is then the last', list([2, 1], 3), [forget(2)], restore(3)],
  ])('%s is none', (_, panel, before, event) => {
    const view = after(panel, ...before);
    expect(applyMemory(view, event)).toBe(view);
  });

  test('two quick deletes both wait, and each list answers its own', () => {
    const view = after(list([3, 2, 1]), forget(3), forget(1));
    expect(waiting(view)).toEqual(['forget 3', 'forget 1']);
    const first = applyMemory(view, sent(list([2, 1], 3)));
    expect(waiting(first)).toEqual(['forget 1']);
    expect(waiting(applyMemory(first, sent(list([2], 1))))).toEqual([]);
  });

  test('a list that came for a fact said meanwhile answers neither a delete nor Undo', () => {
    expect(waiting(after(list([2, 1]), forget(2), sent(list([3, 2, 1]))))).toEqual(['forget 2']);
    expect(waiting(after(list([2, 1], 3), restore(3), sent(list([4, 2, 1], 3))))).toEqual(['restore 3']);
  });

  test.each([
    ['the fact is back', list([3, 2, 1])],
    ['it can no longer come back', list([2, 1])],
    ['another one was deleted by voice', list([2], 1)],
  ])('Undo is over when %s', (_, panel) => {
    expect(waiting(after(list([2, 1], 3), restore(3), sent(panel)))).toEqual([]);
  });
});

describe('a refusal', () => {
  test('is of the oldest wish, keeps the list and stays for 6 s', () => {
    const view = after(list([3, 2, 1]), forget(3), forget(1), refused(100));
    expect([ids(view), waiting(view), view.refusal]).toEqual([[3, 2, 1], ['forget 1'], { reason: 'No.', until: 6100 }]);
    const alone = after(list([1]), refused(100));
    expect(applyMemory(alone, { type: 'time', nowMs: 6099 })).toBe(alone);
    expect(applyMemory(alone, { type: 'time', nowMs: 6100 }).refusal).toBeNull();
  });

  test('goes with the next wish, and stays when a list comes', () => {
    const view = after(list([2, 1]), refused(0));
    expect(applyMemory(view, sent(list([3, 2, 1]))).refusal?.reason).toBe('No.');
    expect(applyMemory(view, forget(1)).refusal).toBeNull();
  });
});

describe('without an answer', () => {
  test('a wish is taken back after 3 s and says so, and can be made again', () => {
    const view = after(list([2, 1]), forget(2, 100));
    expect(applyMemory(view, { type: 'time', nowMs: 3099 })).toBe(view);
    const lost = applyMemory(view, { type: 'time', nowMs: 3100 });
    expect([waiting(lost), lost.refusal]).toEqual([[], { reason: null, until: 9100 }]);
    expect(waiting(applyMemory(lost, forget(2, 3200)))).toEqual(['forget 2']);
  });

  test('that is no longer said once a list comes', () => {
    expect(after(list([2, 1]), forget(2), { type: 'time', nowMs: 3000 }, sent(list([1], 2))).refusal).toBeNull();
  });
});

test('the next deadline is the first of what waits and what is said', () => {
  expect(memoryDeadline(after(list([2, 1])))).toBeNull();
  expect(memoryDeadline(after(list([2, 1]), forget(2, 100), forget(1, 50)))).toBe(3050);
  expect(memoryDeadline(after(list([2, 1]), refused(0)))).toBe(6000);
});
