import { expect, test } from 'vitest';
import { LINES, MAX_LINE_LENGTH } from '../../src/orb/lines';

const ALL = Object.values(LINES).flat();

test('every line fits beside a Panel, and each occasion has more than one', () => {
  expect(ALL.filter((line) => line.length > MAX_LINE_LENGTH)).toEqual([]);
  expect(Object.values(LINES).every((lines) => lines.length > 1)).toBe(true);
});

test('no line is markup, or calls Darren by a name', () => {
  expect(ALL.filter((line) => /[<>&]|darren|master/i.test(line))).toEqual([]);
});
