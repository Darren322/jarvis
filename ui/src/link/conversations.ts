/**
 * The conversations page as the screen shows it (sessions 02 and 05): the list
 * Jarvis sent, the conversation that is opened on it, the one he is asked for,
 * and what he is asked to do with one. Pure: the time is handed in, in
 * milliseconds.
 */

import { ANSWER_WAIT, REFUSAL_TIME } from './board';
import type { ConversationsPanel, OpenedConversation } from './protocol';

/** Darren tapped Continue or the bin of the opened one, or Undo for the one deleted last. */
export interface ConversationWish {
  readonly kind: 'continue' | 'delete' | 'restore';
  readonly id: number;
  /** Without an answer by then it is taken back. */
  readonly until: number;
}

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
  | { readonly type: 'wish'; readonly kind: ConversationWish['kind']; readonly id: number; readonly nowMs: number }
  /** The list after a change, for the page that shows. */
  | { readonly type: 'listed'; readonly list: ConversationsPanel }
  | { readonly type: 'sent'; readonly conversation: OpenedConversation }
  | { readonly type: 'refused'; readonly id: number; readonly reason: string; readonly nowMs: number }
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

/** Whether there is still something to do for a wish on this list. Only a closed page or a refusal answers Continue. */
function isOpen(list: ConversationsPanel, { kind, id }: ConversationWish): boolean {
  switch (kind) {
    case 'continue':
      return true;
    case 'delete':
      return isListed(list, id);
    case 'restore':
      return list.removed?.id === id;
  }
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
      const { kind, id, nowMs } = event;
      const canBe = kind === 'restore' ? list.removed?.id === id : opened?.id === id;
      if (wish !== null || !canBe) {
        return view;
      }
      const next = { ...view, wish: { kind, id, until: nowMs + ANSWER_WAIT }, refusal: null };
      return kind === 'delete' ? { ...next, opened: null } : next;
    }
    case 'listed':
      return {
        ...view,
        list: event.list,
        asked: asked !== null && isListed(event.list, asked.id) ? asked : null,
        opened: opened !== null && isListed(event.list, opened.id) ? opened : null,
        wish: wish !== null && isOpen(event.list, wish) ? wish : null,
        // He did answer after all.
        refusal: refusal?.reason === null ? null : refusal,
      };
    case 'sent':
      return event.conversation.id === asked?.id ? { ...view, asked: null, opened: event.conversation } : view;
    case 'refused': {
      const isWish = event.id === wish?.id;
      if (!isWish && event.id !== asked?.id) {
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
