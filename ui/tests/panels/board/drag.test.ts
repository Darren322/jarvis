import { describe, expect, test } from 'vitest';
import type { BoardPlace } from '../../../src/link/protocol';
import { type Drag, dragAfter, type DragEvent, edgePull, IDLE, placeAt, type Zone } from '../../../src/panels/board/drag';

const press: DragEvent = { type: 'press', pointer: 1, card: 'a', x: 100, y: 100 };
const moveBy = (x: number, y: number, over: BoardPlace | null = null, pointer = 1): DragEvent => ({ type: 'move', pointer, x: 100 + x, y: 100 + y, over });
const lift = (pointer = 1): DragEvent => ({ type: 'lift', pointer });
const rest: DragEvent = { type: 'rest' };
const cancel: DragEvent = { type: 'cancel' };
const take: DragEvent = { type: 'take', card: 'a', from: 'doing' };

const after = (...events: DragEvent[]): Drag => events.reduce(dragAfter, IDLE);
const carried = (over: BoardPlace | null, pointer: number | null = 1): Drag => ({ kind: 'carrying', pointer, card: 'a', over });

test.each<[string, DragEvent[], Drag['kind']]>([
  ['7 px sideways may still be a tap', [press, moveBy(7, 0)], 'pressed'],
  ['8 px sideways picks the card up', [press, moveBy(8, 0)], 'carrying'],
  ['8 px to the left too', [press, moveBy(-8, 0)], 'carrying'],
  ['as far across as down picks it up', [press, moveBy(8, 8)], 'carrying'],
  ['down scrolls', [press, moveBy(7, 8)], 'scrolling'],
  ['up scrolls', [press, moveBy(0, -8)], 'scrolling'],
  ['sideways after it began to scroll still scrolls', [press, moveBy(0, 8), moveBy(80, 8)], 'scrolling'],
  ['a rest picks it up', [press, moveBy(2, 5), rest], 'carrying'],
  ['a rest while it scrolls does not', [press, moveBy(0, 8), rest], 'scrolling'],
  ['a rest after it lifted does not', [press, lift(), rest], 'idle'],
  ['a carried card goes down too', [press, rest, moveBy(0, 200)], 'carrying'],
  ['lifting ends a tap', [press, lift()], 'idle'],
  ['lifting ends a scroll', [press, moveBy(0, 9), lift()], 'idle'],
  ['lifting ends a carry', [press, rest, lift()], 'idle'],
  ['a lost finger ends a carry', [press, rest, cancel], 'idle'],
  ['the same finger again means that its lift was missed', [press, rest, press], 'pressed'],
  ['Space of the keys does not let go of what a finger holds', [press, rest, { type: 'put' }], 'carrying'],
])('%s', (_, events, kind) => {
  expect(after(...events).kind).toBe(kind);
});

test('a carried card knows what it is over, and the same place again changes nothing', () => {
  const drag = after(press, moveBy(200, 0, 'doing'));
  expect(drag).toEqual(carried('doing'));
  expect(dragAfter(drag, moveBy(210, 0, 'doing'))).toBe(drag);
  expect(dragAfter(drag, moveBy(300, 300, null))).toEqual(carried(null));
});

test('a second finger is ignored, whatever it does', () => {
  const drag = after(press, rest);
  for (const event of [{ ...press, pointer: 2 } as DragEvent, moveBy(0, 90, 'bin', 2), lift(2)]) {
    expect(dragAfter(drag, event)).toBe(drag);
  }
});

describe('the keys', () => {
  const step = (by: -1 | 1): DragEvent => ({ type: 'step', by });

  test('step through every place and stop at both ends', () => {
    expect(after(take)).toEqual(carried('doing', null));
    expect(after(take, step(1), step(1), step(1))).toEqual(carried('bin', null));
    expect(after(take, step(1), step(1), step(1), step(1))).toEqual(carried('bin', null));
    expect(after(take, step(-1), step(-1))).toEqual(carried('todo', null));
  });

  test('do nothing with a card a finger holds, and a finger takes over from them', () => {
    const drag = after(press, moveBy(200, 0, 'doing'));
    expect([dragAfter(drag, step(1)), dragAfter(drag, take)]).toEqual([drag, drag]);
    expect(after(take, press).kind).toBe('pressed');
  });

  test('let go with Space or Escape', () => {
    expect([after(take, { type: 'put' }), after(take, cancel)]).toEqual([IDLE, IDLE]);
  });
});

describe('the place under a finger', () => {
  const zones: readonly Zone[] = [
    { place: 'todo', left: 0, top: 0, right: 100, bottom: 100 },
    { place: 'doing', left: 110, top: 0, right: 210, bottom: 100 },
    { place: 'done', left: 0, top: 108, right: 100, bottom: 156 },
  ];

  test.each<[string, number, number, BoardPlace | null]>([
    ['inside', 50, 50, 'todo'],
    ['on its edge', 100, 100, 'todo'],
    ['between two, nearer to the first', 104, 50, 'todo'],
    ['between two, nearer to the second', 106, 50, 'doing'],
    ['8 px beside', 218, 50, 'doing'],
    ['9 px beside', 219, 50, null],
    ['between a column and the foot, nearer to the foot', 50, 105, 'done'],
    ['far away', 400, 400, null],
  ])('%s', (_, x, y, place) => {
    expect(placeAt(zones, x, y)).toBe(place);
  });
});

test.each([
  [100, -1],
  [159, -1],
  [160, 0],
  [340, 0],
  [341, 1],
  [400, 1],
  [99, 0],
  [401, 0],
])('a card held at %i of a column from 100 to 400 scrolls it %i', (y, pull) => {
  expect(edgePull(100, 400, y)).toBe(pull);
});
