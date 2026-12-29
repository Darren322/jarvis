import { act } from 'react';

/** jsdom has no `ResizeObserver`. This one calls once, as a browser does when it starts to observe. */
export class FakeResizeObserver implements ResizeObserver {
  readonly #callback: ResizeObserverCallback;

  constructor(callback: ResizeObserverCallback) {
    this.#callback = callback;
  }

  observe(): void {
    queueMicrotask(() => this.#callback([], this));
  }

  unobserve(): void {}
  disconnect(): void {}
}

export interface PointerAt {
  readonly x: number;
  readonly y: number;
  /** Milliseconds; the speed of a finger is worked out from these. */
  readonly timeMs: number;
  readonly pointerId?: number;
}

/** One trusted-looking pointer event at a place and a time. A finger that is down has a button pressed. */
export async function pointer(target: Element, type: string, { x, y, timeMs, pointerId = 1 }: PointerAt): Promise<void> {
  const buttons = type === 'pointerup' || type === 'pointercancel' ? 0 : 1;
  const event = new PointerEvent(type, { bubbles: true, clientX: x, clientY: y, pointerId, buttons });
  Object.defineProperty(event, 'timeStamp', { value: timeMs });
  await act(async () => {
    target.dispatchEvent(event);
  });
}

/** A finger that lands on `target`, moves in steps of 10 ms and lifts at once. */
export async function swipe(target: Element, from: readonly [number, number], to: readonly [number, number], durationMs: number): Promise<void> {
  await pointer(target, 'pointerdown', { x: from[0], y: from[1], timeMs: 1000 });
  for (let passed = 10; passed <= durationMs; passed += 10) {
    const part = passed / durationMs;
    await pointer(target, 'pointermove', {
      x: from[0] + (to[0] - from[0]) * part,
      y: from[1] + (to[1] - from[1]) * part,
      timeMs: 1000 + passed,
    });
  }
  await pointer(target, 'pointerup', { x: to[0], y: to[1], timeMs: 1000 + durationMs });
}
