/**
 * One finger on a Panel, from the moment it lands until it lifts: is it a tap,
 * or does it go across or down, and how fast. No DOM: places are in pixels and
 * times in milliseconds, both handed in.
 */

/** A finger that moves less than this is a tap, in pixels. */
const TAP_SLOP = 8;
/** The speed is that of the last moments before the finger lifts, in milliseconds. */
const SPEED_WINDOW_MS = 100;
/** A shorter record than this says nothing about speed, in milliseconds. */
const MIN_RECORD_MS = 8;

/** What the finger does. It is decided once, when it leaves the slop. */
export type FingerAim = 'tap' | 'across' | 'down';

/** What a finger does that has moved this far since it landed, in pixels. */
export function aimOf(x: number, y: number): FingerAim {
  if (Math.hypot(x, y) < TAP_SLOP) {
    return 'tap';
  }
  return Math.abs(x) >= Math.abs(y) ? 'across' : 'down';
}

export class Finger {
  #aim: FingerAim = 'tap';
  #path: (readonly [timeMs: number, x: number, y: number])[];

  constructor(x: number, y: number, timeMs: number) {
    this.#path = [[timeMs, x, y]];
  }

  get aim(): FingerAim {
    return this.#aim;
  }

  /** The finger is now at `x`, `y`. Returns how far it moved since it last counted; 0 while it may still be a tap. */
  move(x: number, y: number, timeMs: number): { readonly x: number; readonly y: number } {
    const [, lastX, lastY] = this.#last;
    const moved = { x: x - lastX, y: y - lastY };
    if (this.#aim === 'tap') {
      this.#aim = aimOf(moved.x, moved.y);
      if (this.#aim === 'tap') {
        return { x: 0, y: 0 };
      }
    }
    this.#path.push([timeMs, x, y]);
    this.#forget(timeMs);
    return moved;
  }

  /** In pixels a second at the moment it lifts; 0 if it had stopped first. */
  speed(timeMs: number): { readonly x: number; readonly y: number } {
    this.#forget(timeMs);
    const [from, fromX, fromY] = this.#path[0] ?? this.#last;
    const [to, toX, toY] = this.#last;
    if (to - from < MIN_RECORD_MS) {
      return { x: 0, y: 0 };
    }
    const seconds = (to - from) / 1000;
    return { x: (toX - fromX) / seconds, y: (toY - fromY) / seconds };
  }

  get #last(): readonly [timeMs: number, x: number, y: number] {
    return this.#path[this.#path.length - 1] ?? [0, 0, 0];
  }

  /** Drops what is older than the window, but never the last place. */
  #forget(nowMs: number): void {
    const recent = this.#path.findIndex(([timeMs]) => nowMs - timeMs <= SPEED_WINDOW_MS);
    this.#path = this.#path.slice(recent === -1 ? -1 : recent);
  }
}
