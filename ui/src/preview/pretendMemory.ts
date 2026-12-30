/**
 * The other end of the link for the preview of the memory: it sends the facts,
 * and deletes them and puts the last one back as memory-quality 11 says Jarvis does.
 */
import type { SocketLike } from '../link/link';
import type { Fact, FromOrb, MemoryPanel, Timer } from '../link/protocol';
import { ANSWER_MS, type Answers, SLOW_ANSWER_MS, timersMessage } from './pretendJarvis';

/** 120 characters, as long as they come. */
const REASON = 'The list is full, so I cannot put that one back, sir. Delete another fact first, and then tell me that one once again.';

export class PretendMemory implements SocketLike {
  onopen: ((event: Event) => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: ((event: Event) => void) | null = null;
  readonly #answers: Answers;
  #facts: readonly Fact[];
  #removed: Fact | null;

  constructor({ facts, removed }: MemoryPanel, timers: readonly Timer[], answers: Answers) {
    this.#facts = facts;
    this.#removed = removed === null ? null : { ...removed, origin: 'noted', day: '29 December' };
    this.#answers = answers;
    queueMicrotask(() => {
      this.onopen?.(new Event('open'));
      this.#tell(timersMessage(timers));
      this.#show();
    });
  }

  send(data: string): void {
    console.info(data);
    const message = JSON.parse(data) as FromOrb;
    if (message.type === 'panel_closed') {
      this.#removed = null;
    } else if (message.type === 'open_panel' && message.panel === 'memory') {
      // Not at once: the link waits for it only after it was sent.
      setTimeout(() => this.#show(), ANSWER_MS);
    } else if ((message.type === 'forget_fact' || message.type === 'restore_fact') && this.#answers !== 'never') {
      setTimeout(() => this.#answer(message), this.#answers === 'slow' ? SLOW_ANSWER_MS : ANSWER_MS);
    }
  }

  close(): void {}

  #answer({ type, id }: Extract<FromOrb, { type: 'forget_fact' | 'restore_fact' }>): void {
    if (this.#answers === 'no') {
      this.#tell({ type: 'memory_refused', reason: REASON });
      return;
    }
    if (type === 'forget_fact') {
      this.#removed = this.#facts.find((fact) => fact.id === id) ?? this.#removed;
      this.#facts = this.#facts.filter((fact) => fact.id !== id);
    } else if (this.#removed?.id === id) {
      this.#facts = [...this.#facts, this.#removed].sort((a, b) => b.id - a.id);
      this.#removed = null;
    }
    this.#show();
  }

  #show(): void {
    const removed = this.#removed === null ? {} : { removed: { id: this.#removed.id, text: this.#removed.text } };
    this.#tell({ type: 'show_memory', facts: this.#facts, ...removed });
  }

  #tell(message: object): void {
    this.onmessage?.(new MessageEvent('message', { data: JSON.stringify(message) }));
  }
}
