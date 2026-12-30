import { describe, expect, test } from 'vitest';
import { CORE_RING_RADIUS } from '../../src/orb/gl/backdrop';
import { cssSource } from './cssSource';
import {
  calendarRows,
  CORNER_ORB_INSET,
  CORNER_ORB_SIDE,
  MENU_BOX,
  orbPlacement,
  PANEL_INSETS,
  PANEL_LEFT,
  panelInsets,
  TIMER_STRIP_BOX,
  TIMER_STRIP_INSET,
  WAKE_WORD_BOX,
} from '../../src/panels/layout';

const KIOSK = { width: 800, height: 480 };

test.each([
  { width: 800, height: 480 },
  { width: 1024, height: 768 },
])('with no Panel the Orb fills a %o window', (windowSize) => {
  expect(orbPlacement(windowSize, null)).toEqual({ size: windowSize, position: { left: 0, top: 0 }, round: false });
});

test('with the Dashboard shown the Orb is a 160 px circle 12 px from the top-left corner', () => {
  expect(orbPlacement(KIOSK, 'stats')).toEqual({
    size: { width: 160, height: 160 },
    position: { left: 12, top: 12 },
    round: true,
  });
});

test('the corner Orb sits left of the Panel, so a tap on it never lands on the Panel', () => {
  const { size, position } = orbPlacement(KIOSK, 'stats');
  expect(position.left + size.width).toBeLessThan(PANEL_LEFT);
  expect(PANEL_INSETS.left).toBe(PANEL_LEFT);
  expect(PANEL_LEFT).toBe(CORNER_ORB_INSET + CORNER_ORB_SIDE + 12);
});

/** A box as left, top, right and bottom edges in CSS pixels on the kiosk. */
interface Edges {
  readonly left: number;
  readonly top: number;
  readonly right: number;
  readonly bottom: number;
}

function overlaps(a: Edges, b: Edges): boolean {
  return a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
}

/** The strip's column, as tall as it may grow on the kiosk. */
const STRIP: Edges = {
  left: KIOSK.width - TIMER_STRIP_BOX.right - TIMER_STRIP_BOX.width,
  top: TIMER_STRIP_BOX.top,
  right: KIOSK.width - TIMER_STRIP_BOX.right,
  bottom: KIOSK.height - TIMER_STRIP_INSET,
};

test('the timer strip is a 160 px column 12 px from the top-right corner, mirroring the corner Orb', () => {
  expect(TIMER_STRIP_BOX).toEqual({ top: 12, right: 12, width: 160, maxHeight: 'calc(100vh - 24px)' });
  expect(STRIP).toEqual({ left: 628, top: 12, right: 788, bottom: 468 });
});

test('the timer strip never covers the corner Orb', () => {
  const { size, position } = orbPlacement(KIOSK, 'stats');
  const orb = { left: position.left, top: position.top, right: position.left + size.width, bottom: position.top + size.height };
  expect(overlaps(STRIP, orb)).toBe(false);
});

test.each([
  // [the strip has rows, the Panel's right inset, its size on the kiosk]
  [false, 20, [596, 440]],
  [true, 184, [432, 440]],
])('with timers %s the Panel has right inset %i and is %o px', (hasTimers, right, size) => {
  const insets = panelInsets(hasTimers);
  expect(insets).toEqual({ ...PANEL_INSETS, right });
  expect([KIOSK.width - insets.left - insets.right, KIOSK.height - insets.top - insets.bottom]).toEqual(size);
});

test('beside the strip the Panel keeps the Orb gap on both sides and never meets the strip', () => {
  const insets = panelInsets(true);
  const frame = { left: insets.left, top: insets.top, right: KIOSK.width - insets.right, bottom: KIOSK.height - insets.bottom };
  expect(overlaps(STRIP, frame)).toBe(false);
  expect(STRIP.left - frame.right).toBe(12);
  expect(panelInsets(false)).toBe(PANEL_INSETS);
});

test('on the 800x480 kiosk the Panel is 596 by 440 px and leaves a margin to tap outside it', () => {
  const width = KIOSK.width - PANEL_INSETS.left - PANEL_INSETS.right;
  const height = KIOSK.height - PANEL_INSETS.top - PANEL_INSETS.bottom;
  expect([width, height]).toEqual([596, 440]);
  expect(Math.min(PANEL_INSETS.top, PANEL_INSETS.right, PANEL_INSETS.bottom)).toBeGreaterThan(0);
});

