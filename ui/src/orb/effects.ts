/**
 * The light round the Orb that comes and goes: sparks, ripples, the Zs of its
 * sleep and the bead it chases. The pose and how long it lasts decide what
 * there is, so nothing has to be ended. No drawing and no clock; lengths are in
 * radii of the core ring, from the Orb's middle, and y points down.
 */

import { chaseAngle, type PoseName } from './face/poses';
import type { Rgb } from './look';

/** The most sparks at once. */
export const MAX_SPARKS = 220;
const MAX_RIPPLES = 6;
/** Numbers per mark: from x, y, to x, y; the radius of a circle round that line (0 is the line itself), width, glow, opacity; colour. */
export const MARK_STRIDE = 11;

const GOLD: Rgb = [1, 0.8, 0.45];
const AMBER: Rgb = [1, 0.62, 0.3];
const CYAN: Rgb = [0.25, 0.85, 1];
const PALE: Rgb = [0.55, 0.85, 1];

const TAU = Math.PI * 2;
/** How far a ripple runs. */
const RIPPLE_REACH = 2.1;
const RIPPLE_SECONDS = 0.55;
/** Seconds between two ripples of an alarm, and of a purr. */
const ALARM_EVERY = 1.15;
const PURR_EVERY = 0.8;
/** Seconds between two Zs, how long one lasts, and the strokes of one from -1 to 1. */
const SNORE_EVERY = 2.1;
const SNORE_SECONDS = 3.2;
const Z_STROKES = [[-1, -1, 1, -1], [1, -1, -1, 1], [-1, 1, 1, 1]] as const;
const MAX_ZS = Math.ceil(SNORE_SECONDS / SNORE_EVERY);
/** Seconds between the sparks of a dance. */
const DANCE_EVERY = 0.2;
/** The bead runs over the middle of the band of glyphs. */
const CHASE_RADIUS = 1.4;
const CHASE_BEADS = 8;
/** How fast sparks slow down, per second, and how much of a second of flight their tail shows. */
const DRAG = 1.6;
const TAIL = 0.018;

/** The most marks in one frame. */
export const MAX_MARKS = MAX_SPARKS + MAX_RIPPLES + MAX_ZS * Z_STROKES.length + CHASE_BEADS;

interface Spark {
  x: number;
  y: number;
  speedX: number;
  speedY: number;
  age: number;
  readonly life: number;
  readonly fall: number;
  readonly width: number;
}

interface Ripple {
  readonly x: number;
  readonly y: number;
  readonly from: number;
  readonly to: number;
  readonly color: Rgb;
  readonly alpha: number;
  age: number;
}

/** A burst: where it starts, how many, how fast, and which way (`spread` of a whole turn is every way). */
interface Burst {
  readonly x?: number;
  readonly y?: number;
  readonly count: number;
  readonly speed: number;
  readonly angle?: number;
  readonly spread?: number;
}

/** What one frame draws; reused, so copy what you keep. */
export interface EffectsFrame {
  readonly marks: Float32Array;
  /** How many of `marks` count now. */
  markCount: number;
}

/** Where the mouth is. */
export interface Mouth {
  readonly x: number;
  readonly y: number;
}

/** Whether another `every` seconds were over in the last `dt`; also right at the start. */
function isTime(every: number, seconds: number, dt: number): boolean {
  return seconds <= dt || Math.floor(seconds / every) !== Math.floor((seconds - dt) / every);
}

function mix(from: number, to: number, part: number): number {
  return from + (to - from) * part;
}

export class Effects {
  readonly frame: EffectsFrame = { marks: new Float32Array(MAX_MARKS * MARK_STRIDE), markCount: 0 };
  readonly #random: () => number;
  readonly #isStill: boolean;
  #sparks: Spark[] = [];
  #ripples: Ripple[] = [];
  #pose: PoseName = 'idle';

  /** With `isStill` (reduced motion) there are never any. */
  constructor(random: () => number = Math.random, isStill = false) {
    this.#random = random;
    this.#isStill = isStill;
  }

  /** A finger tapped it at `x`, `y`. */
  tap(x: number, y: number): void {
    this.#ripple({ x, y, from: 0.05, to: 0.4, color: GOLD, alpha: 0.8 });
  }

  /** `seconds` is how long the face has had this `pose`, after this step of `dt`. */
  step(dt: number, pose: PoseName, seconds: number, mouth: Mouth): EffectsFrame {
    this.frame.markCount = 0;
    if (this.#isStill) {
      return this.frame;
    }
    this.#move(dt);
    if (pose !== this.#pose) {
      this.#enter(pose, this.#pose, mouth);
      this.#pose = pose;
    }
    this.#keepOn(pose, seconds, dt);
    this.#drawRipples();
    this.#drawSparks();
    if (pose === 'asleep') {
      this.#drawZs(seconds);
    } else if (pose === 'chase') {
      this.#drawBeads(seconds);
    }
    return this.frame;
  }

