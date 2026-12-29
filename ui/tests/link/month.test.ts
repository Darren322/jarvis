import { describe, expect, test } from 'vitest';
import { applyMonth, canTurn, frontPlace, monthDeadline, type MonthEvent, type MonthView, openMonth } from '../../src/link/month';
import { DECEMBER, FEBRUARY, JANUARY, month, NOVEMBER } from './months';

const turn = (way: 'previous' | 'next', nowMs = 0): MonthEvent => ({ type: 'turn', way, nowMs });
const sent = (panel: typeof DECEMBER, nowMs = 0): MonthEvent => ({ type: 'sent', panel, nowMs });
const refused = (name: string, nowMs = 0): MonthEvent => ({ type: 'refused', month: name, reason: 'No.', nowMs });
const time = (nowMs: number): MonthEvent => ({ type: 'time', nowMs });

const after = (...events: readonly MonthEvent[]): MonthView => events.reduce(applyMonth, openMonth(DECEMBER));
/** What shows, what is asked for, and how far the strip is from the month it opened with. */
const summary = (view: MonthView) => [view.shown.month, view.turn?.month ?? null, frontPlace(view)];

describe('a turn', () => {
  test.each<[string, readonly MonthEvent[], readonly unknown[]]>([
    ['nothing yet', [], ['2026-12', null, 0]],
    ['asks for the month after', [turn('next')], ['2026-12', '2027-01', 1]],
    ['asks for the month before', [turn('previous')], ['2026-12', '2026-11', -1]],
    ['is over when its month comes', [turn('next'), sent(JANUARY)], ['2027-01', null, 1]],
    ['a month nobody waits for is ignored', [turn('next'), sent(NOVEMBER)], ['2026-12', '2027-01', 1]],
    ['a second one goes on to the month after that, once Jarvis has named it', [turn('next'), turn('next')], ['2026-12', '2027-01', 2]],
    ['and asks for it then', [turn('next'), turn('next'), sent(JANUARY)], ['2027-01', '2027-02', 2]],
    ['and ends on it', [turn('next'), turn('next'), sent(JANUARY), sent(FEBRUARY)], ['2027-02', null, 2]],
    ['a second one the other way asks for the shown month again', [turn('next'), turn('previous')], ['2026-12', '2026-12', 0]],
    ['so the answer to the first counts no more', [turn('next'), turn('previous'), sent(JANUARY)], ['2026-12', '2026-12', 0]],
    ['and its own does', [turn('next'), turn('previous'), sent(DECEMBER)], ['2026-12', null, 0]],
    ['one step less while two wait asks for nothing new', [turn('next'), turn('next'), turn('previous')], ['2026-12', '2027-01', 1]],
    ['three quick ones across the shown month', [turn('next'), turn('previous'), turn('previous')], ['2026-12', '2026-11', -1]],
    ['dropped for something else', [turn('next'), { type: 'dropped' }], ['2026-12', null, 0]],
    ['the shown month sent again is no turn', [sent(DECEMBER)], ['2026-12', null, 0]],
  ])('%s', (_, events, expected) => {
    expect(summary(after(...events))).toEqual(expected);
  });

  test('ends at the last month there is, however many were asked for', () => {
    const last = month('2027-01', '2026-12', null);
    const view = after(turn('next'), turn('next'), turn('next'), sent(last));
    expect([summary(view), canTurn(view, 'next'), canTurn(view, 'previous')]).toEqual([['2027-01', null, 1], false, true]);
    expect(applyMonth(view, turn('next'))).toBe(view);
  });
});

describe('a turn that comes back', () => {
  test('refused: the shown month, and the reason for 6 s', () => {
    const view = after(turn('next'), turn('next'), refused('2027-01', 100));
    expect([summary(view), view.refusal]).toEqual([['2026-12', null, 0], { reason: 'No.', until: 6100 }]);
    expect(applyMonth(view, time(6099))).toBe(view);
    expect(applyMonth(view, time(6100)).refusal).toBeNull();
  });

  test('refused beyond a month that did come: back at that one', () => {
    expect(summary(after(turn('next'), turn('next'), sent(JANUARY), refused('2027-02')))).toEqual(['2027-01', null, 1]);
  });

  test('not answered for 13 s: the shown month, without words of Jarvis', () => {
    const view = after(turn('next', 100));
    expect([applyMonth(view, time(13_099)), monthDeadline(view)]).toEqual([view, 13_100]);
    const back = applyMonth(view, time(13_100));
    expect([summary(back), back.refusal, monthDeadline(back)]).toEqual([['2026-12', null, 0], { reason: null, until: 19_100 }, 19_100]);
  });

  test('back at the shown month by himself, he is told nothing of what went wrong', () => {
    const view = after(turn('next'), turn('previous'));
    expect(applyMonth(view, refused('2026-12')).refusal).toBeNull();
    expect(applyMonth(view, time(13_000)).refusal).toBeNull();
  });

  test('a refusal of a month nobody waits for changes nothing', () => {
    const view = after(turn('next'), turn('previous'));
    expect(applyMonth(view, refused('2027-01'))).toBe(view);
  });

  test('the next turn takes the reason away, and nothing is left to wait for at rest', () => {
    expect(after(turn('next'), refused('2027-01'), turn('previous')).refusal).toBeNull();
    expect(monthDeadline(after(turn('next'), sent(JANUARY)))).toBeNull();
  });
});
