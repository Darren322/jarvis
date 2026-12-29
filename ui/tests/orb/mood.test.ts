import { describe, expect, test } from 'vitest';
import { ASLEEP_AFTER, BORED_AFTER, isNight, LINE_SECONDS, Mood, type MoodInput, QUIET_SURPRISES, SURPRISE_WAIT } from '../../src/orb/face/mood';
import type { PoseName } from '../../src/orb/face/poses';
import { LINES } from '../../src/orb/lines';
import type { Moment } from '../../src/orb/moment';

const NOON = 12;
const MIDNIGHT = 0;

/** A mood that was connected at 0 s and has got over waking up. */
function settled(hour: number, random = () => 0, isStill = false) {
  const mood = new Mood(random, isStill);
  const at = (now: number, input: Partial<MoodInput> = {}) =>
    mood.pose({ view: 'idle', now, hour, isAlarmed: false, ...input });
  at(0);
  return { mood, at };
}

describe('Mood', () => {
  test('shows what Jarvis is doing', () => {
    const { at } = settled(NOON);
    for (const view of ['listening', 'transcribing', 'thinking', 'speaking'] as const) {
      expect(at(2, { view })).toBe(view);
    }
  });

  test('is asleep while offline and wakes up when Jarvis is there', () => {
    const mood = new Mood(() => 0);
    const input = { now: 1, hour: NOON, isAlarmed: false };
    expect(mood.pose({ ...input, view: 'offline' })).toBe('asleep');
    expect(mood.pose({ ...input, view: 'idle' })).toBe('woken');
  });

  test('is pleased for a moment after an answer', () => {
    const { at } = settled(NOON);
    at(5, { view: 'speaking' });
    expect(at(6)).toBe('pleased');
    expect(at(7.5)).toBe('pleased');
    expect(at(7.7)).toBe('idle');
  });

  test('falls asleep only at night, and at its limit', () => {
    const night = settled(MIDNIGHT);
    expect(night.at(ASLEEP_AFTER - 0.1)).toBe('idle');
    expect(night.at(ASLEEP_AFTER)).toBe('asleep');
    expect(settled(NOON, () => 0.99).at(ASLEEP_AFTER)).toBe('idle');
  });

  test('is bored by day at its limit, between surprises', () => {
    // The surprises run at their own time; each ends before the next check.
    const { at } = settled(NOON);
    for (let now = 1; now < BORED_AFTER - 1; now += 0.5) {
      expect(at(now)).not.toBe('bored');
    }
    const later = Array.from({ length: 40 }, (_, step) => at(BORED_AFTER + step / 2));
    expect(later).toContain('bored');
  });

  test('surprises by day, no sooner than its shortest wait, and never at night', () => {
    const { at } = settled(NOON);
    expect(at(SURPRISE_WAIT[0] - 0.1)).toBe('idle');
    expect(at(SURPRISE_WAIT[0])).toBe('wink');
    const night = settled(MIDNIGHT);
    for (let now = 1; now < 600; now += 0.5) {
      expect(['woken', 'idle', 'asleep']).toContain(night.at(now));
    }
  });

  test('never gives the same surprise twice in a row', () => {
    const { at } = settled(NOON);
    expect(at(60)).toBe('wink');
    expect(at(120)).not.toBe('wink');
  });

  test('an ended timer alarms it, also at night, until it is tapped away', () => {
    const { at } = settled(MIDNIGHT);
    expect(at(100, { isAlarmed: true })).toBe('alarm');
    expect(at(101)).toBe('idle');
  });

  test('quick taps make it laugh, then cross, then dizzy, then it hides; and it forgets them', () => {
    const { mood, at } = settled(NOON);
    const poked = [10, 10.4, 10.8, 11.2, 11.6].map((now) => {
      mood.poke(now);
      return at(now);
    });
    expect(poked).toEqual(['giggle', 'giggle', 'annoyed', 'dizzy', 'wince']);
    expect([at(12), at(13.6), at(13.8), at(14.8), at(15.5)]).toEqual(['hidden', 'hidden', 'peek', 'woken', 'idle']);
    mood.poke(20);
    expect(at(20)).toBe('giggle');
  });

  test('it is dizzy for a moment when something went round too often', () => {
    const { mood, at } = settled(NOON);
    mood.spin(10);
    expect([at(10), at(12.3), at(12.5), at(12.8)]).toEqual(['dizzy', 'dizzy', 'wince', 'idle']);
  });

  test('a joke ends when Jarvis has something to do', () => {
    const { mood, at } = settled(NOON);
    mood.poke(10);
    expect(at(10.1, { view: 'thinking' })).toBe('thinking');
  });

  test('a touch wakes it', () => {
    const { mood, at } = settled(MIDNIGHT);
    expect(at(ASLEEP_AFTER)).toBe('asleep');
    mood.notice(ASLEEP_AFTER + 1);
    expect(at(ASLEEP_AFTER + 1)).toBe('woken');
    expect(at(ASLEEP_AFTER + 3)).toBe('idle');
  });

  test('night runs from 22:00 until 7:00', () => {
    expect([21, 22, 23, 0, 6, 7].map(isNight)).toEqual([false, true, true, true, true, false]);
  });
});

