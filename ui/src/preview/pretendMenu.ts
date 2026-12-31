/**
 * The other end of the link for the preview of the menu (panel-touch 02): from
 * the home screen or the Dashboard it opens what is asked for, with little in
 * it. What it still reads is dropped by the next tap, as Jarvis does. Its
 * conversations can be carried on, deleted and put back.
 */
import type { SocketLike } from '../link/link';
import type { FromOrb, MenuPanel, Timer } from '../link/protocol';
import { ANSWER_MS, type Answers, SLOW_ANSWER_MS, timersMessage } from './pretendJarvis';

const NO_CARDS = { total: 0, cards: [] };
const WEEK = {
  type: 'show_calendar',
  view: 'ring',
  title: 'This week',
  days: ['Today', 'Tomorrow', 'Friday', 'Saturday', 'Sunday', 'Monday', 'Tuesday'].map((label) => ({ label, events: [] })),
  has_more: false,
};

/** What was said in both conversations. */
const EXCHANGES = [{ asked: 'what should i pack', replied: 'A warm coat, sir.' }];

const CONVERSATIONS = [
  { id: 2, title: 'what should i pack for korea', day: 'Today', time: '2:31 PM', present: true },
  { id: 1, title: 'what should i pack for the beach', day: 'Yesterday', time: '6:48 PM', present: false },
];

const PANELS: Readonly<Record<Exclude<MenuPanel, 'conversations'>, object>> = {
  stats: { type: 'show_panel', panel: 'stats' },
  camera: { type: 'show_panel', panel: 'camera' },
  calendar: WEEK,
  calendar_week: WEEK,
  board: { type: 'show_board', as_of: 'Files of today', todo: NO_CARDS, doing: NO_CARDS, waiting: NO_CARDS, done: NO_CARDS, bin: NO_CARDS },
  activity: { type: 'show_activity', today: { answers: 0, failed: 0 }, answers: [] },
  memory: { type: 'show_memory', facts: [] },
  alerts: { type: 'show_alerts', alerts: [], has_more: false },
};

type ConversationChange = Extract<FromOrb, { type: 'continue_conversation' | 'delete_conversation' | 'restore_conversation' }>;

export class PretendMenu implements SocketLike {
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  readonly #answers: Answers;
  #reading: ReturnType<typeof setTimeout> | undefined;
  #conversations = CONVERSATIONS;
  /** The conversation deleted last. */
  #removed: number | null = null;

  constructor(first: MenuPanel | null, timers: readonly Timer[], answers: Answers) {
    this.#answers = answers;
    queueMicrotask(() => {
      this.onopen?.(new Event('open'));
      this.#tell(timersMessage(timers));
      if (first !== null) {
        this.#tell(this.#panel(first));
      }
    });
  }

  send(data: string): void {
    console.info(data);
    const message = JSON.parse(data) as FromOrb;
    if (message.type === 'open_panel' || message.type === 'open_conversation' || message.type === 'panel_closed') {
      clearTimeout(this.#reading);
    }
    if (message.type === 'open_panel' && this.#answers !== 'never') {
      const answer = this.#answers === 'no' ? { type: 'hide_panel' } : this.#panel(message.panel);
      this.#reading = setTimeout(() => this.#tell(answer), this.#answers === 'slow' ? SLOW_ANSWER_MS : ANSWER_MS);
    }
    if (message.type === 'open_conversation' && this.#answers !== 'never') {
      const { id } = message;
      const answer =
        this.#answers === 'no'
          ? { type: 'conversation_refused', id, reason: 'That conversation is gone.' }
          : { type: 'show_conversation', id, exchanges: EXCHANGES, has_more: false };
      this.#reading = setTimeout(() => this.#tell(answer), this.#answers === 'slow' ? SLOW_ANSWER_MS : ANSWER_MS);
    }
    if (
      (message.type === 'continue_conversation' || message.type === 'delete_conversation' || message.type === 'restore_conversation') &&
      this.#answers !== 'never'
    ) {
      setTimeout(() => this.#tell(this.#change(message)), this.#answers === 'slow' ? SLOW_ANSWER_MS : ANSWER_MS);
    }
  }

  close(): void {}

  #panel(panel: MenuPanel): object {
    if (panel !== 'conversations') {
      return PANELS[panel];
    }
    const removed = CONVERSATIONS.find(({ id }) => id === this.#removed);
    return {
      type: 'show_conversations',
      conversations: this.#conversations,
      has_more: false,
      ...(removed === undefined ? {} : { removed: { id: removed.id, title: removed.title } }),
    };
  }

  #change({ type, id }: ConversationChange): object {
    if (this.#answers === 'no') {
      return { type: 'conversation_refused', id, reason: 'I cannot save that right now.' };
    }
    if (type === 'continue_conversation') {
      return { type: 'hide_panel' };
    }
    this.#removed = type === 'delete_conversation' ? id : null;
    this.#conversations = CONVERSATIONS.filter((conversation) => conversation.id !== this.#removed);
    return this.#panel('conversations');
  }

  #tell(message: object): void {
    this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(message) }));
  }
}
