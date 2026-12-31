/**
 * The other end of the link for the preview of the menu (panel-touch 02): from
 * the home screen or the Dashboard it opens what is asked for, with little in
 * it. What it still reads is dropped by the next tap, as Jarvis does. Its
 * conversations can be carried on, deleted and put back, also both at once.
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

const CHANGES = ['continue_conversation', 'delete_conversation', 'restore_conversation', 'delete_all_conversations', 'restore_all_conversations'] as const;
type ConversationChange = Extract<FromOrb, { type: (typeof CHANGES)[number] }>;

const isChange = (message: FromOrb): message is ConversationChange => (CHANGES as readonly string[]).includes(message.type);

export class PretendMenu implements SocketLike {
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  readonly #answers: Answers;
  #reading: ReturnType<typeof setTimeout> | undefined;
  #conversations = CONVERSATIONS;
  /** The list before the last delete. */
  #before = CONVERSATIONS;
  /** What was deleted last, as the wire has it. */
  #removed: object | null = null;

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
    if (isChange(message) && this.#answers !== 'never') {
      setTimeout(() => this.#tell(this.#change(message)), this.#answers === 'slow' ? SLOW_ANSWER_MS : ANSWER_MS);
    }
  }

  close(): void {}

  #panel(panel: MenuPanel): object {
    if (panel !== 'conversations') {
      return PANELS[panel];
    }
    return {
      type: 'show_conversations',
      conversations: this.#conversations,
      total: this.#conversations.length,
      ...(this.#removed === null ? {} : { removed: this.#removed }),
    };
  }

  #change(message: ConversationChange): object {
    if (this.#answers === 'no') {
      return { type: 'conversation_refused', ...('id' in message ? { id: message.id } : {}), reason: 'I cannot save that right now.' };
    }
    switch (message.type) {
      case 'continue_conversation':
        return { type: 'hide_panel' };
      case 'delete_conversation':
        this.#removed = { kind: 'one', id: message.id, title: CONVERSATIONS.find(({ id }) => id === message.id)?.title ?? '' };
        this.#before = this.#conversations;
        this.#conversations = this.#conversations.filter(({ id }) => id !== message.id);
        break;
      case 'delete_all_conversations':
        this.#removed = { kind: 'all', count: this.#conversations.length };
        this.#before = this.#conversations;
        this.#conversations = [];
        break;
      case 'restore_conversation':
      case 'restore_all_conversations':
        this.#removed = null;
        this.#conversations = this.#before;
        break;
    }
    return this.#panel('conversations');
  }

  #tell(message: object): void {
    this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(message) }));
  }
}