/** The poses from `from` on, each named once, with the time it began. */
function posesFrom(at: (now: number) => PoseName, from: number, seconds: number) {
  const seen: PoseName[] = [];
  for (let now = from; now < from + seconds; now += 0.05) {
    const pose = at(now);
    if (seen.at(-1) !== pose) {
      seen.push(pose);
    }
  }
  return seen;
}

describe('what the board tells it', () => {
  test.each<[Moment, readonly PoseName[]]>([
    ['held', ['idle']],
    ['near', ['hungry']],
    ['done', ['gulp', 'proud', 'idle']],
    ['binned', ['wince', 'sulk', 'peek', 'sulk', 'peek', 'sulk', 'idle']],
    ['unbinned', ['purr', 'pleased', 'idle']],
    ['refused', ['puzzled', 'idle']],
  ])('%s', (moment, poses) => {
    const { mood, at } = settled(NOON);
    mood.feel(moment, 10);
    expect(posesFrom(at, 10, 12)).toEqual(poses);
  });

  test('it is hungry for as long as the card is near, and no longer', () => {
    const { mood, at } = settled(NOON);
    mood.feel('near', 10);
    expect([at(10), at(300)]).toEqual(['hungry', 'hungry']);
    mood.feel('held', 301);
    expect(at(301)).toBe('idle');
    mood.feel('near', 302);
    mood.feel('let-go', 303);
    expect(at(303)).toBe('idle');
  });

  test('it gulps a card that is dropped on Done before it is let go', () => {
    const { mood, at } = settled(NOON);
    mood.feel('near', 10);
    mood.feel('done', 11);
    mood.feel('let-go', 11);
    expect(at(11)).toBe('gulp');
  });

  test('another card in the hand ends the sulking', () => {
    const { mood, at } = settled(NOON);
    mood.feel('binned', 10);
    expect(at(11)).toBe('sulk');
    mood.feel('held', 11.5);
    expect(at(11.5)).toBe('idle');
  });

  test('neither bored nor surprising while a card is held', () => {
    const { mood, at } = settled(NOON);
    mood.feel('held', 1);
    expect(posesFrom(at, 1, BORED_AFTER + 10)).toEqual(['idle']);
  });

  test.each(['listening', 'transcribing', 'thinking', 'speaking'] as const)('while %s it shows nothing of it, and nothing of it is left after', (view) => {
    const { mood, at } = settled(NOON);
    at(9, { view });
    for (const moment of ['near', 'done', 'binned', 'refused'] as const) {
      mood.feel(moment, 10);
      expect([at(10, { view }), mood.line]).toEqual([view, null]);
    }
    mood.feel('let-go', 11);
    expect(['idle', 'pleased']).toContain(at(12));
  });

  test('it works at night too: he is there', () => {
    const { mood, at } = settled(MIDNIGHT);
    expect(at(ASLEEP_AFTER)).toBe('asleep');
    mood.feel('done', 100);
    expect(at(100)).toBe('gulp');
  });
});

describe('a finger that strokes it', () => {
  test('makes it purr until a moment after it lifts, and stops the sulking', () => {
    const { mood, at } = settled(NOON);
    mood.feel('binned', 5);
    mood.stroke(true, 10);
    expect([at(10), at(200)]).toEqual(['purr', 'purr']);
    mood.stroke(false, 201);
    expect([at(201), at(202), at(202.2)]).toEqual(['purr', 'purr', 'idle']);
  });

  test('is told again and again but says something once', () => {
    const { mood, at } = settled(NOON);
    mood.stroke(true, 10);
    at(10);
    expect(LINES.stroked).toContain(mood.line);
    mood.stroke(true, 10 + LINE_SECONDS);
    at(10 + LINE_SECONDS);
    expect(mood.line).toBeNull();
  });

  test('stroke after stroke, leaves a line for its time', () => {
    const { mood, at } = settled(NOON);
    mood.stroke(true, 10);
    at(10);
    const { line } = mood;
    for (const now of [10.6, 11.2, 11.8]) {
      mood.stroke(false, now);
      mood.stroke(true, now + 0.2);
      at(now + 0.2);
      expect(mood.line).toBe(line);
    }
    at(10 + LINE_SECONDS);
    expect(mood.line).toBeNull();
  });

  test('is nothing while Jarvis speaks', () => {
    const { mood, at } = settled(NOON);
    at(9, { view: 'speaking' });
    mood.stroke(true, 10);
    expect([at(10, { view: 'speaking' }), mood.line]).toEqual(['speaking', null]);
  });
});