// Eight is the most events a calendar has.
test.each([
  [1, 1],
  [2, 2],
  [3, 3],
  [4, 4],
  [5, 6],
  [6, 6],
  [7, 8],
  [8, 8],
])('%i lines of a calendar are written at the size of %i rows', (lines, rows) => {
  expect(calendarRows(lines)).toBe(rows);
});

test('the menu stands under the corner Orb and left of the Panel, clear of both', () => {
  const { size, position } = orbPlacement(KIOSK, 'stats');
  expect(MENU_BOX).toEqual({ left: 12, top: 184, bottom: 12, width: 160 });
  expect(MENU_BOX.top).toBeGreaterThan(position.top + size.height);
  expect(MENU_BOX.left + MENU_BOX.width).toBeLessThan(PANEL_LEFT);
});

describe('the buttons of the menu', () => {
  const css = cssSource('panels/menu.css');
  const height = Number(/\.menu-button \{[^}]*?height: (\d+)px/.exec(css)?.[1]);
  const gap = Number(/\.menu \{[^}]*?gap: (\d+)px/.exec(css)?.[1]);
  /** How high `rows` rows are: they stand at the bottom of the box. */
  const heightOf = (rows: number) => rows * height + (rows - 1) * gap;

  /** Home and seven Panels, in twos: the two after Activity are on their way. */
  const ROWS = (1 + 7) / 2;

  test('are large enough for a finger, and Home with seven Panels fits the box', () => {
    expect(height).toBeGreaterThanOrEqual(48);
    expect(heightOf(ROWS)).toBeLessThanOrEqual(KIOSK.height - MENU_BOX.bottom - MENU_BOX.top);
  });

  test('are clear of the timer strip and, with no Panel, of the face of the full-size Orb', () => {
    const right = MENU_BOX.left + MENU_BOX.width;
    const middle = { x: KIOSK.width / 2, y: KIOSK.height / 2 };
    const top = KIOSK.height - MENU_BOX.bottom - heightOf(ROWS);
    expect(right).toBeLessThan(STRIP.left);
    expect(Math.hypot(middle.x - right, middle.y - Math.max(top, middle.y))).toBeGreaterThan(KIOSK.height * CORE_RING_RADIUS);
  });
});

describe('the button of the wake word', () => {
  /** How far a button takes a finger beyond its frame: `.menu-button::before` in `menu.css`. */
  const REACH = 5;
  const FINGER = 48;
  const reach: Edges = {
    left: WAKE_WORD_BOX.left,
    top: WAKE_WORD_BOX.top,
    right: WAKE_WORD_BOX.left + WAKE_WORD_BOX.width + REACH,
    bottom: WAKE_WORD_BOX.top + WAKE_WORD_BOX.height + REACH,
  };

  test('is large enough for a finger', () => {
    expect(Math.min(WAKE_WORD_BOX.width, WAKE_WORD_BOX.height)).toBeGreaterThanOrEqual(FINGER);
  });

  test('is clear of the menu, which never stands higher than its box, and of the timer strip', () => {
    const menu = { left: MENU_BOX.left, top: MENU_BOX.top, right: MENU_BOX.left + MENU_BOX.width, bottom: KIOSK.height };
    expect([overlaps(reach, menu), overlaps(reach, STRIP)]).toEqual([false, false]);
  });

  test.each([false, true])('is clear of the Panel, with timers %s', (hasTimers) => {
    const { left, top, right, bottom } = panelInsets(hasTimers);
    expect(overlaps(reach, { left, top, right: KIOSK.width - right, bottom: KIOSK.height - bottom })).toBe(false);
  });

  test.each([null, 'stats'] as const)('is clear of the face of the Orb with the Panel %s', (panel) => {
    const { size, position } = orbPlacement(KIOSK, panel);
    const middle = { x: position.left + size.width / 2, y: position.top + size.height / 2 };
    const face = Math.min(size.width, size.height) * CORE_RING_RADIUS;
    expect(Math.hypot(middle.x - reach.right, middle.y - reach.bottom)).toBeGreaterThan(face);
  });
});
