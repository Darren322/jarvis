/**
 * What the Orb feels, and says. One rule decides, first match wins: a short
 * reaction, what Jarvis is doing, a card or a finger near it, a timer that ended,
 * then its idle life. No drawing, no browser clock: time, hour and chance are
 * handed in, so tests decide them.
 *
 * It says something only while Jarvis is idle, and what Jarvis does next ends it.
 */

import { type LineKind, LINES } from '../lines';
import type { View } from '../look';
import type { Moment } from '../moment';
import { CHASE_SECONDS, type PoseName } from './poses';

/** Idle for this long by day, in seconds, and it is bored. */
export const BORED_AFTER = 240;
/** Idle for this long at night, in seconds, and it sleeps. */
export const ASLEEP_AFTER = 60;
/** Night, on the clock of the Pi: from the first hour until the second. */
const NIGHT_FROM = 22;
const NIGHT_UNTIL = 7;
/** Seconds between two small surprises: at least the first, at most the second. */
export const SURPRISE_WAIT = [60, 120] as const;
/** How long a line stays, in seconds. */
export const LINE_SECONDS = 4;
/** At least this many surprises say nothing between two that do. */
export const QUIET_SURPRISES = 2;
/** Pokes further apart than this, in seconds, start again from the first. */
const POKE_MEMORY = 1.5;

/** Poses one after the other. A line comes when its pose begins. */
type Play = readonly (readonly [pose: PoseName, seconds: number, says?: LineKind])[];

const SURPRISES: readonly Play[] = [
  [['wink', 0.75]],
  [['sneeze', 0.75], ['wince', 0.25, 'sneezed'], ['woken', 0.5]],
  [['purr', 1.4]],
  [['puzzled', 1.8]],
  [['proud', 1.6]],
];
/** These are nothing without movement. */
const TRICKS: readonly Play[] = [
  [['proud', 0.3], ['dance', 2.7], ['pleased', 1.4, 'danced']],
  [['chase', CHASE_SECONDS], ['dizzy', 2.2, 'chased'], ['wince', 0.35]],
];
const DIZZY: Play = [['dizzy', 2.4], ['wince', 0.35]];
const SPUN: Play = [['dizzy', 2.4, 'spun'], ['wince', 0.35]];
/**
 * What the first, second, ... quick tap in a row gets; after the last it starts
 * again. None says anything: the tap before them made Jarvis listen.
 */
const POKES: readonly Play[] = [
  [['giggle', 1.2]],
  [['giggle', 1.2]],
  [['annoyed', 1.7]],
  DIZZY,
  [['wince', 0.2], ['hidden', 1.9], ['peek', 0.9], ['woken', 0.7]],
];
const CONNECTED: Play = [['woken', 0.95]];
/** The line waits: the touch that woke it may be a tap, and then Jarvis listens. */
const WOKEN: Play = [['woken', 0.95], ['idle', 0.1, 'woken']];
const ANSWERED: Play = [['pleased', 1.6]];
const STROKED: Play = [['purr', 1.1]];
const REACTIONS: Readonly<Record<Exclude<Moment, 'held' | 'near' | 'let-go'>, Play>> = {
  // Its line waits too: Jarvis may still refuse.
  done: [['gulp', 0.45], ['proud', 1.3, 'done']],
  binned: [['wince', 0.4], ['sulk', 3, 'binned'], ['peek', 0.95], ['sulk', 2.6], ['peek', 0.8], ['sulk', 1.6]],
  unbinned: [['purr', 0.7], ['pleased', 1.2, 'unbinned']],
  refused: [['puzzled', 2]],
};

export interface MoodInput {
  readonly view: View;
  /** Seconds since the Orb started. */
  readonly now: number;
  /** Hour of the day, 0 to 23. */
  readonly hour: number;
  /** Whether a timer ended and nobody has tapped it away. */
  readonly isAlarmed: boolean;
}

export function isNight(hour: number): boolean {
  return hour >= NIGHT_FROM || hour < NIGHT_UNTIL;
}

export class Mood {
  readonly #random: () => number;
  readonly #surprises: readonly Play[];
  #play: Play = [];
  #playStarted = 0;
  /** How many steps of the play have begun, and whether it keeps its lines to itself. */
  #begun = 0;
  #isQuiet = false;
  #line: string | null = null;
  #lineUntil = 0;
  readonly #lastLine = new Map<LineKind, number>();
  #quietSurprises = 0;
  #card: 'held' | 'near' | null = null;
  #isStroked = false;
  #view: View = 'offline';
  #activeAt = 0;
  #surpriseAt = 0;
  #lastSurprise = -1;
  #pokes = 0;
  #pokedAt = Number.NEGATIVE_INFINITY;
  #base: 'idle' | 'bored' | 'asleep' = 'idle';

  /** `random` gives 0 up to 1, as `Math.random` does. `isStill` (reduced motion) leaves out the tricks. */
  constructor(random: () => number = Math.random, isStill = false) {
    this.#random = random;
    this.#surprises = isStill ? SURPRISES : [...SURPRISES, ...TRICKS];
  }

  /** What it says now, as of the last `pose`, or `null`. */
  get line(): string | null {
    return this.#line;
  }

