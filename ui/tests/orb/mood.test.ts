import { describe, expect, test } from 'vitest';
import { ASLEEP_AFTER, BORED_AFTER, isNight, Mood, type MoodInput, SURPRISE_WAIT } from '../../src/orb/face/mood';

const NOON = 12;
const MIDNIGHT = 0;

/** A mood that was connected at 0 s and has got over waking up. */
function settled(hour: number, random = () => 0) {
  const mood = new Mood(random);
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

  test('quick taps make it laugh, then cross, then dizzy, and it forgets them', () => {
    const { mood, at } = settled(NOON);
    const poked = [10, 10.4, 10.8, 11.2].map((now) => {
      mood.poke(now);
      return at(now);
    });
    expect(poked).toEqual(['giggle', 'giggle', 'annoyed', 'dizzy']);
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
