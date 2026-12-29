/**
 * Scrolls a list by finger: with it while it is down, and on by itself after it
 * lifts. On the Pi a finger arrives as a mouse, which the browser never scrolls with.
 */

/** How fast a scroll runs out, in seconds, and the speed at which it stops, in pixels a second. */
const GLIDE = 0.3;
const REST = 30;

export class Glide {
  #list: Element | null = null;
  /** Where the list should be. A browser may keep whole pixels only. */
  #top = 0;
  #speed = 0;

  /** Whether it still runs on by itself. */
  get isMoving(): boolean {
    return this.#speed !== 0;
  }

  /** Holds `list` still, to scroll it from now on; `null` for none. */
  grab(list: Element | null): void {
    this.#list = list;
    this.#top = list?.scrollTop ?? 0;
    this.#speed = 0;
  }

  /** Scrolls down by `pixels`, up if negative. Returns whether there was room to. */
  by(pixels: number): boolean {
    if (this.#list === null) {
      return false;
    }
    if (!this.#isInPlace(this.#list)) {
      this.#top = this.#list.scrollTop;
    }
    this.#top += pixels;
    this.#list.scrollTop = this.#top;
    return this.#isInPlace(this.#list);
  }

  /** Lets go at `speed`, in pixels a second. */
  release(speed: number): void {
    this.#speed = speed;
  }

  /** Runs on for `seconds`. Returns whether it still moves. */
  step(seconds: number): boolean {
    if (Math.abs(this.#speed) < REST) {
      this.#speed = 0;
      return false;
    }
    const hasRoom = this.by(this.#speed * seconds);
    this.#speed = hasRoom ? this.#speed * Math.exp(-seconds / GLIDE) : 0;
    return true;
  }

  /** False past an end, and after something else scrolled the list. */
  #isInPlace(list: Element): boolean {
    return Math.abs(list.scrollTop - this.#top) < 1;
  }
}
