/**
 * What Jarvis remembers as the screen shows it: the list he sent last, which is
 * never changed here, and the wishes that wait for his answer. A row goes when
 * his next list is without it (memory-quality 11). Pure: the time is handed in,
 * in milliseconds.
 */

import { ANSWER_WAIT, REFUSAL_TIME } from './board';
import type { MemoryPanel } from './protocol';

/** Darren tapped a fact away, or tapped the one deleted last back. */
export interface Wish {
  readonly kind: 'forget' | 'restore';
  readonly id: number;
  /** Without an answer by then it is taken back. */
  readonly until: number;
}

export interface MemoryView {
  readonly sent: MemoryPanel;
  /** Oldest first: Jarvis answers them in this order. */
  readonly waiting: readonly Wish[];
  /** Why the last wish did not come true: Jarvis's own words, or `null` when he did not answer. */
  readonly refusal: { readonly reason: string | null; readonly until: number } | null;
}

export type MemoryEvent =
  | { readonly type: 'sent'; readonly panel: MemoryPanel }
  | { readonly type: 'refused'; readonly reason: string; readonly nowMs: number }
  | { readonly type: 'wish'; readonly kind: Wish['kind']; readonly id: number; readonly nowMs: number }
  | { readonly type: 'time'; readonly nowMs: number };

export function openMemory(panel: MemoryPanel): MemoryView {
  return { sent: panel, waiting: [], refusal: null };
}

export function isWaiting({ waiting }: MemoryView, kind: Wish['kind'], id: number): boolean {
  return waiting.some((wish) => wish.kind === kind && wish.id === id);
}

/**
 * Whether there is something to do for a wish on this list. A list may also come
 * for a fact that was said or noted meanwhile, so it answers only the wishes it
 * leaves nothing to do for.
 */
function isOpen({ facts, removed }: MemoryPanel, { kind, id }: Pick<Wish, 'kind' | 'id'>): boolean {
  const isListed = facts.some((fact) => fact.id === id);
  return kind === 'forget' ? isListed : !isListed && removed?.id === id;
}

/** The view after one event. Returns `view` itself when nothing changes, as for a wish that waits already. */
export function applyMemory(view: MemoryView, event: MemoryEvent): MemoryView {
  switch (event.type) {
    case 'sent':
      return {
        sent: event.panel,
        waiting: view.waiting.filter((wish) => isOpen(event.panel, wish)),
        // He did answer after all.
        refusal: view.refusal?.reason === null ? null : view.refusal,
      };
    case 'refused':
      // It names no fact; Jarvis takes the wishes in turn, so it is the oldest.
      return { ...view, waiting: view.waiting.slice(1), refusal: { reason: event.reason, until: event.nowMs + REFUSAL_TIME } };
    case 'wish': {
      const { kind, id, nowMs } = event;
      if (!isOpen(view.sent, event) || isWaiting(view, kind, id)) {
        return view;
      }
      // Only the fact deleted last can come back, and that is about to be another one.
      if (kind === 'restore' && view.waiting.some((wish) => wish.kind === 'forget')) {
        return view;
      }
      return { ...view, waiting: [...view.waiting, { kind, id, until: nowMs + ANSWER_WAIT }], refusal: null };
    }
    case 'time': {
      const { nowMs } = event;
      const waiting = view.waiting.filter((wish) => wish.until > nowMs);
      const isLost = waiting.length < view.waiting.length;
      const isRead = view.refusal !== null && view.refusal.until <= nowMs;
      if (!isLost && !isRead) {
        return view;
      }
      return { ...view, waiting, refusal: isLost ? { reason: null, until: nowMs + REFUSAL_TIME } : null };
    }
  }
}

/** When something in the view is over by itself next, or `null`. */
export function memoryDeadline({ waiting, refusal }: MemoryView): number | null {
  const all = [...waiting, ...(refusal === null ? [] : [refusal])].map(({ until }) => until);
  return all.length === 0 ? null : Math.min(...all);
}
