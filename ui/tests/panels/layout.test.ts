import { describe, expect, test } from 'vitest';
import { CORE_RING_RADIUS } from '../../src/orb/gl/backdrop';
import { cssSource } from './cssSource';
import {
  calendarRows,
  CORNER_ORB_INSET,
  CORNER_ORB_SIDE,
  INTERNET_SIGN_BOX,
  orbPlacement,
  PANEL_INSETS,
  PANEL_LEFT,
  panelInsets,
  SIDEBAR_EDGE,
  SIDEBAR_HANDLE,
  SIDEBAR_TOP,
  SIDEBAR_WIDTH,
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

/** What a finger needs, in pixels. */
const FINGER = 48;

/** How far a button takes a finger beyond its frame: `.menu-button::before` in `menu.css`. */
const REACH = 5;
const WAKE_WORD: Edges = {
  left: WAKE_WORD_BOX.left,
  top: WAKE_WORD_BOX.top,
  right: WAKE_WORD_BOX.left + WAKE_WORD_BOX.width + REACH,
  bottom: WAKE_WORD_BOX.top + WAKE_WORD_BOX.height + REACH,
};

/** How far the middle of the Orb's face is from the nearest point of `box`, over the face's radius: more than 1 is clear of it. */
function faceDistance(box: Edges, panel: 'stats' | null): number {
  const { size, position } = orbPlacement(KIOSK, panel);
  const middle = { x: position.left + size.width / 2, y: position.top + size.height / 2 };
  const near = { x: Math.min(box.right, Math.max(box.left, middle.x)), y: Math.min(box.bottom, Math.max(box.top, middle.y)) };
  return Math.hypot(middle.x - near.x, middle.y - near.y) / (Math.min(size.width, size.height) * CORE_RING_RADIUS);
}

describe("the menu's sidebar", () => {
  const HANDLE: Edges = {
    left: 0,
    top: (KIOSK.height - SIDEBAR_HANDLE.height) / 2,
    right: SIDEBAR_HANDLE.width,
    bottom: (KIOSK.height + SIDEBAR_HANDLE.height) / 2,
  };
  const EDGE: Edges = { left: 0, top: 0, right: SIDEBAR_EDGE, bottom: KIOSK.height };

  test('has a handle that is large enough for a finger, and clear of the wake word, of the Panel and of the face', () => {
    expect(Math.min(SIDEBAR_HANDLE.width, SIDEBAR_HANDLE.height)).toBeGreaterThanOrEqual(FINGER);
    expect(overlaps(HANDLE, WAKE_WORD)).toBe(false);
    expect(HANDLE.right).toBeLessThan(PANEL_LEFT);
    expect(Math.min(faceDistance(HANDLE, null), faceDistance(HANDLE, 'stats'))).toBeGreaterThan(1);
  });

  test('is drawn from an edge that is clear of the Panel and of the face', () => {
    expect(EDGE.right).toBeLessThan(PANEL_LEFT);
    expect(Math.min(faceDistance(EDGE, null), faceDistance(EDGE, 'stats'))).toBeGreaterThan(1);
  });

  test('covers the corner Orb and leaves the Panel in sight', () => {
    expect(SIDEBAR_WIDTH).toBeGreaterThanOrEqual(CORNER_ORB_INSET + CORNER_ORB_SIDE);
    expect(SIDEBAR_WIDTH).toBeLessThan(PANEL_LEFT);
  });

  test('has its entries under the wake word, nine of them, each at least 44 px high (sessions 02)', () => {
    const height = Number(/\.menu-entry \{[^}]*?height: (\d+)px/.exec(cssSource('panels/menu.css'))?.[1]);
    expect(SIDEBAR_TOP).toBeGreaterThanOrEqual(WAKE_WORD.bottom);
    expect(height).toBeGreaterThanOrEqual(44);
    expect(9 * height).toBeLessThanOrEqual(KIOSK.height - SIDEBAR_TOP);
  });
});

describe('the sign for no internet', () => {
  const SIGN: Edges = {
    left: INTERNET_SIGN_BOX.left,
    top: KIOSK.height - INTERNET_SIGN_BOX.bottom - INTERNET_SIGN_BOX.height,
    right: INTERNET_SIGN_BOX.left + INTERNET_SIGN_BOX.width,
    bottom: KIOSK.height - INTERNET_SIGN_BOX.bottom,
  };

  test('is clear of the wake word, the handle of the menu and the timers', () => {
    const middle = KIOSK.height / 2;
    const handle = { left: 0, top: middle - SIDEBAR_HANDLE.height / 2, right: SIDEBAR_HANDLE.width, bottom: middle + SIDEBAR_HANDLE.height / 2 };
    expect([WAKE_WORD, handle, STRIP].map((box) => overlaps(SIGN, box))).toEqual([false, false, false]);
  });

  test.each([false, true])('is clear of the Panel, with timers %s', (hasTimers) => {
    const { left, top, right, bottom } = panelInsets(hasTimers);
    expect(overlaps(SIGN, { left, top, right: KIOSK.width - right, bottom: KIOSK.height - bottom })).toBe(false);
  });

  test('is clear of the corner Orb with its line, and of the face and the line of the full-size one', () => {
    const { size, position } = orbPlacement(KIOSK, 'stats');
    // `Line.tsx`: 12 px below the small Orb, and from 184 px on under the large one.
    expect(SIGN.top).toBeGreaterThanOrEqual(position.top + size.height + 12);
    expect(SIGN.right).toBeLessThanOrEqual(184);
    expect(faceDistance(SIGN, null)).toBeGreaterThan(1);
  });
});

describe('the button of the wake word', () => {
  test('is large enough for a finger', () => {
    expect(Math.min(WAKE_WORD_BOX.width, WAKE_WORD_BOX.height)).toBeGreaterThanOrEqual(FINGER);
  });

  test('is clear of the timer strip', () => {
    expect(overlaps(WAKE_WORD, STRIP)).toBe(false);
  });

  test.each([false, true])('is clear of the Panel, with timers %s', (hasTimers) => {
    const { left, top, right, bottom } = panelInsets(hasTimers);
    expect(overlaps(WAKE_WORD, { left, top, right: KIOSK.width - right, bottom: KIOSK.height - bottom })).toBe(false);
  });

  test.each([null, 'stats'] as const)('is clear of the face of the Orb with the Panel %s', (panel) => {
    expect(faceDistance(WAKE_WORD, panel)).toBeGreaterThan(1);
  });
});
