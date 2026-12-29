import { expect, test } from 'vitest';

// The source text of every module in the Orb, the link and the Panels, read at build time.
const SOURCES = import.meta.glob(
  ['../../src/orb/**/*.{ts,tsx}', '../../src/link/**/*.{ts,tsx}', '../../src/panels/**/*.{ts,tsx}'],
  {
    query: '?raw',
    import: 'default',
    eager: true,
  },
) as Record<string, string>;

const PANEL_SOURCES = Object.entries(SOURCES).filter(([path]) => path.startsWith('../../src/panels/'));

test('the sources were found', () => {
  expect(Object.keys(SOURCES).length).toBeGreaterThanOrEqual(14);
  expect(PANEL_SOURCES.length).toBeGreaterThanOrEqual(5);
});

test('no fetch and no XMLHttpRequest in the Orb, the link or the Panels', () => {
  for (const [path, text] of Object.entries(SOURCES)) {
    expect([path, /\bfetch\s*\(|XMLHttpRequest/.test(text)]).toEqual([path, false]);
  }
});

test('the only interval is the timer strip clock, one for the whole strip (timers 09)', () => {
  const intervals = Object.entries(SOURCES).flatMap(([path, text]) =>
    [...text.matchAll(/\bsetInterval\s*\(/g)].map(() => path),
  );
  expect(intervals).toEqual(['../../src/panels/Timers.tsx']);
});

test('the only timers are three in the link and one each for a finger on the Orb and on a card, each for one wait (jarvis-ui 21, work-board 04)', () => {
  const timers = Object.entries(SOURCES).flatMap(([path, text]) =>
    [...text.matchAll(/\bsetTimeout\s*\(/g)].map(() => path),
  );
  expect(timers).toEqual([...Array.from({ length: 3 }, () => '../../src/link/link.ts'), '../../src/orb/finger.ts', '../../src/panels/board/carrier.ts']);
});

test('the Panels ask for display frames in one place, the loop that stops when nothing moves (calendar 07, work-board 02)', () => {
  const loops = PANEL_SOURCES.filter(([, text]) => /requestAnimationFrame|frames\.request\s*\(/.test(text)).map(([path]) => path);
  expect(loops).toEqual(['../../src/panels/loop.ts']);
});

test('nothing renders model text as markup: no innerHTML in the Orb, the link or the Panels', () => {
  for (const [path, text] of Object.entries(SOURCES)) {
    expect([path, /dangerouslySetInnerHTML|innerHTML|outerHTML|insertAdjacentHTML/.test(text)]).toEqual([path, false]);
  }
});
