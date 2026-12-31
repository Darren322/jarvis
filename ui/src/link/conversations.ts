/**
 * The conversations page as the screen shows it (sessions 02): the list Jarvis
 * sent, the conversation that is opened on it, and the one he is asked for.
 * Pure: the time is handed in, in milliseconds.
 */

import { ANSWER_WAIT, REFUSAL_TIME } from './board';
import type { ConversationsPanel, OpenedConversation } from './protocol';

export interface ConversationsView {
  readonly list: ConversationsPanel;
  /** The one that was tapped, until Jarvis answers. Without an answer by then the tap is taken back. */
  readonly asked: { readonly id: number; readonly until: number } | null;
  /** The one that lies over the list. */
  readonly opened: OpenedConversation | null;
  /** Why the last one did not open: in Jarvis's words, or `null` when he did not answer. */
  readonly refusal: { readonly reason: string | null; readonly until: number } | null;
}

export type ConversationsEvent =
  | { readonly type: 'ask'; readonly id: number; readonly nowMs: number }
  | { readonly type: 'sent'; readonly conversation: OpenedConversation }
  | { readonly type: 'refused'; readonly id: number; readonly reason: string; readonly nowMs: number }
  /** Darren went back to the list. */
  | { readonly type: 'closed' }
  /** Jarvis was asked for something else, so he drops the one he still reads. */
  | { readonly type: 'dropped' }
  | { readonly type: 'time'; readonly nowMs: number };

export function openConversations(list: ConversationsPanel): ConversationsView {
  return { list, asked: null, opened: null, refusal: null };
}

/** The view after one event. Returns `view` itself when nothing changes, as for an answer to a tap that another one took the place of. */
export function applyConversations(view: ConversationsView, event: ConversationsEvent): ConversationsView {
  const { list, asked, refusal } = view;
  switch (event.type) {
    case 'ask': {
      const { id, nowMs } = event;
      if (view.opened !== null || asked?.id === id || !list.conversations.some((conversation) => conversation.id === id)) {
        return view;
      }
      return { ...view, asked: { id, until: nowMs + ANSWER_WAIT }, refusal: null };
    }
    case 'sent':
      return event.conversation.id === asked?.id ? { ...view, asked: null, opened: event.conversation } : view;
    case 'refused':
      return event.id === asked?.id ? { ...view, asked: null, refusal: { reason: event.reason, until: event.nowMs + REFUSAL_TIME } } : view;
    case 'closed':
      return view.opened === null ? view : { ...view, opened: null };
    case 'dropped':
      return asked === null ? view : { ...view, asked: null };
    case 'time': {
      const { nowMs } = event;
      if (asked !== null && asked.until <= nowMs) {
        return { ...view, asked: null, refusal: { reason: null, until: nowMs + REFUSAL_TIME } };
      }
      return refusal !== null && refusal.until <= nowMs ? { ...view, refusal: null } : view;
    }
  }
}

/** When something in the view is over by itself next, or `null`. */
export function conversationsDeadline({ asked, refusal }: ConversationsView): number | null {
  // Never both: a tap takes the last reason away.
  return asked?.until ?? refusal?.until ?? null;
}
