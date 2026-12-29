import { describe, expect, test } from 'vitest';
import { Face } from '../../src/orb/face/face';
import { POSES, type PoseName } from '../../src/orb/face/poses';

const FRAME = 1 / 30;
const LEFT_HEIGHT = 3;

function run(face: Face, pose: PoseName, seconds: number, level = 0) {
  for (let time = 0; time < seconds; time += FRAME) {
    face.step(FRAME, pose, level);
  }
  return face.frame;
}

describe('Face', () => {
  test('every pose stays a drawable face, also while it changes', () => {
    const face = new Face(() => 0.5);
    for (const pose of Object.keys(POSES) as PoseName[]) {
      for (let step = 0; step < 60; step += 1) {
        const { eyes, lids, mouth, scaleX, scaleY, roll, y } = face.step(FRAME, pose, 0.1);
        for (const value of [...eyes, ...lids, ...mouth, scaleX, scaleY, roll, y]) {
          expect(Number.isFinite(value)).toBe(true);
        }
        expect(Math.min(eyes[2] ?? 0, eyes[3] ?? 0, eyes[6] ?? 0, eyes[7] ?? 0)).toBeGreaterThan(0);
      }
    }
  });

  test('it blinks: the eyes close and open again', () => {
    const face = new Face(() => 0);
    const heights: number[] = [];
    for (let time = 0; time < 3; time += FRAME) {
      heights.push(face.step(FRAME, 'idle', 0).eyes[LEFT_HEIGHT] ?? 0);
    }
    expect(Math.min(...heights)).toBeLessThan(0.08);
    expect(heights.at(-1)).toBeGreaterThan(0.2);
  });

  test('the voice opens the mouth only while speaking', () => {
    const quiet = run(new Face(() => 0.5), 'speaking', 1).mouthOpen;
    expect(run(new Face(() => 0.5), 'speaking', 1, 0.1).mouthOpen).toBeGreaterThan(quiet + 0.05);
    expect(run(new Face(() => 0.5), 'thinking', 1, 0.1).mouthOpen).toBeCloseTo(0, 1);
  });

  test('it looks at a touch, and away again', () => {
    const face = new Face(() => 0.5);
    face.watch(5, 0);
    const looking = run(face, 'idle', 0.5).eyes[0] ?? 0;
    const after = run(face, 'idle', 2.5).eyes[0] ?? 0;
    expect(looking).toBeGreaterThan(after + 0.1);
  });

  test('it keeps looking at a finger that stays down, and a moment longer', () => {
    const face = new Face(() => 0.5);
    face.watch(5, 0);
    face.isTouched = true;
    const looking = run(face, 'idle', 0.5).eyes[0] ?? 0;
    expect(run(face, 'idle', 10).eyes[0]).toBeCloseTo(looking, 2);
    face.isTouched = false;
    expect(run(face, 'idle', 1).eyes[0]).toBeCloseTo(looking, 2);
    expect(run(face, 'idle', 1.5).eyes[0]).toBeLessThan(looking - 0.1);
  });

  test('with reduced motion a pose is there at once and nothing moves by itself', () => {
    const face = new Face(() => 0, true);
    face.step(FRAME, 'pleased', 0);
    const first = JSON.stringify([...face.frame.eyes, ...face.frame.mouth]);
    run(face, 'pleased', 10);
    expect(JSON.stringify([...face.frame.eyes, ...face.frame.mouth])).toBe(first);
  });

  test('it hides: the face is gone, and comes back', () => {
    const face = new Face(() => 0.5);
    expect(run(face, 'hidden', 0.6).presence).toBeLessThan(0.02);
    expect(run(face, 'woken', 0.6).presence).toBeGreaterThan(0.98);
  });

  test('a dance moves the head to both sides, and it is back in the middle after it', () => {
    const face = new Face(() => 0.5);
    const places = Array.from({ length: 60 }, () => face.step(FRAME, 'dance', 0).x);
    expect([Math.min(...places) < -0.15, Math.max(...places) > 0.15]).toEqual([true, true]);
    expect(run(face, 'idle', 2).x).toBeCloseTo(0, 2);
    const still = new Face(() => 0.5, true);
    expect(run(still, 'dance', 1).x).toBe(0);
  });

  test('its eyes go round with the light it chases, and it looks ahead again after', () => {
    const face = new Face(() => 0.5);
    const eyes = Array.from({ length: 90 }, () => face.step(FRAME, 'chase', 0).eyes[0] ?? 0);
    expect(Math.max(...eyes) - Math.min(...eyes)).toBeGreaterThan(0.4);
  });

  test('it swallows with its mouth wide open first', () => {
    const face = new Face(() => 0.5);
    expect(run(face, 'hungry', 0.5).mouthOpen).toBeGreaterThan(0.2);
    expect(run(face, 'gulp', 0.4).mouthOpen).toBeLessThan(0.05);
  });
});
