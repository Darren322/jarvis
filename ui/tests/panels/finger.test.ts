import { expect, test } from 'vitest';
import { Finger } from '../../src/panels/finger';

test.each([
  // [across, down, what it is]
  [7.9, 0, 'tap'],
  [8, 0, 'across'],
  [0, -7.9, 'tap'],
  [0, -8, 'down'],
  [-30, 29, 'across'],
  [29, -30, 'down'],
])('a finger that moves %f across and %f down is a %s', (x, y, aim) => {
  const finger = new Finger(100, 100, 0);
  finger.move(100 + x, 100 + y, 16);
  expect(finger.aim).toBe(aim);
});

test('what it is stays what it is', () => {
  const finger = new Finger(0, 0, 0);
  finger.move(20, 0, 16);
  expect(finger.move(20, 200, 32)).toEqual({ x: 0, y: 200 });
  expect(finger.aim).toBe('across');
});

test('no movement is lost when it stops being a tap', () => {
  const finger = new Finger(0, 0, 0);
  const moved = [3, 6, 9, 20].map((x, index) => finger.move(x, 0, index * 16).x);
  expect(moved.reduce((sum, x) => sum + x, 0)).toBe(20);
});

test('its speed is that of the last moments, and nothing once it has stopped', () => {
  const finger = new Finger(0, 0, 0);
  // The place of 101 ms before it lifts is too old to count: only the last 100 ms, at 1000 pixels a second.
  finger.move(10, 0, 999);
  finger.move(60, 0, 1000);
  finger.move(160, 0, 1100);
  expect(finger.speed(1100).x).toBeCloseTo(1000, 6);
  expect(finger.speed(1201)).toEqual({ x: 0, y: 0 });
});
