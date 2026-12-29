/**
 * What the Orb feels. One rule decides, first match wins: a short reaction,
 * what Jarvis is doing, a timer that ended, then its idle life. No drawing, no
 * browser clock: time, hour and chance are handed in, so tests decide them.
 */

import type { View } from '../look';
import type { PoseName } from './poses';

/** Idle for this long by day, in seconds, and it is bored. */
export const BORED_AFTER = 240;
/** Idle for this long at night, in seconds, and it sleeps. */
export const ASLEEP_AFTER = 60;
/** Night, on the clock of the Pi: from the first hour until the second. */
const NIGHT_FROM = 22;
const NIGHT_UNTIL = 7;
/** Seconds between two small surprises: at least the first, at most the second. */
export const SURPRISE_WAIT = [60, 120] as const;
/** Two taps this close, in seconds, are play. The first one talks to Jarvis. */
export const QUICK_TAP = 0.6;
/** Pokes further apart than this, in seconds, start again from the first. */
const POKE_MEMORY = 1.5;

type Play = readonly (readonly [pose: PoseName, seconds: number])[];

const SURPRISES: readonly Play[] = [
  [['wink', 0.75]],
  [['sneeze', 0.75], ['wince', 0.25], ['woken', 0.5]],
  [['purr', 1.4]],
  [['puzzled', 1.8]],
  [['proud', 1.6]],
];
const DIZZY: Play = [['dizzy', 2.4], ['wince', 0.35]];
/** What the first, second, ... quick tap in a row gets; after the last it starts again. */
const POKES: readonly Play[] = [
  [['giggle', 1.2]],
  [['giggle', 1.2]],
  [['annoyed', 1.7]],
  DIZZY,
];
const WOKEN: Play = [['woken', 0.95]];
const ANSWERED: Play = [['pleased', 1.6]];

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
  #play: Play = [];
  #playStarted = 0;
  #view: View = 'offline';
  #activeAt = 0;
  #surpriseAt = 0;
  #lastSurprise = -1;
  #pokes = 0;
  #pokedAt = Number.NEGATIVE_INFINITY;
  #base: 'idle' | 'bored' | 'asleep' = 'idle';

  /** `random` gives 0 up to 1, as `Math.random` does. */
  constructor(random: () => number = Math.random) {
    this.#random = random;
  }

  /** A quick tap: it laughs, then it has had enough, then its head spins. */
  poke(now: number): void {
    this.#pokes = now - this.#pokedAt < POKE_MEMORY ? this.#pokes + 1 : 0;
    this.#pokedAt = now;
    this.#wake(now);
    this.#start(POKES[this.#pokes % POKES.length] ?? [], now);
  }

  /** It watched something go round too often. */
  spin(now: number): void {
    this.#wake(now);
    this.#start(DIZZY, now);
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
    if (isAlarmed) {
      this.#wake(now);
      return 'alarm';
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
      this.#start(WOKEN, now);
    } else if (view !== 'idle') {
      // What Jarvis does now is more important than the end of a joke.
      this.#play = [];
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
    // Never the same one twice in a row.
    let index = Math.floor(this.#random() * SURPRISES.length);
    if (index === this.#lastSurprise) {
      index = (index + 1) % SURPRISES.length;
    }
    this.#lastSurprise = index;
    this.#start(SURPRISES[index] ?? [], now);
    this.#planSurprise(now);
  }

  #start(play: Play, now: number): void {
    this.#play = play;
    this.#playStarted = now;
  }

  /** The pose of the running reaction, or null when none runs. */
  #reaction(now: number): PoseName | null {
    let end = this.#playStarted;
    for (const [pose, seconds] of this.#play) {
      end += seconds;
      if (now < end) {
        return pose;
      }
    }
    this.#play = [];
    return null;
  }
}