describe('its lines', () => {
  test('come after the gulp, stay for their time and go', () => {
    const { mood, at } = settled(NOON);
    mood.feel('done', 10);
    at(10.4);
    expect(mood.line).toBeNull();
    at(10.5);
    expect(LINES.done).toContain(mood.line);
    at(10.5 + LINE_SECONDS - 0.01);
    expect(mood.line).not.toBeNull();
    at(10.5 + LINE_SECONDS);
    expect(mood.line).toBeNull();
  });

  test('never the same twice in a row', () => {
    const { mood, at } = settled(NOON);
    const said = [10, 30, 50].map((now) => {
      mood.feel('binned', now);
      at(now + 0.5);
      return mood.line;
    });
    expect(said[0]).not.toBe(said[1]);
    expect(said[1]).not.toBe(said[2]);
  });

  test.each(['listening', 'transcribing', 'thinking', 'speaking', 'offline'] as const)('end at once when Jarvis is %s, and none comes then', (view) => {
    const { mood, at } = settled(NOON);
    mood.feel('binned', 10);
    at(10.5);
    expect(mood.line).not.toBeNull();
    at(10.6, { view });
    expect(mood.line).toBeNull();
    mood.poke(10.7);
    mood.spin(10.7);
    at(10.8, { view });
    expect(mood.line).toBeNull();
  });

  test('a refusal ends one and has none of its own: the board says why', () => {
    const { mood, at } = settled(NOON);
    mood.feel('done', 10);
    at(10.5);
    mood.feel('refused', 10.6);
    expect(posesFrom(at, 10.6, 3)).toEqual(['puzzled', 'idle']);
    expect(mood.line).toBeNull();
  });

  test('a touch that wakes it gets one, but not when it is a tap that makes Jarvis listen', () => {
    const woken = settled(MIDNIGHT);
    woken.at(ASLEEP_AFTER);
    woken.mood.notice(ASLEEP_AFTER);
    woken.at(ASLEEP_AFTER + 0.9);
    expect(woken.mood.line).toBeNull();
    woken.at(ASLEEP_AFTER + 1);
    expect(LINES.woken).toContain(woken.mood.line);

    const tapped = settled(MIDNIGHT);
    tapped.at(ASLEEP_AFTER);
    tapped.mood.notice(ASLEEP_AFTER);
    tapped.at(ASLEEP_AFTER + 0.2, { view: 'listening' });
    tapped.at(ASLEEP_AFTER + 1, { view: 'listening' });
    expect(tapped.mood.line).toBeNull();
  });

  test('none comes by itself at night, also not when Jarvis starts', () => {
    const { mood, at } = settled(MIDNIGHT);
    for (let now = 0; now < 1000; now += 0.05) {
      at(now);
      expect(mood.line).toBeNull();
    }
  });
});

/** A `random` that goes through all values evenly, the same in every run. */
function even(): () => number {
  let value = 0.11;
  return () => (value = (value + 0.618_034) % 1);
}

describe('surprises over a long day', () => {
  /** Every surprise of `hours`, and whether it said something. */
  function surprises(random: () => number, isStill = false) {
    const { mood, at } = settled(NOON, random, isStill);
    const seen: { readonly poses: PoseName[]; line: string | null }[] = [];
    let isRunning = false;
    for (let now = 2; now < 3 * 3600; now += 0.05) {
      const pose = at(now);
      const isSurprise = pose !== 'idle' && pose !== 'bored';
      if (isSurprise && !isRunning) {
        seen.push({ poses: [], line: null });
      }
      isRunning = isSurprise;
      const last = seen.at(-1);
      if (last !== undefined && isSurprise) {
        if (last.poses.at(-1) !== pose) {
          last.poses.push(pose);
        }
        last.line ??= mood.line;
      }
    }
    return seen;
  }

  test('the dance and the chase are among them, and at most one in three has a line', () => {
    const seen = surprises(even());
    const kinds = new Set(seen.map(({ poses }) => poses.join(' ')));
    expect(kinds).toContain('proud dance pleased');
    expect(kinds).toContain('chase dizzy wince');
    const spoken = seen.flatMap(({ line }, index) => (line === null ? [] : [index]));
    expect(spoken.length).toBeGreaterThan(5);
    const gaps = spoken.slice(1).map((index, at) => index - (spoken[at] ?? 0));
    expect(Math.min(...gaps)).toBe(QUIET_SURPRISES + 1);
  });

  test('with reduced motion there is no dance and no chase', () => {
    const poses = new Set(surprises(even(), true).flatMap((surprise) => surprise.poses));
    expect(poses.has('wink')).toBe(true);
    expect([poses.has('dance'), poses.has('chase')]).toEqual([false, false]);
  });
});
