/**
 * The other end of the link for the preview of the menu (panel-touch 02): from
 * the home screen or the Dashboard it opens what is asked for, with little in
 * it. What it still reads is dropped by the next tap, as Jarvis does.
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

const PANELS: Readonly<Record<MenuPanel, object>> = {
  stats: { type: 'show_panel', panel: 'stats' },
  camera: { type: 'show_panel', panel: 'camera' },
  calendar: WEEK,
  calendar_week: WEEK,
  board: { type: 'show_board', as_of: 'Files of today', todo: NO_CARDS, doing: NO_CARDS, waiting: NO_CARDS, done: NO_CARDS, bin: NO_CARDS },
  activity: { type: 'show_activity', today: { answers: 0, failed: 0 }, answers: [] },
  memory: { type: 'show_memory', facts: [] },
  alerts: { type: 'show_alerts', alerts: [], has_more: false },
  conversations: {
    type: 'show_conversations',
    conversations: [
      { id: 2, title: 'what should i pack for korea', day: 'Today', time: '2:31 PM', present: true },
      { id: 1, title: 'what should i pack for the beach', day: 'Yesterday', time: '6:48 PM', present: false },
    ],
    has_more: false,
  },
};

export class PretendMenu implements SocketLike {
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  readonly #answers: Answers;
  #reading: ReturnType<typeof setTimeout> | undefined;

  constructor(first: MenuPanel | null, timers: readonly Timer[], answers: Answers) {
    this.#answers = answers;
    queueMicrotask(() => {
      this.onopen?.(new Event('open'));
      this.#tell(timersMessage(timers));
      if (first !== null) {
        this.#tell(PANELS[first]);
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
      const answer = this.#answers === 'no' ? { type: 'hide_panel' } : PANELS[message.panel];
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
  }

  close(): void {}

  #tell(message: object): void {
    this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(message) }));
  }
}
