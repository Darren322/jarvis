import { describe, expect, test } from 'vitest';
import { Effects, MARK_STRIDE, MAX_MARKS, MAX_SPARKS } from '../../src/orb/effects';
import { CHASE_SECONDS, type PoseName, POSES } from '../../src/orb/face/poses';

const FRAME = 1 / 30;
const MOUTH = { x: 0, y: 0.34 };

/** Effects that hold one pose after the other, as the animator does. */
function running(isStill = false) {
  const effects = new Effects(() => 0.5, isStill);
  let seconds = 0;
  let before: PoseName = 'idle';
  /** Holds `pose` for `time` seconds and returns how many marks each frame had. */
  const hold = (pose: PoseName, time: number) => {
    const counts: number[] = [];
    for (let frame = 0; frame < Math.round(time / FRAME); frame += 1) {
      seconds = pose === before ? seconds + FRAME : FRAME;
      before = pose;
      counts.push(effects.step(FRAME, pose, seconds, MOUTH).markCount);
    }
    return counts;
  };
  return { effects, hold };
}

const isDark = (counts: readonly number[]) => counts.every((count) => count === 0);

describe('Effects', () => {
  test('an Orb with nothing to do has none', () => {
    expect(isDark(running().hold('idle', 10))).toBe(true);
  });

  test.each<[PoseName, number]>([
    ['pleased', 1.6],
    ['gulp', 0.45],
    ['listening', 1],
    ['alarm', 3],
    ['purr', 2],
    ['dance', 2.7],
    ['chase', CHASE_SECONDS],
    ['asleep', 20],
  ])('%s has some, and a second after it nothing is left', (pose, seconds) => {
    const { hold } = running();
    expect(Math.max(...hold(pose, seconds))).toBeGreaterThan(0);
    hold('idle', 1);
    expect(isDark(hold('idle', 1))).toBe(true);
  });

  test('a sneeze flies out of the mouth when it comes, not before', () => {
    const { hold } = running();
    expect(isDark(hold('sneeze', 0.75))).toBe(true);
    expect(Math.max(...hold('wince', 0.25))).toBeGreaterThan(20);
    expect(isDark(running().hold('wince', 0.4))).toBe(true);
  });

  test('a tap makes one ripple where the finger was', () => {
    const { effects, hold } = running();
    effects.tap(0.5, -0.25);
    expect(hold('idle', FRAME)).toEqual([1]);
    expect([...effects.frame.marks.slice(0, 4)]).toEqual([0.5, -0.25, 0.5, -0.25]);
    hold('idle', 1);
    expect(isDark(hold('idle', FRAME))).toBe(true);
  });

  test('never more sparks than its limit, however often it is pleased', () => {
    const { effects, hold } = running();
    // A spark is a mark with no radius; the ripples come on top.
    const sparks = () => Array.from({ length: effects.frame.markCount }, (_, mark) => effects.frame.marks[mark * MARK_STRIDE + 4]).filter((radius) => radius === 0).length;
    let most = 0;
    for (let round = 0; round < 30; round += 1) {
      for (const pose of ['pleased', 'gulp'] as const) {
        hold(pose, FRAME);
        most = Math.max(most, sparks());
      }
    }
    expect(most).toBe(MAX_SPARKS);
    expect(effects.frame.marks).toHaveLength(MAX_MARKS * MARK_STRIDE);
  });

  test('the Zs come one after the other and stay near the Orb', () => {
    const { effects, hold } = running();
    const counts = hold('asleep', 30);
    expect(isDark(counts.slice(0, 60))).toBe(true);
    // Three strokes each, at most two at once.
    expect(new Set(counts)).toEqual(new Set([0, 3, 6]));
    // The small Orb is cut off at 1.67 ring radii.
    for (let frame = 0; frame < 200; frame += 1) {
      hold('asleep', FRAME);
      const { marks, markCount } = effects.frame;
      for (let mark = 0; mark < markCount; mark += 1) {
        const at = mark * MARK_STRIDE;
        const [x = 0, y = 0, , , , , , alpha = 0] = marks.slice(at, at + MARK_STRIDE);
        expect(alpha < 0.2 || Math.hypot(x, y) < 1.6).toBe(true);
      }
    }
  });

  test('with reduced motion there are none in any pose', () => {
    const { effects, hold } = running(true);
    effects.tap(0, 0);
    for (const pose of Object.keys(POSES) as PoseName[]) {
      expect(isDark(hold(pose, 3))).toBe(true);
    }
  });
});
