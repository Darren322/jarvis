/**
 * The other end of the link for the preview: it sends a board, and answers what
 * is done with its cards as work-board 03 says Jarvis does. It keeps nothing.
 */
import type { SocketLike } from '../link/link';
import {
  BOARD_PLACES,
  type BoardCard,
  type BoardCheck,
  type BoardPanel,
  type BoardPlace,
  type FromOrb,
  MAX_BOARD_CARDS,
  MAX_DONE_CARDS,
  type Timer,
  type WakeWordStatus,
} from '../link/protocol';

const ANSWERS = ['yes', 'slow', 'never', 'no'] as const;
export type Answers = (typeof ANSWERS)[number];

export function isAnswers(value: string | null): value is Answers {
  return value !== null && (ANSWERS as readonly string[]).includes(value);
}

/** How long an answer takes, in milliseconds: about as on the Pi, or slow. */
export const ANSWER_MS = 40;
export const SLOW_ANSWER_MS = 1000;

/** The timers as they come over the link. */
export const timersMessage = (timers: readonly Timer[]): object => ({
  type: 'timers',
  timers: timers.map(({ id, label, endsAtMs, state }) => ({ id, ...(label === null ? {} : { label }), ends_at_ms: endsAtMs, state })),
});

/** Lets a pretend Jarvis answer for the wake word too; without a `status` he has none. `no` is a detector that fails. */
export function withWakeWord(socket: SocketLike, status: WakeWordStatus | null, answers: Answers): SocketLike {
  const tell = (now: WakeWordStatus) =>
    socket.onmessage?.(new MessageEvent('message', { data: JSON.stringify({ type: 'wake_word', status: now }) }));
  const send = socket.send.bind(socket);
  socket.send = (data) => {
    send(data);
    const message = JSON.parse(data) as FromOrb;
    if (message.type === 'set_wake_word' && status !== null && answers !== 'never') {
      const next = message.on ? (answers === 'no' ? 'failed' : 'on') : 'off';
      setTimeout(() => tell(next), answers === 'slow' ? SLOW_ANSWER_MS : ANSWER_MS);
    }
  };
  if (status !== null) {
    // After the socket has opened itself, which it queued first.
    queueMicrotask(() => tell(status));
  }
  return socket;
}

const openFirst = (checks: readonly BoardCheck[]) => [...checks.filter(({ met }) => !met), ...checks.filter(({ met }) => met)];

/** A text that may be missing is left out, not `null`. */
const wireCard = ({ note, goal, ...card }: BoardCard) => ({
  ...card,
  ...(note === null ? {} : { note }),
  ...(goal === null ? {} : { goal }),
});

export class PretendJarvis implements SocketLike {
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  readonly #answers: Answers;
  readonly #board: BoardPanel;
  /** As the ticket files would have it: each card and its place, in their order. */
  readonly #cards: Map<string, { readonly card: BoardCard; readonly place: BoardPlace }>;
  /** The cards that were moved, the newest last. */
  readonly #moves = new Map<string, BoardPlace>();
  #isShown = true;

  constructor(board: BoardPanel, timers: readonly Timer[], answers: Answers) {
    this.#board = board;
    this.#cards = new Map(BOARD_PLACES.flatMap((place) => board[place].cards.map((card) => [card.id, { card, place }])));
    this.#answers = answers;
    queueMicrotask(() => {
      this.onopen?.(new Event('open'));
      this.#tell(timersMessage(timers));
      this.#showBoard();
    });
  }

  send(data: string): void {
    console.info(data);
    const message = JSON.parse(data) as FromOrb;
    if (message.type === 'panel_closed') {
      this.#isShown = false;
    } else if (message.type === 'open_panel') {
      this.#isShown = message.panel === 'board';
      // Not at once: the link waits for it only after it was sent.
      setTimeout(() => this.#showBoard(), ANSWER_MS);
    } else if ((message.type === 'move_card' || message.type === 'tick_check') && this.#answers !== 'never') {
      setTimeout(() => this.#answer(message), this.#answers === 'slow' ? SLOW_ANSWER_MS : ANSWER_MS);
    }
  }

  close(): void {}

  #tell(message: object): void {
    this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(message) }));
  }

  #showBoard(): void {
    if (this.#isShown) {
      const columns = BOARD_PLACES.map((place) => {
        const { total, cards } = this.#board[place];
        const moved = [...this.#moves].filter(([, to]) => to === place).map(([id]) => id);
        const rest = [...this.#cards].filter(([id, own]) => own.place === place && !this.#moves.has(id)).map(([id]) => id);
        const all = [...moved.reverse(), ...rest].flatMap((id) => this.#cards.get(id)?.card ?? []);
        const sent = all.slice(0, place === 'done' ? MAX_DONE_CARDS : MAX_BOARD_CARDS);
        return [place, { total: total - cards.length + all.length, cards: sent.map(wireCard) }];
      });
      this.#tell({ type: 'show_board', as_of: this.#board.asOf, ...Object.fromEntries(columns) });
    }
  }

  #answer(message: Extract<FromOrb, { type: 'move_card' | 'tick_check' }>): void {
    const reason = this.#answers === 'no' ? 'I cannot save that right now.' : this.#change(message);
    if (reason === null) {
      this.#showBoard();
    } else {
      this.#tell({ type: 'board_refused', card: message.card, reason });
    }
  }

  /** Makes the change, or says why not. */
  #change(message: Extract<FromOrb, { type: 'move_card' | 'tick_check' }>): string | null {
    const own = this.#cards.get(message.card);
    if (own === undefined) {
      return 'That card is no longer there.';
    }
    const { card, place } = own;
    if (message.type === 'tick_check') {
      const checks = openFirst(card.checks.map((check) => (check.number === message.number ? { ...check, met: message.met } : check)));
      const met = card.met + checks.filter((check) => check.met).length - card.checks.filter((check) => check.met).length;
      this.#cards.set(card.id, { card: { ...card, checks, met }, place });
      return null;
    }
    const open = card.total - card.met;
    if (message.to === 'done' && open > 0) {
      return `Not done yet. ${open === 1 ? '1 check is' : `${open} checks are`} still open.`;
    }
    this.#moves.delete(card.id);
    if (message.to !== place) {
      this.#moves.set(card.id, message.to);
    }
    return null;
  }
}
