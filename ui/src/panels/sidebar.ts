/**
 * How the menu's sidebar moves (panel-touch 02): it follows a finger, and slides
 * on to an end by itself. Its place is 0 when it is out and 1 when it is in. No
 * DOM and no React: it says where to draw it, and asks for frames only while it
 * moves.
 */

import { Spring } from '../orb/face/spring';
import type { FrameScheduler } from '../orb/Orb';
import { Finger } from './finger';
import { FrameLoop } from './loop';

/** One let go past here goes on in, and one before it out. */
const MIDDLE = 0.5;
/** A finger that lifts at this speed throws it, however far it drew it, in widths a second. */
const FLICK_SPEED = 0.6;
/** The fastest a finger throws it, in widths a second. */
const MAX_SPEED = 8;
/** How quickly it slides, a second: it is there after about 5 / SPRING. */
const SPRING = 16;
/** Closer than this and slower than this, in widths and widths a second, it stands. */
const REST_DISTANCE = 0.002;
const REST_SPEED = 0.02;

export interface SidebarEvents {
  /** Draw it here. */
  readonly onPlace: (place: number) => void;
  /** A finger draws it now. */
  readonly onDraw: () => void;
  /** That finger is gone, and it goes on in or out. */
  readonly onDrop: (isIn: boolean) => void;
}

interface Press {
  readonly id: number;
  readonly path: Finger;
  /** Where the sidebar would be under this finger if it had no ends. */
  at: number;
}

const clamp = (value: number, limit: number) => Math.min(limit, Math.max(-limit, value));
const between = (place: number) => Math.min(1, Math.max(0, place));

export class Sidebar {
  readonly #width: number;
  readonly #events: SidebarEvents;
  readonly #loop: FrameLoop;
  /** Reduced motion: it is at its place at once. */
  readonly #isStill: boolean;
  readonly #spring = new Spring(0, SPRING, 1);
  #press: Press | null = null;

  /** `width` is the sidebar's, in pixels. */
  constructor(width: number, events: SidebarEvents, frames: FrameScheduler, isStill: boolean) {
    this.#width = width;
    this.#events = events;
    this.#loop = new FrameLoop(frames, (seconds) => this.#step(seconds));
    this.#isStill = isStill;
  }

  /** Slides in or out. Under a finger it waits until that lifts. */
  slide(isIn: boolean): void {
    this.#spring.target = isIn ? 1 : 0;
    this.#loop.wake();
  }

  /** A finger lands and holds it still. Another one while that is down does not count. */
  press(id: number, x: number, y: number, timeMs: number): void {
    // The same finger again: its lift was lost.
    this.cancel(id);
    if (this.#press === null) {
      this.#press = { id, path: new Finger(x, y, timeMs), at: between(this.#spring.value) };
      this.#spring.velocity = 0;
    }
  }

  move(id: number, x: number, y: number, timeMs: number): void {
    const press = this.#press;
    if (press?.id !== id) {
      return;
    }
    const wasDrawn = press.path.aim === 'across';
    const moved = press.path.move(x, y, timeMs);
    if (press.path.aim === 'across') {
      press.at += moved.x / this.#width;
      this.#spring.value = between(press.at);
      this.#loop.wake();
      if (!wasDrawn) {
        this.#events.onDraw();
      }
    }
  }

  /** Returns whether the click that follows counts: this finger did not draw the sidebar. */
  lift(id: number, timeMs: number): boolean {
    const press = this.#press;
    if (press?.id !== id) {
      return false;
    }
    if (press.path.aim !== 'across') {
      this.cancel(id);
      return true;
    }
    const speed = press.path.speed(timeMs).x / this.#width;
    this.#spring.velocity = clamp(speed, MAX_SPEED);
    this.#drop(Math.abs(speed) >= FLICK_SPEED ? speed > 0 : this.#spring.value >= MIDDLE);
    return false;
  }

  /** The browser took the finger away: it goes back to where it was. */
  cancel(id: number): void {
    if (this.#press?.id !== id) {
      return;
    }
    if (this.#press.path.aim === 'across') {
      this.#drop(this.#spring.target === 1);
    } else {
      this.#press = null;
      this.#loop.wake();
    }
  }

  dispose(): void {
    this.#loop.dispose();
  }

  #drop(isIn: boolean): void {
    this.#press = null;
    this.slide(isIn);
    this.#events.onDrop(isIn);
  }

  /** Returns whether it still moves by itself. */
  #step(seconds: number): boolean {
    const spring = this.#spring;
    const isHeld = this.#press !== null;
    if (!isHeld) {
      spring.step(seconds);
      const isThere = Math.abs(spring.target - spring.value) < REST_DISTANCE && Math.abs(spring.velocity) < REST_SPEED;
      if (this.#isStill || isThere) {
        spring.snap();
      }
    }
    // A hard throw carries the spring past its end, but not the sidebar.
    this.#events.onPlace(between(spring.value));
    return !isHeld && spring.value !== spring.target;
  }
}
