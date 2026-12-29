import { describe, expect, test } from 'vitest';
import { dayAngle, isRound, ringReach, RingTurn } from '../../../src/panels/ring/turn';

const FRAME = 1 / 60;

/** Runs until it stands; returns every position and speed on the way. Fails if it never does. */
function run(turn: RingTurn) {
  const positions: number[] = [];
  const speeds: number[] = [];
  for (let frame = 0; frame < 600; frame += 1) {
    const isMoving = turn.step(FRAME);
    positions.push(turn.position);
    speeds.push(Math.abs(turn.speed));
    if (!isMoving) {
      return { positions, speeds };
    }
  }
  throw new Error('it never stood still');
}

/** A finger that drags `days` and lets go at `speed` days a second. */
function thrown(count: number, days: number, speed: number, isStill = false): RingTurn {
  const turn = new RingTurn(count, isStill);
  turn.grab();
  turn.drag(days);
  turn.release(speed);
  return turn;
}

describe('the ring', () => {
  test.each([
    // [days, degrees from one to the next, goes round]
    [1, 360 / 7, false],
    [2, 360 / 7, false],
    [6, 360 / 7, false],
    [7, 360 / 7, true],
    [8, 45, true],
  ])('%i days stand %f degrees apart', (days, degrees, round) => {
    expect((dayAngle(days) * 180) / Math.PI).toBeCloseTo(degrees, 9);
    expect(isRound(days)).toBe(round);
  });

  test.each([1, 2, 6, 7, 8])('no card of %i days touches the next one', (days) => {
    // The edge of a card of width 1, seen from above, against the line halfway to the next card.
    const half = dayAngle(days) / 2;
    expect(ringReach(days) * Math.tan(half)).toBeGreaterThan(0.5);
  });
});

describe('a finger', () => {
  test('moves it, and it does not run while the finger is down', () => {
    const turn = new RingTurn(7);
    turn.grab();
    turn.drag(0.3);
    expect(turn.step(FRAME)).toBe(false);
    expect(turn.position).toBeCloseTo(0.3, 9);
  });

  test.each([
    // [dragged, rests at]
    [0.49, 0],
    [0.51, 1],
    [-0.51, 6],
    [2.2, 2],
  ])('let go without speed after %f days, it goes to the nearest day', (dragged, day) => {
    const turn = thrown(7, dragged, 0);
    run(turn);
    expect(turn.day).toBe(day);
    expect(Number.isInteger(turn.position)).toBe(true);
  });

  test('a throw runs on, only gets slower, and stops at a day', () => {
    const turn = thrown(7, 0.5, 12);
    const { positions, speeds } = run(turn);
    expect(turn.position).toBeGreaterThan(5);
    expect(Number.isInteger(turn.position)).toBe(true);
    expect(Math.max(...speeds)).toBeLessThanOrEqual(12);
    speeds.forEach((speed, frame) => expect(speed).toBeLessThan((speeds[frame - 1] ?? 12) + 0.01));
    // About two seconds: long enough to enjoy, short enough to use.
    expect(positions.length * FRAME).toBeLessThan(2.5);
  });

  test('stops a running ring where it is', () => {
    const turn = thrown(7, 0, 12);
    turn.step(FRAME);
    turn.step(FRAME);
    const { position } = turn;
    turn.grab();
    turn.step(FRAME);
    expect(turn.position).toBe(position);
  });
});

describe('an arc', () => {
  test('gives way past its ends, less and less, and comes back', () => {
    const turn = new RingTurn(3);
    turn.grab();
    turn.drag(-0.2);
    const near = turn.position;
    turn.drag(-5);
    expect(near).toBeLessThan(-0.1);
    expect(turn.position).toBeGreaterThan(-0.4);
    expect(turn.day).toBe(0);
    turn.release(0);
    run(turn);
    expect(turn.position).toBe(0);
  });

  test.each([
    [2, 20, 1],
    [6, 20, 5],
    [6, -20, 0],
    [1, 20, 0],
  ])('of %i days, thrown at %i days a second, stops at its end', (days, speed, day) => {
    const turn = thrown(days, 0, speed);
    const { positions } = run(turn);
    expect(turn.position).toBe(day);
    expect(Math.max(...positions)).toBeLessThan(days - 1 + 0.4);
    expect(Math.min(...positions)).toBeGreaterThan(-0.4);
  });
});

describe('a button, a key or a tap', () => {
  test('turns on from the day it already heads for', () => {
    const turn = new RingTurn(7);
    turn.by(1);
    turn.step(FRAME);
    turn.by(1);
    run(turn);
    expect(turn.position).toBe(2);
  });

  test('goes round where there is no end, and stops where there is', () => {
    const round = new RingTurn(7);
    round.by(-1);
    run(round);
    expect(round.day).toBe(6);
    const arc = new RingTurn(6);
    arc.by(-1);
    run(arc);
    expect(arc.position).toBe(0);
  });

  test.each([
    // [days, to, position it ends at]
    [7, 3, 3],
    [7, 4, -3],
    [8, 4, 4],
    [8, 5, -3],
    [6, 5, 5],
  ])('of %i days, day %i is reached the short way', (days, day, position) => {
    const turn = new RingTurn(days);
    turn.to(day);
    run(turn);
    expect(turn.position).toBe(position);
  });
});

describe('dizzy', () => {
  /** Whether it was too much at any moment. */
  function isTooMuch(turn: RingTurn): boolean {
    let isTooMuch = false;
    do {
      isTooMuch ||= turn.isDizzying;
    } while (turn.step(FRAME));
    return isTooMuch;
  }

  test.each([
    // One and a half times round is 10.5 of 7 days, so a throw of 11 days counts and one of 10 does not.
    [7, 10, false],
    [7, 11, true],
    // 12 of 8 days.
    [8, 11, false],
    [8, 12, true],
  ])('on a ring of %i days, thrown %i days on: %s', (days, far, tooMuch) => {
    const turn = new RingTurn(days);
    turn.grab();
    turn.drag(far - 0.2);
    turn.release(0);
    expect(isTooMuch(turn)).toBe(tooMuch);
    expect(turn.position).toBe(far);
  });

  test('a hard throw is enough, a day at a time never is', () => {
    expect(isTooMuch(thrown(7, 1, 16))).toBe(true);
    const turn = new RingTurn(7);
    for (let press = 0; press < 20; press += 1) {
      turn.by(1);
    }
    expect(isTooMuch(turn)).toBe(false);
    expect(turn.position).toBe(20);
  });
});

describe('with reduced motion', () => {
  test.each([
    [0.2, 3, 1],
    [0.2, 20, 1],
    [-0.2, -20, -1],
    [2.1, 0, 2],
  ])('dragged %f days and let go at %f, it is at its day at once', (dragged, speed, day) => {
    const turn = thrown(7, dragged, speed, true);
    expect(turn.step(0)).toBe(false);
    expect(turn.position).toBe(day);
  });
});
