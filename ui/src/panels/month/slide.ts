/**
 * Moves the strip of months on the page: it follows a finger, and slides to the
 * month that is in front. Places count months, more to the right. React draws
 * the pages; this never renders for a frame, and asks for frames only while
 * something moves.
 */

import type { Way } from '../../link/month';
import type { FrameScheduler } from '../../orb/Orb';
import { Finger } from '../finger';
import { FrameLoop } from '../loop';

/** How many pages beside the front one the strip has on each side. */
export const PAGES_BESIDE = 2;

/** A finger that pulled the page this far turns it, in pages. */
const TURN_PULL = 0.3;
/** One that lifts at this speed turns it from a shorter pull, in pages a second. */
const FLICK_SPEED = 0.6;
/** The fastest a finger throws a page, in pages a second. */
const MAX_SPEED = 8;
/** How far the page gives way where there is no other one, in pages. */
const END_GIVE = 0.08;
/** How quickly it settles, a second: it is there after about 5 / SPRING. */
const SPRING = 16;
/** Closer than this and slower than this, in pages and pages a second, it stands. */
const REST_DISTANCE = 0.002;
const REST_SPEED = 0.02;

export interface SlideEvents {
  /** A finger turned the page. The new front comes back through `to`; without one the page springs back. */
  readonly onTurn: (way: Way) => void;
  /** The strip stands. */
  readonly onRest: () => void;
}

/** Whether there is a month that way of the front one. */
export type Room = Readonly<Record<Way, boolean>>;

interface Press {
  readonly id: number;
  readonly path: Finger;
  /** Where the strip was, and how far the finger pulled it since, in pages. */
  readonly from: number;
  readonly width: number;
  pulled: number;
}

const wayOf = (pages: number): Way => (pages > 0 ? 'next' : 'previous');

export class PageSlide {
  readonly #track: HTMLElement;
  readonly #events: SlideEvents;
  readonly #loop: FrameLoop;
  /** Reduced motion: it is at its place at once. */
  readonly #isStill: boolean;
  #room: Room = { previous: false, next: false };
  #at: number;
  #goal: number;
  #speed = 0;
  #press: Press | null = null;

  constructor(track: HTMLElement, place: number, events: SlideEvents, frames: FrameScheduler, isStill: boolean) {
    this.#track = track;
    this.#events = events;
    this.#loop = new FrameLoop(frames, (seconds) => this.#step(seconds));
    this.#isStill = isStill;
    this.#at = place;
    this.#goal = place;
    this.#draw();
  }

  /** The month at `place` is in front. A finger on a page that goes loses its hold. */
  to(place: number, room: Room): void {
    this.#room = room;
    if (place !== this.#goal) {
      this.#press = null;
      this.#goal = place;
      // From further away it would pass pages that are not there.
      this.#at = Math.min(place + PAGES_BESIDE, Math.max(place - PAGES_BESIDE, this.#at));
    }
    this.#loop.wake();
  }

  /** A finger lands and holds the strip still. Returns whether it stood already, so the finger may tap a day. */
  press(id: number, x: number, y: number, timeMs: number): boolean {
    // The same finger again: its lift was lost with the element it was on.
    if (this.#press !== null && this.#press.id !== id) {
      return false;
    }
    const isAtRest = Math.abs(this.#at - this.#goal) < REST_DISTANCE;
    this.#press = { id, path: new Finger(x, y, timeMs), from: this.#at, width: Math.max(1, this.#track.offsetWidth), pulled: 0 };
    this.#speed = 0;
    return isAtRest;
  }

  move(id: number, x: number, y: number, timeMs: number): void {
    const press = this.#press;
    if (press?.id !== id) {
      return;
    }
    const moved = press.path.move(x, y, timeMs);
    if (press.path.aim === 'across') {
      press.pulled -= moved.x / press.width;
      const way = Math.min(1, Math.abs(press.pulled));
      const given = this.#room[wayOf(press.pulled)] ? way : END_GIVE * (1 - Math.exp(-way / END_GIVE));
      this.#at = press.from + Math.sign(press.pulled) * given;
      this.#loop.wake();
    }
  }

  /** Returns whether the finger was a tap. */
  lift(id: number, timeMs: number): boolean {
    const press = this.#press;
    if (press?.id !== id) {
      return false;
    }
    this.#press = null;
    if (press.path.aim === 'across') {
      const { pulled } = press;
      const speed = -press.path.speed(timeMs).x / press.width;
      const isFlick = Math.abs(speed) >= FLICK_SPEED;
      const isTurn = isFlick ? Math.sign(speed) === Math.sign(pulled) : Math.abs(pulled) >= TURN_PULL;
      if (isTurn && this.#room[wayOf(pulled)]) {
        this.#speed = Math.min(MAX_SPEED, Math.max(-MAX_SPEED, speed));
        this.#events.onTurn(wayOf(pulled));
      }
    }
    this.#loop.wake();
    return press.path.aim === 'tap';
  }

  /** The browser took the finger away: the page goes back. */
  cancel(id: number): void {
    if (this.#press?.id === id) {
      this.#press = null;
      this.#loop.wake();
    }
  }

  dispose(): void {
    this.#loop.dispose();
  }

  /** Returns whether it still moves by itself. */
  #step(seconds: number): boolean {
    if (this.#press !== null) {
      this.#draw();
      return false;
    }
    const away = this.#at - this.#goal;
    if (this.#isStill || (Math.abs(away) < REST_DISTANCE && Math.abs(this.#speed) < REST_SPEED)) {
      this.#at = this.#goal;
      this.#speed = 0;
      this.#draw();
      this.#events.onRest();
      return false;
    }
    // A critically damped spring, solved for the step, so a long frame changes nothing.
    const pull = this.#speed + SPRING * away;
    const fade = Math.exp(-SPRING * seconds);
    this.#at = this.#goal + (away + pull * seconds) * fade;
    this.#speed = (this.#speed - SPRING * pull * seconds) * fade;
    this.#draw();
    return true;
  }

  #draw(): void {
    this.#track.style.transform = `translateX(${(-this.#at * 100).toFixed(3)}%)`;
  }
}
