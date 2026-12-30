import { beforeEach, describe, expect, test } from 'vitest';
import { Sidebar } from '../../src/panels/sidebar';
import { ManualFrames } from '../orb/fakes';

const WIDTH = 200;
/** Far longer than any slide, in frames. */
const LONG = 120;

let frames: ManualFrames;
let sidebar: Sidebar;
/** Every place it was drawn at, and what the finger did. */
let places: number[];
let heard: string[];
let nowMs: number;

function make(isStill = false): void {
  frames = new ManualFrames();
  places = [];
  heard = [];
  nowMs = 1000;
  sidebar = new Sidebar(
    WIDTH,
    {
      onPlace: (place) => places.push(place),
      onDraw: () => heard.push('drawn'),
      onDrop: (isIn) => heard.push(isIn ? 'in' : 'out'),
    },
    frames,
    isStill,
  );
}

beforeEach(() => make());

const place = () => places.at(-1) ?? 0;

/** Runs `count` frames, or fewer if it stands before. */
function run(count = LONG): void {
  for (let index = 0; index < count && frames.pending > 0; index += 1) {
    nowMs += 16;
    frames.tick(nowMs);
  }
}

/** It stands in, with nothing heard. */
function standIn(): void {
  sidebar.slide(true);
  run();
}

/** A finger that lands at `from`, draws to `to` in steps of 10 ms, rests there for `restMs` and lifts. */
function draw(from: number, to: number, durationMs: number, restMs = 0): boolean {
  sidebar.press(1, from, 240, nowMs);
  const landedMs = nowMs;
  for (let passed = 10; passed <= durationMs; passed += 10) {
    sidebar.move(1, from + ((to - from) * passed) / durationMs, 240, landedMs + passed);
  }
  nowMs = landedMs + durationMs + restMs;
  return sidebar.lift(1, nowMs);
}

test('it slides in and out, stands there, and then asks for no frames', () => {
  sidebar.slide(true);
  run();
  expect([place(), frames.pending]).toEqual([1, 0]);
  sidebar.slide(false);
  run();
  expect([place(), frames.pending]).toEqual([0, 0]);
  expect(heard).toEqual([]);
});

test('with less motion it is there in one frame', () => {
  make(true);
  sidebar.slide(true);
  run(1);
  expect([places, frames.pending]).toEqual([[1], 0]);
});

describe('a finger that draws it', () => {
  test('has it under the finger, never past an end', () => {
    sidebar.press(1, 5, 240, nowMs);
    for (const [x, at] of [[55, 0.25], [155, 0.75], [105, 0.5], [900, 1], [105, 0.5], [-90, 0]] as const) {
      nowMs += 200;
      sidebar.move(1, x, 240, nowMs);
      run(1);
      expect(place()).toBeCloseTo(at, 6);
    }
    expect(heard).toEqual(['drawn']);
  });

  test.each([
    // [from, to, how long it takes, the rest before it lifts, where it goes]
    ['past the middle', 5, 106, 300, 200, 'in'],
    ['not to the middle', 5, 104, 300, 200, 'out'],
    ['a little, but quickly', 5, 45, 60, 0, 'in'],
    ['a little, at just the speed of a throw', 5, 45, 330, 0, 'in'],
    ['a little, at just less', 5, 45, 340, 0, 'out'],
  ])('%s: it goes on to that end', (_, from, to, durationMs, restMs, end) => {
    draw(from, to, durationMs, restMs);
    run();
    expect([heard, place()]).toEqual([['drawn', end], end === 'in' ? 1 : 0]);
  });

  test.each([
    ['past the middle', -101, 300, 200, 'out'],
    ['not to the middle', -99, 300, 200, 'in'],
    ['a little, but quickly', -40, 60, 0, 'out'],
  ])('and back, %s: it goes on to that end', (_, way, durationMs, restMs, end) => {
    standIn();
    draw(300, 300 + way, durationMs, restMs);
    run();
    expect([heard, place()]).toEqual([['drawn', end], end === 'in' ? 1 : 0]);
  });

  test('the way it was thrown counts, not how far it was drawn', () => {
    sidebar.press(1, 5, 240, nowMs);
    sidebar.move(1, 185, 240, nowMs + 300);
    sidebar.move(1, 180, 240, nowMs + 500);
    sidebar.move(1, 140, 240, nowMs + 540);
    sidebar.lift(1, nowMs + 540);
    expect(heard).toEqual(['drawn', 'out']);
  });

  test('a hard throw never draws it past its place', () => {
    draw(5, 165, 20);
    run();
    expect([Math.max(...places), place()]).toEqual([1, 1]);
  });
});

describe('a finger that does not draw it', () => {
  test.each([
    ['a tap', 0, 0, true],
    ['one that goes down', 0, 60, true],
    ['one that goes across', 60, 0, false],
  ])('%s: whether its click counts', (_, x, y, counts) => {
    sidebar.press(1, 5, 240, nowMs);
    sidebar.move(1, 5 + x, 240 + y, nowMs + 500);
    expect(sidebar.lift(1, nowMs + 500)).toBe(counts);
  });

  test('holds it still where it is, and lets it go on', () => {
    sidebar.slide(true);
    run(5);
    const held = place();
    sidebar.press(1, 90, 240, nowMs);
    run();
    expect(place()).toBe(held);
    sidebar.lift(1, nowMs);
    run();
    expect([place(), heard]).toEqual([1, []]);
  });
});

test('only one finger counts', () => {
  sidebar.press(1, 5, 240, nowMs);
  sidebar.press(2, 5, 240, nowMs);
  sidebar.move(2, 150, 240, nowMs + 300);
  expect(sidebar.lift(2, nowMs + 300)).toBe(false);
  expect(heard).toEqual([]);
  sidebar.move(1, 150, 240, nowMs + 300);
  sidebar.lift(1, nowMs + 600);
  expect(heard).toEqual(['drawn', 'in']);
});

test.each([
  ['closed', false, 'out'],
  ['open', true, 'in'],
])('a finger that is taken away while it draws the %s one leaves it as it was', (_, isIn, end) => {
  sidebar.slide(isIn);
  run();
  sidebar.press(1, 200, 240, nowMs);
  sidebar.move(1, isIn ? 60 : 340, 240, nowMs + 300);
  sidebar.cancel(1);
  run();
  expect([heard, place()]).toEqual([['drawn', end], isIn ? 1 : 0]);
});

test('a finger whose lift was lost while it drew is over when the next one lands', () => {
  sidebar.press(1, 5, 240, nowMs);
  sidebar.move(1, 60, 240, nowMs + 300);
  sidebar.press(1, 5, 240, nowMs + 900);
  expect(heard).toEqual(['drawn', 'out']);
});

test('gone, it leaves no frame behind', () => {
  sidebar.slide(true);
  sidebar.dispose();
  expect(frames.pending).toBe(0);
});
