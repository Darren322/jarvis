import { expect, test } from 'vitest';
import type { Answer, AnswerStep } from '../../../src/link/protocol';
import { barsOf } from '../../../src/panels/activity/bars';

const model = (ms: number | null): AnswerStep => ({ kind: 'model', ms });
const tool = (ms: number | null, outcome: 'done' | 'failed' = 'done'): AnswerStep => ({ kind: 'tool', name: 'Calendar', ms, outcome });
const answer = (totalMs: number | null, steps: readonly AnswerStep[]): Answer => ({
  id: 1,
  day: 'Today',
  time: '2:31 PM',
  kind: 'question',
  outcome: 'answered',
  asked: null,
  replied: null,
  totalMs,
  firstSoundMs: null,
  steps,
  code: null,
});
const lengths = (totalMs: number | null, steps: readonly AnswerStep[]) => barsOf(answer(totalMs, steps)).bars.map(({ name, length }) => [name, length]);

test.each<[string, number | null, readonly AnswerStep[], unknown]>([
  ['each is its part of the total, and the rest is other', 10_000, [model(1000), tool(5000)], [['Model', 0.1], ['Calendar', 0.5], ['Other', 0.4]]],
  ['nothing is left over', 6000, [model(1000), tool(5000)], [['Model', 1000 / 6000], ['Calendar', 5000 / 6000]]],
  ['one millisecond is left over', 100, [model(99)], [['Model', 0.99], ['Other', 0.01]]],
  ['a step without a time has no bar, and what is left is not known', 10_000, [{ kind: 'memory', ms: null }, model(5000)], [['Memory', null], ['Model', 0.5]]],
  ['without a total the longest is the whole width', null, [model(1000), tool(4000)], [['Model', 0.25], ['Calendar', 1]]],
  ['steps that take longer than the total stay within the width', 1000, [model(500), tool(2000)], [['Model', 0.25], ['Calendar', 1]]],
  ['no step has a time', 10_000, [model(null)], [['Model', null]]],
  ['there are no steps, so nothing is left over either', 10_000, [], []],
  ['a step of 0', 0, [model(0)], [['Model', 0]]],
])('%s', (_, totalMs, steps, bars) => {
  expect(lengths(totalMs, steps)).toEqual(bars);
});

test.each<[string, number | null, readonly AnswerStep[], number | null]>([
  ['the total', 10_000, [model(1000)], 10_000],
  ['the longest step without a total', null, [model(1000), tool(4000)], 4000],
  ['nothing without a time', 10_000, [model(null)], null],
])('the whole width stands for %s', (_, totalMs, steps, fullMs) => {
  expect(barsOf(answer(totalMs, steps)).fullMs).toBe(fullMs);
});

test.each<[string, readonly AnswerStep[], readonly string[]]>([
  ['the longest step, never what is left over', [model(1000), tool(2000)], ['Calendar']],
  ['not one step alone', [model(1000)], []],
  ['not the only one with a time', [model(1000), tool(null)], []],
])('the slowest is %s', (_, steps, names) => {
  expect(barsOf(answer(60_000, steps)).bars.filter(({ isSlowest }) => isSlowest).map(({ name }) => name)).toEqual(names);
});

test('only a tool that did not end well is in trouble', () => {
  expect(barsOf(answer(null, [model(1), tool(1), tool(1, 'failed')])).bars.map(({ trouble }) => trouble)).toEqual([null, null, 'failed']);
});
