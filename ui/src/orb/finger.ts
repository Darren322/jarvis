/**
 * What a finger on the Orb means, from the moment it lands until it lifts: a
 * tap, a quick tap in play, or stroking. It is known only when the finger lifts,
 * rests or moves, so stroking is never a question to Jarvis. Places are in
 * pixels and times in milliseconds, all handed in.
 */

/** A finger this far from where it landed strokes, in pixels: about 3 mm, more than one that trembles. */
export const STROKE_FROM = 16;
/** A finger that stays where it landed for this long has tapped, in milliseconds. */
export const REST = 400;
/** A finger that lands sooner than this after a tap is play, in milliseconds. */
export const QUICK_TAP = 600;

type Touch =
  | { readonly kind: 'none' }
  | { readonly kind: 'pressed'; readonly pointer: number; readonly x: number; readonly y: number; readonly landedMs: number }
  | { readonly kind: 'stroking'; readonly pointer: number }
  /** It rested, so it has tapped already. */
  | { readonly kind: 'tapped'; readonly pointer: number };

const NONE: Touch = { kind: 'none' };

export interface FingerEvents {
  /** `isPlay` is true for a tap that comes quickly after another one. */
  readonly onTap: (isPlay: boolean) => void;
  readonly onStroke: (isStroking: boolean) => void;
}

export class OrbFinger {
  readonly #events: FingerEvents;
  #touch: Touch = NONE;
  #tappedMs = Number.NEGATIVE_INFINITY;
  #resting: ReturnType<typeof setTimeout> | undefined;

  constructor(events: FingerEvents) {
    this.#events = events;
  }

  /** A finger lands on the Orb. A new one takes the place of the one before, whose lift may have been missed. */
  press(pointer: number, x: number, y: number, timeMs: number): void {
    this.#go({ kind: 'pressed', pointer, x, y, landedMs: timeMs });
    this.#resting = setTimeout(() => this.#tap(timeMs, timeMs + REST, { kind: 'tapped', pointer }), REST);
  }

  move(pointer: number, x: number, y: number): void {
    const touch = this.#touch;
    if (touch.kind === 'pressed' && touch.pointer === pointer && Math.hypot(x - touch.x, y - touch.y) >= STROKE_FROM) {
      this.#go({ kind: 'stroking', pointer });
    }
  }

  lift(pointer: number, timeMs: number): void {
    const touch = this.#touch;
    if (touch.kind === 'pressed' && touch.pointer === pointer) {
      this.#tap(touch.landedMs, timeMs, NONE);
    } else {
      this.lose(pointer);
    }
  }

  /** The browser took the finger away, or its lift was missed: no tap. */
  lose(pointer: number): void {
    if (this.#touch.kind !== 'none' && this.#touch.pointer === pointer) {
      this.#go(NONE);
    }
  }

  /** Leaves nothing waiting, and tells nobody. */
  dispose(): void {
    clearTimeout(this.#resting);
    this.#touch = NONE;
  }

  #tap(landedMs: number, timeMs: number, next: Touch): void {
    const isPlay = landedMs - this.#tappedMs < QUICK_TAP;
    this.#tappedMs = timeMs;
    this.#go(next);
    this.#events.onTap(isPlay);
  }

  #go(next: Touch): void {
    clearTimeout(this.#resting);
    const wasStroking = this.#touch.kind === 'stroking';
    this.#touch = next;
    const isStroking = next.kind === 'stroking';
    if (isStroking !== wasStroking) {
      this.#events.onStroke(isStroking);
    }
  }
}
