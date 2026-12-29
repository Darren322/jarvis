/**
 * The one place where a Panel asks for display frames: only from `wake` until
 * what it moves stands still, so nothing runs at rest (jarvis-ui D11).
 */

import type { FrameScheduler } from '../orb/Orb';

/** The longest step in one frame, in seconds, so a stall never makes anything jump. */
const MAX_STEP_SECONDS = 0.1;

export class FrameLoop {
  readonly #frames: FrameScheduler;
  /** Moves everything by `seconds` (0 in the first frame) and returns whether it still moves. */
  readonly #step: (seconds: number) => boolean;
  #frame: number | null = null;
  #lastMs: number | null = null;

  constructor(frames: FrameScheduler, step: (seconds: number) => boolean) {
    this.#frames = frames;
    this.#step = step;
  }

  /** Something may move now. Does nothing while the loop already runs. */
  wake(): void {
    this.#frame ??= this.#frames.request(this.#run);
  }

  dispose(): void {
    if (this.#frame !== null) {
      this.#frames.cancel(this.#frame);
      this.#frame = null;
    }
  }

  readonly #run = (timeMs: number): void => {
    const seconds = this.#lastMs === null ? 0 : Math.min(MAX_STEP_SECONDS, Math.max(0, (timeMs - this.#lastMs) / 1000));
    if (this.#step(seconds)) {
      this.#lastMs = timeMs;
      this.#frame = this.#frames.request(this.#run);
    } else {
      this.#lastMs = null;
      this.#frame = null;
    }
  };
}
