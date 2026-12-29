/**
 * The board as the screen shows it: the last one Jarvis sent, which is never
 * changed here, and the changes that wait for his answer. What shows is worked
 * out from both, so a card is always in exactly one place (work-board 04).
 * Pure: the time is handed in, in milliseconds.
 */

import { BOARD_PLACES, type BoardCard, type BoardCheck, type BoardColumn, type BoardPanel, type BoardPlace } from './protocol';

/** How long a change waits for Jarvis's answer, in milliseconds. Without one it is taken back. */
export const ANSWER_WAIT = 3000;
/** How long a card that went to the bin can be taken out again with one tap, in milliseconds. */
export const UNDO_TIME = 9000;
/** How long the reason of a refusal stays, in milliseconds: enough to read its 120 characters. */
export const REFUSAL_TIME = 6000;

interface Move {
  readonly kind: 'move';
  readonly id: string;
  /** As it was when it left, for a board on which it is one too many to be sent. */
  readonly card: BoardCard;
  readonly from: BoardPlace;
  readonly to: BoardPlace;
  /** Its place in the new column: the first, as Jarvis puts it, or where Undo took it from. */
  readonly index: number;
  readonly until: number;
}

interface Tick {
  readonly kind: 'tick';
  readonly id: string;
  /** As it was, for a card with more checks than are sent. */
  readonly check: BoardCheck;
  readonly met: boolean;
  readonly until: number;
}

type Change = Move | Tick;

/** A card that went to the bin, and the place it came from. */
export interface Undo {
  readonly id: string;
  readonly to: BoardPlace;
  readonly index: number;
  readonly until: number;
}

/** A change that was taken back. */
export interface Refusal {
  readonly id: string;
  /** Jarvis's own words, or `null` when he did not answer. */
  readonly reason: string | null;
  readonly until: number;
}

export interface BoardView {
  readonly sent: BoardPanel;
  /** Oldest first: Jarvis answers them in this order. */
  readonly waiting: readonly Change[];
  readonly undo: Undo | null;
  readonly refusal: Refusal | null;
}

export type BoardEvent =
  | { readonly type: 'sent'; readonly panel: BoardPanel }
  | { readonly type: 'refused'; readonly id: string; readonly reason: string; readonly nowMs: number }
  | { readonly type: 'move'; readonly id: string; readonly to: BoardPlace; readonly nowMs: number }
  | { readonly type: 'tick'; readonly id: string; readonly check: BoardCheck; readonly met: boolean; readonly nowMs: number }
  | { readonly type: 'time'; readonly nowMs: number };

export function openBoard(panel: BoardPanel): BoardView {
  return { sent: panel, waiting: [], undo: null, refusal: null };
}

export interface FoundCard {
  readonly card: BoardCard;
  readonly place: BoardPlace;
  readonly index: number;
}

export function findCard(board: BoardPanel, id: string): FoundCard | null {
  for (const place of BOARD_PLACES) {
    const index = board[place].cards.findIndex((card) => card.id === id);
    const card = board[place].cards[index];
    if (card !== undefined) {
      return { card, place, index };
    }
  }
  return null;
}

function without({ total, cards }: BoardColumn, id: string): BoardColumn {
  return { total: Math.max(0, total - 1), cards: cards.filter((card) => card.id !== id) };
}

/** The board after a move. A card Jarvis already shows there keeps its place. */
function moved(board: BoardPanel, { id, card, from, to, index }: Move): BoardPanel {
  const found = findCard(board, id);
  const place = found?.place ?? from;
  if (place === to) {
    return board;
  }
  const { total, cards } = board[to];
  return {
    ...board,
    [place]: without(board[place], id),
    [to]: { total: total + 1, cards: [...cards.slice(0, index), found?.card ?? card, ...cards.slice(index)] },
  };
}

function tickedCard(card: BoardCard, { check, met }: Tick): BoardCard {
  const sent = card.checks.find((each) => each.number === check.number);
  if (sent?.met === met) {
    return card;
  }
  return {
    ...card,
    checks: sent === undefined ? [...card.checks, { ...check, met }] : card.checks.map((each) => (each === sent ? { ...each, met } : each)),
    met: Math.min(card.total, Math.max(0, card.met + (met ? 1 : -1))),
  };
}

function ticked(board: BoardPanel, tick: Tick): BoardPanel {
  const found = findCard(board, tick.id);
  if (found === null) {
    return board;
  }
  const { total, cards } = board[found.place];
  return { ...board, [found.place]: { total, cards: cards.map((card) => (card === found.card ? tickedCard(card, tick) : card)) } };
}