  /** The work board did something with a card. */
  feel(moment: Moment, now: number): void {
    this.#wake(now);
    switch (moment) {
      case 'held':
      case 'near':
        this.#card = moment;
        this.#play = [];
        break;
      case 'let-go':
        this.#card = null;
        break;
      default:
        this.#line = null;
        if (this.#view === 'idle') {
          this.#start(REACTIONS[moment], now);
        }
    }
  }

  /** Whether a finger strokes it now; may be told again and again. */
  stroke(isStroked: boolean, now: number): void {
    if (isStroked === this.#isStroked) {
      return;
    }
    this.#isStroked = isStroked;
    this.#wake(now);
    if (this.#view !== 'idle') {
      return;
    }
    if (isStroked) {
      this.#start([], now);
      // One stroke after the other leaves time to read what it says.
      if (this.#line === null) {
        this.#say('stroked', now);
      }
    } else {
      this.#start(STROKED, now);
    }
  }

  /** A quick tap: it laughs, then it has had enough, then its head spins, then it hides. */
  poke(now: number): void {
    this.#pokes = now - this.#pokedAt < POKE_MEMORY ? this.#pokes + 1 : 0;
    this.#pokedAt = now;
    this.#wake(now);
    this.#start(POKES[this.#pokes % POKES.length] ?? [], now);
  }

  /** It watched something go round too often. */
  spin(now: number): void {
    this.#wake(now);
    this.#start(SPUN, now);
  }

  /** Anyone touching the screen keeps it awake. */
  notice(now: number): void {
    if (this.#base === 'asleep') {
      this.#start(WOKEN, now);
    }
    this.#wake(now);
  }

  pose({ view, now, hour, isAlarmed }: MoodInput): PoseName {
    if (view !== this.#view) {
      this.#changeView(view, now);
    }
    if (now >= this.#lineUntil) {
      this.#line = null;
    }
    const reaction = this.#reaction(now);
    if (reaction !== null) {
      return reaction;
    }
    if (view === 'offline') {
      return 'asleep';
    }
    if (view !== 'idle') {
      return view;
    }
    if (this.#card !== null || this.#isStroked || isAlarmed) {
      this.#wake(now);
      if (this.#card === 'near') {
        return 'hungry';
      }
      if (this.#isStroked) {
        return 'purr';
      }
      return isAlarmed ? 'alarm' : 'idle';
    }
    const night = isNight(hour);
    const quiet = now - this.#activeAt;
    this.#base = night ? (quiet >= ASLEEP_AFTER ? 'asleep' : 'idle') : quiet >= BORED_AFTER ? 'bored' : 'idle';
    if (!night && now >= this.#surpriseAt) {
      this.#surprise(now);
      return this.#reaction(now) ?? this.#base;
    }
    return this.#base;
  }

  #changeView(view: View, now: number): void {
    const before = this.#view;
    this.#view = view;
    if (view === 'idle' && before === 'speaking') {
      this.#start(ANSWERED, now);
    } else if (view === 'idle' && before === 'offline') {
      this.#start(CONNECTED, now);
    } else if (view !== 'idle') {
      // What Jarvis does now is more important than the end of a joke.
      this.#play = [];
      this.#line = null;
    }
    this.#wake(now);
  }

  #wake(now: number): void {
    this.#activeAt = now;
    this.#base = 'idle';
    this.#planSurprise(now);
  }

  #planSurprise(now: number): void {
    const [least, most] = SURPRISE_WAIT;
    this.#surpriseAt = now + least + (most - least) * this.#random();
  }

  #surprise(now: number): void {
    const index = this.#another(this.#surprises.length, this.#lastSurprise);
    this.#lastSurprise = index;
    const play = this.#surprises[index] ?? [];
    this.#start(play, now, this.#quietSurprises < QUIET_SURPRISES);
    const isSaid = !this.#isQuiet && play.some(([, , says]) => says !== undefined);
    this.#quietSurprises = isSaid ? 0 : this.#quietSurprises + 1;
    this.#planSurprise(now);
  }

  /** One of `count` by chance, but never the last one again. */
  #another(count: number, last: number): number {
    const index = Math.floor(this.#random() * count);
    return index === last ? (index + 1) % count : index;
  }

  #say(kind: LineKind, now: number): void {
    if (this.#isQuiet || this.#view !== 'idle') {
      return;
    }
    const index = this.#another(LINES[kind].length, this.#lastLine.get(kind) ?? -1);
    this.#lastLine.set(kind, index);
    this.#line = LINES[kind][index] ?? null;
    this.#lineUntil = now + LINE_SECONDS;
  }

  #start(play: Play, now: number, isQuiet = false): void {
    this.#play = play;
    this.#playStarted = now;
    this.#begun = 0;
    this.#isQuiet = isQuiet;
  }

  /** The pose of the running reaction, or null when none runs. */
  #reaction(now: number): PoseName | null {
    let end = this.#playStarted;
    let step = 0;
    for (const [pose, seconds, says] of this.#play) {
      end += seconds;
      step += 1;
      if (now < end) {
        if (step > this.#begun) {
          this.#begun = step;
          if (says !== undefined) {
            this.#say(says, now);
          }
        }
        return pose;
      }
    }
    this.#play = [];
    return null;
  }
}
