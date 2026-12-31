/**
 * The conversations page as the screen shows it (sessions 02 and 05): the list
 * Jarvis sent, the conversation that is opened on it, the one he is asked for,
 * and what he is asked to do with one or with all of them (sessions 08). Pure:
 * the time is handed in, in milliseconds.
 */

import { ANSWER_WAIT, REFUSAL_TIME } from './board';
import type { ConversationsPanel, OpenedConversation } from './protocol';

/** Darren tapped Continue or the bin of the opened one, confirmed Delete all, or tapped Undo for what was deleted last. */
export type ConversationChange =
  | { readonly kind: 'continue' | 'delete' | 'restore'; readonly id: number }
  | { readonly kind: 'delete_all' | 'restore_all' };

export type ConversationWish = ConversationChange & {
  /** Without an answer by then it is taken back. */
  readonly until: number;
};

export interface ConversationsView {
  /** The list the page was opened with: another one is another opening. */
  readonly opening: ConversationsPanel;
  /** The list he sent last, which is never changed here. */
  readonly list: ConversationsPanel;
  /** The one that was tapped, until Jarvis answers. Without an answer by then the tap is taken back. */
  readonly asked: { readonly id: number; readonly until: number } | null;
  /** The one that lies over the list. */
  readonly opened: OpenedConversation | null;
  /** One at a time: each changes what the others are about. */
  readonly wish: ConversationWish | null;
  /** Why the last tap came to nothing: in Jarvis's words, or `null` when he did not answer. */
  readonly refusal: { readonly reason: string | null; readonly until: number } | null;
}

export type ConversationsEvent =
  | { readonly type: 'ask'; readonly id: number; readonly nowMs: number }
  | { readonly type: 'wish'; readonly change: ConversationChange; readonly nowMs: number }
  /** The list after a change, for the page that shows. */
  | { readonly type: 'listed'; readonly list: ConversationsPanel }
  | { readonly type: 'sent'; readonly conversation: OpenedConversation }
  /** Without an `id` it is about all of them. */
  | { readonly type: 'refused'; readonly id: number | null; readonly reason: string; readonly nowMs: number }
  /** Darren went back to the list. */
  | { readonly type: 'closed' }
  /** Jarvis was asked for something else, so he drops the one he still reads. */
  | { readonly type: 'dropped' }
  | { readonly type: 'time'; readonly nowMs: number };

export function openConversations(list: ConversationsPanel): ConversationsView {
  return { opening: list, list, asked: null, opened: null, wish: null, refusal: null };
}

/**
 * Whether a list belongs to the page as it shows, rather than opening it anew:
 * it answers a delete or an undo, also one whose wait is over.
 */
export function isChange(view: ConversationsView, list: ConversationsPanel): boolean {
  return view.wish !== null || list.removed !== null || view.list.removed !== null;
}

function isListed({ conversations }: ConversationsPanel, id: number): boolean {
  return conversations.some((conversation) => conversation.id === id);
}

function canRestore({ removed }: ConversationsPanel, id: number): boolean {
  return removed?.kind === 'one' && removed.id === id;
}

/** Whether Jarvis can be asked for this on the page as it shows. */
function canBe({ list, opened }: ConversationsView, change: ConversationChange): boolean {
  switch (change.kind) {
    case 'continue':
    case 'delete':
      return opened?.id === change.id;
    case 'restore':
      return canRestore(list, change.id);
    case 'delete_all':
      return opened === null && list.conversations.length > 0;
    case 'restore_all':
      return list.removed?.kind === 'all';
  }
}

/** Whether there is still something to do for a wish on the `next` list. Only a closed page or a refusal answers Continue. */
function isOpen(wish: ConversationWish, list: ConversationsPanel, next: ConversationsPanel): boolean {
  switch (wish.kind) {
    case 'continue':
      return true;
    case 'delete':
      return isListed(next, wish.id);
    case 'restore':
      return canRestore(next, wish.id);
    case 'delete_all':
      // One that he started meanwhile may be on it.
      return list.conversations.some(({ id }) => isListed(next, id));
    case 'restore_all':
      return next.removed?.kind === 'all';
  }
}

/** Whether a refusal is about this wish: one without an `id` is about all of them. */
function isAbout(id: number | null, wish: ConversationWish): boolean {
  return 'id' in wish ? wish.id === id : id === null;
}

/** The view after one event. Returns `view` itself when nothing changes, as for an answer to a tap that another one took the place of. */
export function applyConversations(view: ConversationsView, event: ConversationsEvent): ConversationsView {
  const { list, asked, opened, wish, refusal } = view;
  switch (event.type) {
    case 'ask': {
      const { id, nowMs } = event;
      if (opened !== null || asked?.id === id || !isListed(list, id)) {
        return view;
      }
      return { ...view, asked: { id, until: nowMs + ANSWER_WAIT }, refusal: null };
    }
    case 'wish': {
      const { change, nowMs } = event;
      if (wish !== null || !canBe(view, change)) {
        return view;
      }
      const next = { ...view, wish: { ...change, until: nowMs + ANSWER_WAIT }, refusal: null };
      switch (change.kind) {
        case 'delete':
          return { ...next, opened: null };
        case 'delete_all':
          // The one he tapped before must not open over a list without it.
          return { ...next, asked: null };
        case 'continue':
        case 'restore':
        case 'restore_all':
          return next;
      }
    }
    case 'listed':
      return {
        ...view,
        list: event.list,
        asked: asked !== null && isListed(event.list, asked.id) ? asked : null,
        opened: opened !== null && isListed(event.list, opened.id) ? opened : null,
        wish: wish !== null && isOpen(wish, list, event.list) ? wish : null,
        // He did answer after all.
        refusal: refusal?.reason === null ? null : refusal,
      };
    case 'sent':
      return event.conversation.id === asked?.id ? { ...view, asked: null, opened: event.conversation } : view;
    case 'refused': {
      const isWish = wish !== null && isAbout(event.id, wish);
      if (!isWish && (asked === null || event.id !== asked.id)) {
        return view;
      }
      const reason = { reason: event.reason, until: event.nowMs + REFUSAL_TIME };
      return isWish ? { ...view, wish: null, refusal: reason } : { ...view, asked: null, refusal: reason };
    }
    case 'closed':
      return opened === null ? view : { ...view, opened: null };
    case 'dropped':
      return asked === null ? view : { ...view, asked: null };
    case 'time': {
      const { nowMs } = event;
      const isOver = (wait: { readonly until: number } | null) => wait !== null && wait.until <= nowMs;
      if (isOver(asked) || isOver(wish)) {
        return {
          ...view,
          asked: isOver(asked) ? null : asked,
          wish: isOver(wish) ? null : wish,
          refusal: { reason: null, until: nowMs + REFUSAL_TIME },
        };
      }
      return isOver(refusal) ? { ...view, refusal: null } : view;
    }
  }
}

/** When something in the view is over by itself next, or `null`. */
export function conversationsDeadline({ asked, wish, refusal }: ConversationsView): number | null {
  const all = [asked, wish, refusal].flatMap((wait) => (wait === null ? [] : [wait.until]));
  return all.length === 0 ? null : Math.min(...all);
}