/** What two changes share when the later one replaces the earlier: a card's place, or one check. */
function keyOf(change: Change): string {
  return change.kind === 'move' ? change.id : `${change.id} ${change.check.number}`;
}

/** The board to show: what Jarvis sent, with the changes that wait for him already made. */
export function shownBoard({ sent, waiting }: BoardView): BoardPanel {
  const last = waiting.filter((change, index) => !waiting.slice(index + 1).some((later) => keyOf(later) === keyOf(change)));
  // Moves first: they can bring back the card a tick is on.
  const board = last.reduce((so, change) => (change.kind === 'move' ? moved(so, change) : so), sent);
  return last.reduce((so, change) => (change.kind === 'tick' ? ticked(so, change) : so), board);
}

/** Whether a board from Jarvis has this change in it. Of what he did not send it may have, so nothing waits for that. */
function isIn(board: BoardPanel, change: Change): boolean {
  const found = findCard(board, change.id);
  if (change.kind === 'move') {
    const { total, cards } = board[change.to];
    return found === null ? total > cards.length : found.place === change.to;
  }
  if (found === null) {
    return true;
  }
  const { checks, total } = found.card;
  const check = checks.find((each) => each.number === change.check.number);
  return check === undefined ? total > checks.length : check.met === change.met;
}

/**
 * The changes a new board leaves waiting. One that comes after another of the
 * same card or check waits for that one's answer first: a card that goes there
 * and back is where it was on every board from before.
 */
function stillWaiting(waiting: readonly Change[], board: BoardPanel): readonly Change[] {
  const open = new Set<string>();
  return waiting.filter((change) => {
    if (!open.has(keyOf(change)) && isIn(board, change)) {
      return false;
    }
    open.add(keyOf(change));
    return true;
  });
}

/** The view after one event. Returns `view` itself when nothing changes. */
export function applyBoard(view: BoardView, event: BoardEvent): BoardView {
  switch (event.type) {
    case 'sent':
      return {
        ...view,
        sent: event.panel,
        waiting: stillWaiting(view.waiting, event.panel),
        // He did answer after all.
        refusal: view.refusal?.reason === null ? null : view.refusal,
      };
    case 'refused': {
      // It names only the card; Jarvis takes the changes in turn, so it is the oldest.
      const refused = view.waiting.findIndex((change) => change.id === event.id);
      return {
        ...view,
        waiting: view.waiting.filter((_, index) => index !== refused),
        refusal: { id: event.id, reason: event.reason, until: event.nowMs + REFUSAL_TIME },
      };
    }
    case 'move': {
      const { id, to, nowMs } = event;
      const found = findCard(shownBoard(view), id);
      if (found === null || found.place === to) {
        return view;
      }
      const undone = view.undo?.id === id && view.undo.to === to ? view.undo : null;
      const move: Move = { kind: 'move', id, card: found.card, from: found.place, to, index: undone?.index ?? 0, until: nowMs + ANSWER_WAIT };
      const undo = to === 'bin' ? { id, to: found.place, index: found.index, until: nowMs + UNDO_TIME } : view.undo;
      return { ...view, waiting: [...view.waiting, move], undo: undo?.id === id && to !== 'bin' ? null : undo, refusal: null };
    }
    case 'tick': {
      const { id, check, met, nowMs } = event;
      if (findCard(shownBoard(view), id) === null) {
        return view;
      }
      return { ...view, waiting: [...view.waiting, { kind: 'tick', id, check, met, until: nowMs + ANSWER_WAIT }], refusal: null };
    }
    case 'time': {
      const { nowMs } = event;
      const isOver = (thing: { readonly until: number } | null) => thing !== null && thing.until <= nowMs;
      const lost = view.waiting.find(isOver);
      if (lost === undefined && !isOver(view.undo) && !isOver(view.refusal)) {
        return view;
      }
      const refusal = isOver(view.refusal) ? null : view.refusal;
      return {
        ...view,
        waiting: view.waiting.filter((change) => !isOver(change)),
        undo: isOver(view.undo) ? null : view.undo,
        refusal: lost === undefined ? refusal : { id: lost.id, reason: null, until: nowMs + REFUSAL_TIME },
      };
    }
  }
}

/** When something in the view is over by itself next, or `null`. */
export function nextDeadline({ waiting, undo, refusal }: BoardView): number | null {
  const all = [...waiting, undo, refusal].flatMap((each) => (each === null ? [] : [each.until]));
  return all.length === 0 ? null : Math.min(...all);
}

/** The card that Undo takes out of the bin, while the board shows it there. */
export function undoable(view: BoardView, shown: BoardPanel): Undo | null {
  return view.undo !== null && findCard(shown, view.undo.id)?.place === 'bin' ? view.undo : null;
}
