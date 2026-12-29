import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { OrbFinger, QUICK_TAP, REST, STROKE_FROM } from '../../src/orb/finger';

let finger: OrbFinger;
let heard: string[];

beforeEach(() => {
  vi.useFakeTimers();
  heard = [];
  finger = new OrbFinger({
    onTap: (isPlay) => heard.push(isPlay ? 'play' : 'tap'),
    onStroke: (isStroking) => heard.push(isStroking ? 'stroke' : 'stroke over'),
  });
});

afterEach(() => vi.useRealTimers());

/** A finger that lands at `at` milliseconds and lifts `long` later. */
function tap(at: number, long = 100) {
  finger.press(1, 0, 0, at);
  vi.advanceTimersByTime(long);
  finger.lift(1, at + long);
}

describe('a finger on the Orb', () => {
  test('taps when it lifts, not when it lands', () => {
    finger.press(1, 0, 0, 0);
    expect(heard).toEqual([]);
    finger.lift(1, 80);
    expect(heard).toEqual(['tap']);
  });

  test.each([
    ['trembles just less than its limit', STROKE_FROM - 0.1, ['tap']],
    ['reaches it', STROKE_FROM, ['stroke', 'stroke over']],
  ])('that %s', (_, distance, expected) => {
    finger.press(1, 100, 100, 0);
    finger.move(1, 100 - distance / 2, 100);
    finger.move(1, 100 + distance, 100);
    finger.move(1, 100, 100);
    finger.lift(1, 200);
    expect(heard).toEqual(expected);
  });

  test('that rests has tapped, and lifting it does not tap again', () => {
    finger.press(1, 0, 0, 0);
    vi.advanceTimersByTime(REST - 1);
    expect(heard).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(heard).toEqual(['tap']);
    finger.move(1, 200, 0);
    finger.lift(1, 5_000);
    expect(heard).toEqual(['tap']);
  });

  test('that strokes and rests on it has not tapped', () => {
    finger.press(1, 0, 0, 0);
    finger.move(1, 50, 0);
    vi.advanceTimersByTime(REST * 10);
    expect(heard).toEqual(['stroke']);
  });

  test.each([
    [QUICK_TAP - 1, 'play'],
    [QUICK_TAP, 'tap'],
  ])('that lands %i ms after a tap is a %s', (gap, expected) => {
    tap(1_000);
    tap(1_100 + gap);
    expect(heard).toEqual(['tap', expected]);
  });

  test('that lands soon after a long press is play: the tap counted when the finger had rested', () => {
    tap(0, REST + 100);
    tap(REST + 200);
    expect(heard).toEqual(['tap', 'play']);
  });

  test('a tap right after stroking talks to Jarvis', () => {
    finger.press(1, 0, 0, 0);
    finger.move(1, 80, 0);
    finger.lift(1, 100);
    tap(200);
    expect(heard).toEqual(['stroke', 'stroke over', 'tap']);
  });

  test('that the browser takes away does nothing, and the next one works', () => {
    finger.press(1, 0, 0, 0);
    finger.lose(1);
    vi.advanceTimersByTime(REST);
    finger.lift(1, 100);
    expect(heard).toEqual([]);
    tap(2_000);
    expect(heard).toEqual(['tap']);
  });

  test('a new finger takes the place of one whose lift was missed', () => {
    finger.press(1, 0, 0, 0);
    finger.move(1, 80, 0);
    finger.press(2, 0, 0, 1_000);
    finger.lift(1, 1_050);
    finger.lift(2, 1_100);
    expect(heard).toEqual(['stroke', 'stroke over', 'tap']);
  });

  test('when the Orb goes away nothing is left waiting', () => {
    finger.press(1, 0, 0, 0);
    finger.dispose();
    expect(vi.getTimerCount()).toBe(0);
    expect(heard).toEqual([]);
  });
});