  /** What the start of a pose sets off. */
  #enter(pose: PoseName, before: PoseName, { x, y }: Mouth): void {
    switch (pose) {
      case 'pleased':
        this.#burst({ count: 26, speed: 2.3 });
        this.#ripple({ from: 1, to: RIPPLE_REACH, color: GOLD, alpha: 0.7 });
        break;
      case 'gulp':
        this.#burst({ x, y, count: 16, speed: 1.6 });
        this.#ripple({ from: 0.6, to: 1.5, color: GOLD, alpha: 0.7 });
        break;
      case 'listening':
        this.#ripple({ from: 1, to: RIPPLE_REACH, color: CYAN, alpha: 0.6 });
        break;
      case 'wince':
        if (before === 'sneeze') {
          this.#burst({ x, y, count: 30, speed: 3, angle: 0.9, spread: 1.1 });
        }
        break;
      default:
    }
  }

  /** What a pose sets off again and again while it lasts. */
  #keepOn(pose: PoseName, seconds: number, dt: number): void {
    if (pose === 'alarm' && isTime(ALARM_EVERY, seconds, dt)) {
      this.#ripple({ from: 1, to: RIPPLE_REACH, color: AMBER, alpha: 0.7 });
    } else if (pose === 'purr' && isTime(PURR_EVERY, seconds, dt)) {
      this.#ripple({ from: 1, to: 1.5, color: GOLD, alpha: 0.4 });
    } else if (pose === 'dance' && isTime(DANCE_EVERY, seconds, dt)) {
      // Off the ring, somewhere else each time.
      const angle = this.#between(0, TAU);
      this.#burst({ x: Math.cos(angle), y: Math.sin(angle), count: 6, speed: 2, angle, spread: 1.6 });
    }
  }

  #between(least: number, most: number): number {
    return mix(least, most, this.#random());
  }

  #burst({ x = 0, y = 0, count, speed, angle = 0, spread = TAU }: Burst): void {
    for (let index = 0; index < count && this.#sparks.length < MAX_SPARKS; index += 1) {
      const way = angle + this.#between(-spread / 2, spread / 2);
      const pace = speed * this.#between(0.35, 1);
      this.#sparks.push({
        x, y, speedX: Math.cos(way) * pace, speedY: Math.sin(way) * pace,
        age: 0, life: this.#between(0.45, 0.8), fall: 1.6, width: this.#between(0.01, 0.021),
      });
    }
  }

  #ripple({ x = 0, y = 0, from, to, color, alpha }: Omit<Ripple, 'age' | 'x' | 'y'> & Partial<Mouth>): void {
    if (!this.#isStill && this.#ripples.length < MAX_RIPPLES) {
      this.#ripples.push({ x, y, from, to, color, alpha, age: 0 });
    }
  }

  #move(dt: number): void {
    if (this.#sparks.length > 0) {
      const kept = 1 - DRAG * dt;
      for (const spark of this.#sparks) {
        spark.age += dt;
        spark.speedX *= kept;
        spark.speedY = (spark.speedY + spark.fall * dt) * kept;
        spark.x += spark.speedX * dt;
        spark.y += spark.speedY * dt;
      }
      this.#sparks = this.#sparks.filter(({ age, life }) => age < life);
    }
    if (this.#ripples.length > 0) {
      for (const ripple of this.#ripples) {
        ripple.age += dt;
      }
      this.#ripples = this.#ripples.filter(({ age }) => age < RIPPLE_SECONDS);
    }
  }

  #mark(x0: number, y0: number, x1: number, y1: number, radius: number, width: number, glow: number, alpha: number, color: Rgb): void {
    const { marks } = this.frame;
    const at = this.frame.markCount * MARK_STRIDE;
    marks[at] = x0;
    marks[at + 1] = y0;
    marks[at + 2] = x1;
    marks[at + 3] = y1;
    marks[at + 4] = radius;
    marks[at + 5] = width;
    marks[at + 6] = glow;
    marks[at + 7] = alpha;
    marks.set(color, at + 8);
    this.frame.markCount += 1;
  }

  #drawRipples(): void {
    for (const { x, y, from, to, color, alpha, age } of this.#ripples) {
      const part = age / RIPPLE_SECONDS;
      const radius = mix(from, to, 1 - (1 - part) ** 3);
      this.#mark(x, y, x, y, radius, 0.014 * (1 - part * 0.6), 0.035, alpha * (1 - part) ** 1.5, color);
    }
  }

  #drawSparks(): void {
    for (const { x, y, speedX, speedY, age, life, width } of this.#sparks) {
      const part = age / life;
      this.#mark(x, y, x - speedX * TAIL, y - speedY * TAIL, 0, width * (1 - part * 0.5), 0.028, (1 - part) ** 0.8, GOLD);
    }
  }

  /** The Zs rise from beside its head, a new one every `SNORE_EVERY`; the first after it slept for a while. */
  #drawZs(seconds: number): void {
    for (let age = seconds % SNORE_EVERY; age < SNORE_SECONDS && age < seconds - SNORE_EVERY; age += SNORE_EVERY) {
      const part = age / SNORE_SECONDS;
      const half = 0.1 * (0.6 + part * 1.1);
      const x = 0.6 + Math.sin(age * 1.7) * 0.05 + part * 0.14;
      const y = -0.4 - part * 0.95;
      const alpha = Math.sin(Math.PI * Math.min(1, part * 1.1)) * 0.75;
      for (const [x0, y0, x1, y1] of Z_STROKES) {
        this.#mark(x + x0 * half, y + y0 * half, x + x1 * half, y + y1 * half, 0, 0.013, 0.028, Math.max(0, alpha), PALE);
      }
    }
  }

  #drawBeads(seconds: number): void {
    const front = chaseAngle(seconds);
    for (let bead = 0; bead < CHASE_BEADS; bead += 1) {
      const angle = front - bead * 0.08;
      const x = Math.cos(angle) * CHASE_RADIUS;
      const y = Math.sin(angle) * CHASE_RADIUS;
      this.#mark(x, y, x, y, 0, 0.05 - bead * 0.004, 0.07, 0.95 - bead * 0.11, GOLD);
    }
  }
}
