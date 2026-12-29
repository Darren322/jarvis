import { expect, test } from 'vitest';
import type { BoardCard, BoardCheck } from '../../../src/link/protocol';
import { keepOrder } from '../../../src/panels/board/checks';

/** Checks by number, with a `+` behind the ones that are met: "3 1+ 2+". */
const checks = (text: string): readonly BoardCheck[] =>
  text.split(' ').map((each) => ({ number: Number.parseInt(each, 10), text: `check ${Number.parseInt(each, 10)}`, met: each.endsWith('+') }));
const words = (rows: readonly BoardCheck[]) => rows.map(({ number, met }) => `${number}${met ? '+' : ''}`).join(' ');
const card = (text: string, total: number): BoardCard => ({ id: 'a', area: 'A', title: 't', note: null, goal: null, checks: checks(text), met: 0, total });

test.each([
  // [what happens, rows, what is sent, in all, rows after]
  ['a ticked check keeps its row, though it is sent last', '3 4 1+', '4 1+ 3+', 3, '3+ 4 1+'],
  ['an unticked one too', '3 1+ 2+', '2 3 1+', 3, '3 1+ 2'],
  ['a new check comes last, though it is sent first', '3 1+', '4 3 1+', 3, '3 1+ 4'],
  ['a check that is gone from the file goes', '3 4 1+', '4 1+', 2, '4 1+'],
  ['a ticked check of a long card stays, though it is not sent any more', '1 2 3', '2 3 4', 20, '1+ 2 3 4'],
])('%s', (_, rows, sent, total, expected) => {
  expect(words(keepOrder(checks(rows), card(sent, total)))).toBe(expected);
});
