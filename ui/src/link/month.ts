/**
 * The calendar as whole months (calendar 08): the last one Jarvis sent, and the
 * turn to another one that waits for his answer. Pure: the time is handed in,
 * in milliseconds. A month is never worked out here, only asked for by the name
 * he gave it.
 */

import type { MonthPanel } from './protocol';

/**
 * How long a turn waits for its month, in milliseconds. Jarvis stops reading
 * after 12 s; a month that cannot be opened he does not answer at all.
 */
export const MONTH_WAIT = 13_000;
/** How long the reason stays why a month could not be read, in milliseconds. */
export const REASON_TIME = 6000;

export type Way = 'previous' | 'next';

interface Turn {
  /** What Jarvis was asked for. */
  readonly month: string;
  /**
   * How many months from the shown one Darren turned, to later ones if
   * positive. `month` is only the first of them: Jarvis names the one after it
   * when he sends it. 0: back at the shown month, which was asked for again so
   * that Jarvis drops the other one.
   */
  readonly steps: number;
  readonly until: number;
}

export interface MonthView {
  /** The same object from the moment it opened. It names no month: one that is left is forgotten. */
  readonly opening: object;
  readonly shown: MonthPanel;
  /** Where the shown month stands on the strip of all months, the one it opened with at 0. */
  readonly place: number;
  readonly turn: Turn | null;
  /** Why the last turn came back: in Jarvis's words, or `null` when he did not answer. */
  readonly refusal: { readonly reason: string | null; readonly until: number } | null;
}

export type MonthEvent =
  | { readonly type: 'turn'; readonly way: Way; readonly nowMs: number }
  | { readonly type: 'sent'; readonly panel: MonthPanel; readonly nowMs: number }
  | { readonly type: 'refused'; readonly month: string; readonly reason: string; readonly nowMs: number }
  /** Jarvis was asked for something else, so he drops the turn. */
  | { readonly type: 'dropped' }
  | { readonly type: 'time'; readonly nowMs: number };

export function openMonth(panel: MonthPanel): MonthView {
  return { opening: {}, shown: panel, place: 0, turn: null, refusal: null };
}

/** The place in front: the shown month's, or that of the one being read. */
export function frontPlace({ place, turn }: MonthView): number {
  return place + (turn?.steps ?? 0);
}

/** Whether there is a month that way of the one in front. One beyond a month still being read is found out when that comes. */
export function canTurn({ shown, turn }: MonthView, way: Way): boolean {
  return (turn !== null && turn.steps !== 0) || shown[way] !== null;
}

function turnBy(shown: MonthPanel, steps: number, nowMs: number): Turn | null {
  const month = steps === 0 ? shown.month : steps > 0 ? shown.next : shown.previous;
  return month === null ? null : { month, steps, until: nowMs + MONTH_WAIT };
}

/** The turn is over without its month: the shown one is in front again. Only a turn that led away has a reason to give. */
function takenBack(view: MonthView, reason: string | null, nowMs: number): MonthView {
  return { ...view, turn: null, refusal: view.turn?.steps === 0 ? null : { reason, until: nowMs + REASON_TIME } };
}

/** The view after one event. Returns `view` itself when nothing changes. */
export function applyMonth(view: MonthView, event: MonthEvent): MonthView {
  const { shown, turn } = view;
  switch (event.type) {
    case 'turn': {
      if (!canTurn(view, event.way)) {
        return view;
      }
      const before = turn?.steps ?? 0;
      const steps = before + (event.way === 'next' ? 1 : -1);
      const isBeyond = turn !== null && before !== 0 && steps !== 0;
      return { ...view, turn: isBeyond ? { ...turn, steps } : turnBy(shown, steps, event.nowMs), refusal: null };
    }
    case 'sent': {
      const { panel, nowMs } = event;
      if (panel.month !== (turn?.month ?? shown.month)) {
        return view;
      }
      const step = Math.sign(turn?.steps ?? 0);
      const left = (turn?.steps ?? 0) - step;
      return { ...view, shown: panel, place: view.place + step, turn: left === 0 ? null : turnBy(panel, left, nowMs) };
    }
    case 'refused':
      return event.month === turn?.month ? takenBack(view, event.reason, event.nowMs) : view;
    case 'dropped':
      return turn === null ? view : { ...view, turn: null };
    case 'time': {
      const { nowMs } = event;
      if (turn !== null && turn.until <= nowMs) {
        return takenBack(view, null, nowMs);
      }
      return view.refusal !== null && view.refusal.until <= nowMs ? { ...view, refusal: null } : view;
    }
  }
}

/** When something in the view is over by itself next, or `null`. */
export function monthDeadline({ turn, refusal }: MonthView): number | null {
  // Never both: a turn takes the last reason away.
  return turn?.until ?? refusal?.until ?? null;
}
