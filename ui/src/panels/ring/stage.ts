/**
 * Moves the ring on the page: a finger, a button or a key turns it, and it asks
 * for display frames only while something moves. React draws the days once and
 * hears which one is at the front; it never renders for a frame.
 */

import type { FrameScheduler } from '../../orb/Orb';
import { Finger } from '../finger';
import { Glide } from '../glide';
import { FrameLoop } from '../loop';
import { dayAngle, ringReach, RingTurn } from './turn';

/** How far the ring leans back at speed, in degrees, and at how much per day a second. */
const MAX_LEAN = 3.5;
const LEAN_PER_SPEED = 0.45;
/** How much of itself a day shows when it stands sideways, and at the back. */
const SIDE_OPACITY = 0.25;
const BACK_OPACITY = 0.3;

export interface RingParts {
  /** What turns: the days and the floor are inside it. */
  readonly rig: HTMLElement;
  /** The circle on the floor that turns the other way. */
  readonly floor: HTMLElement;
  /** One card per day, in order. */
  readonly cards: readonly HTMLElement[];
}

export interface RingEvents {
  /** Another day came to the front, perhaps only passing. */
  readonly onFront: (day: number) => void;
  /** The ring stands, with this day at the front. */
  readonly onRest: (day: number) => void;
  /** One throw went round so often that it makes dizzy. */
  readonly onSpin: () => void;
}

export class RingStage {
  readonly #parts: RingParts;
  readonly #events: RingEvents;
  readonly #loop: FrameLoop;
  /** Scrolls the events of the front day. */
  readonly #glide = new Glide();
  readonly #turn: RingTurn;
  readonly #angle: number;
  #front = 0;
  #hasSpun = false;
  #finger: { readonly id: number; readonly path: Finger; readonly day: number | null; readonly dayWidth: number } | null = null;

  constructor(parts: RingParts, events: RingEvents, frames: FrameScheduler, isStill: boolean) {
    this.#parts = parts;
    this.#events = events;
    this.#loop = new FrameLoop(frames, (seconds) => this.#step(seconds));
    this.#turn = new RingTurn(parts.cards.length, isStill);
    this.#angle = dayAngle(parts.cards.length);
    this.#draw();
  }

  /** A finger lands, on the card of `day` or beside them all. One finger at a time. */
  press(id: number, x: number, y: number, timeMs: number, day: number | null): void {
    if (this.#finger !== null) {
      return;
    }
    // A finger that lands on a turning ring only stops it.
    const tapped = this.#turn.isMoving || this.#glide.isMoving ? null : day;
    this.#finger = { id, path: new Finger(x, y, timeMs), day: tapped, dayWidth: this.#dayWidth() };
    this.#turn.grab();
    this.#hasSpun = false;
    this.#glide.grab(this.#frontEvents());
  }

  move(id: number, x: number, y: number, timeMs: number): void {
    if (this.#finger?.id !== id) {
      return;
    }
    const { path, dayWidth } = this.#finger;
    const moved = path.move(x, y, timeMs);
    if (path.aim === 'across') {
      this.#turn.drag(-moved.x / dayWidth);
      this.#loop.wake();
    } else if (path.aim === 'down') {
      this.#glide.by(-moved.y);
    }
  }

  lift(id: number, timeMs: number): void {
    if (this.#finger?.id !== id) {
      return;
    }
    const { path, day, dayWidth } = this.#finger;
    const speed = path.speed(timeMs);
    this.#finger = null;
    this.#turn.release(path.aim === 'across' ? -speed.x / dayWidth : 0);
    if (path.aim === 'down') {
      this.#glide.release(-speed.y);
    } else if (path.aim === 'tap' && day !== null) {
      this.#turn.to(day);
    }
    this.#loop.wake();
  }

  /** The browser took the finger away: the ring goes to the nearest day. */
  cancel(id: number): void {
    if (this.#finger?.id === id) {
      this.#finger = null;
      this.#turn.release(0);
      this.#loop.wake();
    }
  }

  /** Turns to the next day (1) or the one before (-1). */
  by(days: number): void {
    this.#turn.by(days);
    this.#loop.wake();
  }

  /** Scrolls the events of the front day down (1) or up (-1), by most of what shows. */
  scroll(direction: number): void {
    const events = this.#frontEvents();
    this.#glide.grab(events);
    this.#glide.by(direction * (events?.clientHeight ?? 0) * 0.6);
  }

  dispose(): void {
    this.#loop.dispose();
  }

  /** Returns whether anything still moves. */
  #step(seconds: number): boolean {
    const isTurning = this.#turn.step(seconds);
    const isScrolling = this.#glide.step(seconds);
    this.#draw();
    this.#tell(isTurning);
    return isTurning || isScrolling;
  }

  #tell(isTurning: boolean): void {
    const { day } = this.#turn;
    if (day !== this.#front) {
      this.#front = day;
      this.#events.onFront(day);
    }
    if (this.#turn.isDizzying && !this.#hasSpun) {
      this.#hasSpun = true;
      this.#events.onSpin();
    }
    if (!isTurning && this.#finger === null) {
      this.#events.onRest(day);
    }
  }

  #draw(): void {
    const { rig, floor, cards } = this.#parts;
    const { position, speed } = this.#turn;
    const angle = position * this.#angle;
    const lean = Math.min(MAX_LEAN, Math.abs(speed) * LEAN_PER_SPEED);
    rig.style.transform = `rotateX(${-lean.toFixed(2)}deg) rotateY(${(-angle).toFixed(4)}rad)`;
    floor.style.transform = `rotateX(90deg) rotateZ(${(angle * 1.6).toFixed(4)}rad)`;
    cards.forEach((card, day) => {
      const facing = Math.cos(day * this.#angle - angle);
      const isBack = facing < 0.05;
      card.style.opacity = isBack ? `${BACK_OPACITY}` : (SIDE_OPACITY + (1 - SIDE_OPACITY) * facing * facing).toFixed(3);
      if (card.hasAttribute('data-back') !== isBack) {
        card.toggleAttribute('data-back', isBack);
      }
    });
  }

  /** How far a finger moves the front day before the next one is there, in pixels. */
  #dayWidth(): number {
    const { rig, cards } = this.#parts;
    return Math.max(1, rig.offsetWidth * ringReach(cards.length) * this.#angle);
  }

  #frontEvents(): Element | null {
    return this.#parts.cards[this.#turn.day]?.querySelector('.ring-events') ?? null;
  }
}
