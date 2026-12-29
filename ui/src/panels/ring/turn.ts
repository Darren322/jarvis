/**
 * How the ring of days turns, as numbers: no DOM, no React and no clock.
 * Positions count days, 0 for the first and more to the right, so 1.5 is
 * halfway between the second day and the third.
 */

/** The ring has at least this many places, so a few days keep the week's spacing. */
const MIN_PLACES = 7;
/** At 1 the edges of two cards beside each other touch. */
const CARD_AIR = 1.05;
/** How many times round in one throw is too much for the Orb. */
export const DIZZY_TURNS = 1.5;

/**
 * The speed at which the ring runs with a number of days to go, in days a
 * second: `COAST * distance + SETTLE * distance / (distance + NEAR)`. It drops
 * all the way to its day, and drops quickly over the last one.
 */
const COAST = 1.25;
const SETTLE = 2.5;
const NEAR = 0.4;
/** How long the ring takes to pick up the speed it should have, in seconds. */
const RESPONSE = 0.06;
/** The fastest throw, in days a second. */
const MAX_SPEED = 20;

/** How far a ring that does not go round gives way past its ends, in days. */
const END_GIVE = 0.35;
/** The push when Darren asks for a day past the end, in days a second. */
const END_NUDGE = 2.5;

/** Closer than this and slower than this, in days and days a second, it stands. */
const REST_DISTANCE = 0.004;
const REST_SPEED = 0.04;
/** The longest step it integrates at once, in seconds. */
const MAX_SUBSTEP = 1 / 120;

/** Whether `days` days go all the way round, the last one beside the first. Fewer are an arc with two ends. */
export function isRound(days: number): boolean {
  return days >= MIN_PLACES;
}

/** The angle from one day to the next, in radians, on a ring of `days` days. */
export function dayAngle(days: number): number {
  return (Math.PI * 2) / Math.max(MIN_PLACES, days);
}

/**
 * How far the cards stand from the middle of a ring of `days` days, in card
 * widths: far enough that no card touches the one beside it, with some air.
 */
export function ringReach(days: number): number {
  return (0.5 / Math.tan(dayAngle(days) / 2)) * CARD_AIR;
}

function runSpeed(distance: number): number {
  const left = Math.abs(distance);
  return Math.sign(distance) * (COAST * left + (SETTLE * left) / (left + NEAR));
}

/** How far a throw runs: the distance at which `runSpeed` is the throw's speed. */
function throwDistance(speed: number): number {
  const v = Math.abs(speed);
  const b = COAST * NEAR + SETTLE - v;
  return (Math.sign(speed) * (Math.sqrt(b * b + 4 * COAST * v * NEAR) - b)) / (2 * COAST);
}

function clamp(value: number, low: number, high: number): number {
  return Math.min(high, Math.max(low, value));
}

function modulo(value: number, count: number): number {
  return ((value % count) + count) % count;
}

/** `value` past `end` gives way less and less, up to `END_GIVE`. */
function give(past: number): number {
  return END_GIVE * (1 - Math.exp(-past / END_GIVE));
}

export class RingTurn {
  readonly #days: number;
  readonly #isStill: boolean;
  /** Whether the last day is beside the first one. */
  readonly #isRound: boolean;
  #at = 0;
  #goal = 0;
  #speed = 0;
  #isHeld = false;
  /** Where the finger took hold, until the ring stands again. */
  #heldAt: number | null = null;

  /** `isStill` is reduced motion: it is at its day at once. */
  constructor(days: number, isStill = false) {
    this.#days = days;
    this.#isStill = isStill;
    this.#isRound = isRound(days);
  }

  /** Where the ring is drawn. */
  get position(): number {
    const last = this.#days - 1;
    if (this.#isRound || (this.#at >= 0 && this.#at <= last)) {
      return this.#at;
    }
    return this.#at < 0 ? -give(-this.#at) : last + give(this.#at - last);
  }

  /** In days a second. */
  get speed(): number {
    return this.#speed;
  }

  /** The day at the front. */
  get day(): number {
    const nearest = Math.round(this.#at);
    return this.#isRound ? modulo(nearest, this.#days) : clamp(nearest, 0, this.#days - 1);
  }

  /** Whether it still moves by itself. */
  get isMoving(): boolean {
    return !this.#isHeld && (Math.abs(this.#goal - this.#at) > REST_DISTANCE || Math.abs(this.#speed) > REST_SPEED);
  }

  /** Whether the throw that is running went round `DIZZY_TURNS` times. */
  get isDizzying(): boolean {
    return this.#isRound && this.#heldAt !== null && Math.abs(this.#at - this.#heldAt) >= DIZZY_TURNS * this.#days;
  }

  /** A finger takes hold: the ring stops under it. */
  grab(): void {
    this.#isHeld = true;
    this.#heldAt = this.#at;
    this.#speed = 0;
  }

  /** The finger moves it by a number of days. */
  drag(days: number): void {
    this.#at += days;
  }

  /** The finger lets go at `speed` days a second: it runs on and heads for a day. */
  release(speed: number): void {
    this.#isHeld = false;
    this.#speed = clamp(speed, -MAX_SPEED, MAX_SPEED);
    const run = throwDistance(this.#speed);
    // Without a throw a flick still turns one day.
    this.#goal = this.#inRange(Math.round(this.#at + (this.#isStill ? clamp(run, -0.5, 0.5) : run)));
  }

  /** Turns a number of days on from the day it heads for. */
  by(days: number): void {
    const asked = Math.round(this.#goal) + days;
    this.#goal = this.#inRange(asked);
    this.#heldAt = null;
    if (this.#goal !== asked) {
      this.#speed += Math.sign(days) * END_NUDGE;
    }
  }

  /** Turns to a day, the short way round. */
  to(day: number): void {
    const away = day - Math.round(this.#goal);
    if (!this.#isRound) {
      this.by(away);
      return;
    }
    const forward = modulo(away, this.#days);
    this.by(forward > this.#days / 2 ? forward - this.#days : forward);
  }

  /** Moves on by `seconds`. Returns whether it still moves. */
  step(seconds: number): boolean {
    if (this.#isHeld) {
      return false;
    }
    if (this.#isStill || !this.isMoving) {
      this.#at = this.#goal;
      this.#speed = 0;
      this.#heldAt = null;
      return false;
    }
    const steps = Math.max(1, Math.ceil(seconds / MAX_SUBSTEP));
    const h = seconds / steps;
    for (let index = 0; index < steps; index += 1) {
      this.#speed += (runSpeed(this.#goal - this.#at) - this.#speed) * (1 - Math.exp(-h / RESPONSE));
      this.#at += this.#speed * h;
    }
    return true;
  }

  #inRange(day: number): number {
    return this.#isRound ? day : clamp(day, 0, this.#days - 1);
  }
}
