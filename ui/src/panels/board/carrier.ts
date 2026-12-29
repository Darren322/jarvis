/**
 * Carries a card over the board: turns the browser's events into the steps of
 * `drag.ts`, and moves the card in the air by itself, so React renders only
 * when the card is over another place. While a card is held, a finger moves
 * nothing but that one transform.
 */
import type { BoardPlace } from '../../link/protocol';
import type { FrameScheduler } from '../../orb/Orb';
import { Glide } from '../glide';
import { FrameLoop } from '../loop';
import { type Drag, dragAfter, type DragEvent, edgePull, IDLE, placeAt, type Zone } from './drag';

/** How long a finger rests on a card before it picks it up, in milliseconds. A tap is shorter. */
export const HOLD = 300;
/** How often a held card says that the board is in use, in milliseconds: Jarvis closes it 30 s after the last touch. */
export const HELD_USE = 5000;
/** How fast a column runs under a card held at its end, in pixels a second. */
const EDGE_SPEED = 320;
/** How long it is held there first, in seconds: on its way to the foot a card only passes. */
const EDGE_REST = 0.2;

export interface Held {
  readonly card: string;
  readonly over: BoardPlace | null;
  readonly isByKeys: boolean;
}

/** Where a card in the air is on the window, in pixels. */
export interface Box {
  readonly x: number;
  readonly y: number;
  readonly width: number;
}

/** Where a card was let go. Over the foot it is drawn smaller than it is. */
export interface HeldBox extends Box {
  readonly fullWidth: number;
}

export interface CarrierEvents {
  /** A card was picked up, or is over another place. */
  readonly onHeld: (held: Held) => void;
  /** It was let go over `over`, or put back (`null`). `from` is where it hung in the air; `null` for the keys. */
  readonly onDrop: (card: string, over: BoardPlace | null, from: HeldBox | null) => void;
  /** It is still held. */
  readonly onUse: () => void;
}

export class Carrier {
  readonly #root: HTMLElement;
  readonly #events: CarrierEvents;
  readonly #glide = new Glide();
  readonly #loop: FrameLoop;
  readonly #resized = new ResizeObserver(() => this.#measure());
  #drag: Drag = IDLE;
  /** The one wait: for a finger to rest, then to say that the card is still held. */
  #wait: ReturnType<typeof setTimeout> | null = null;
  #zones: readonly Zone[] = [];
  #finger = { x: 0, y: 0 };
  /** The size of the card in the air, and where on it the finger is. */
  #grab = { x: 0, y: 0, width: 0, height: 0 };
  #ghost: HTMLElement | null = null;
  /** How long the card has been at the end of this column, in seconds. */
  #atEdge = 0;

  /** `root` holds everything a card can be on or go to, and stays as long as this does. */
  constructor(root: HTMLElement, events: CarrierEvents, frames: FrameScheduler) {
    this.#root = root;
    this.#events = events;
    this.#loop = new FrameLoop(frames, (seconds) => this.#scroll(seconds));
  }

  press(pointer: number, card: string, x: number, y: number): void {
    this.#do({ type: 'press', pointer, card, x, y });
  }

  move(pointer: number, x: number, y: number): void {
    const drag = this.#drag;
    if (drag.kind === 'idle' || drag.pointer !== pointer) {
      return;
    }
    this.#finger = { x, y };
    const look = () => this.#do({ type: 'move', pointer, x, y, over: placeAt(this.#zones, x, y) });
    look();
    if (this.#drag.kind === 'carrying') {
      // The step that picked it up may have gone far already, and only now the places are known.
      if (drag.kind === 'pressed') {
        look();
      }
      this.#place();
      if (this.#pull() !== 0) {
        this.#loop.wake();
      }
    }
  }

  lift(pointer: number): void {
    this.#do({ type: 'lift', pointer });
  }

  /** The browser took this finger away. */
  lose(pointer: number): void {
    if (this.#drag.kind !== 'idle' && this.#drag.pointer === pointer) {
      this.cancel();
    }
  }

  /** The keys pick up `card`, which is at `from`. */
  take(card: string, from: BoardPlace): void {
    this.#do({ type: 'take', card, from });
  }

  step(by: -1 | 1): void {
    this.#do({ type: 'step', by });
  }

  put(): void {
    this.#do({ type: 'put' });
  }

  /** Whatever is held goes back to its place. */
  readonly cancel = (): void => {
    this.#do({ type: 'cancel' });
  };

  /** The element that is the card in the air, or `null` when it is gone. */
  showGhost(ghost: HTMLElement | null): void {
    this.#ghost = ghost;
    if (ghost !== null) {
      ghost.style.width = `${this.#grab.width}px`;
      ghost.style.height = `${this.#grab.height}px`;
      ghost.style.transformOrigin = `${this.#grab.x}px ${this.#grab.y}px`;
      this.#place();
    }
  }

  /** Leaves nothing behind, and tells nobody. */
  dispose(): void {
    this.#drag = IDLE;
    this.#letGo();
    this.#loop.dispose();
  }

  #do(event: DragEvent): void {
    const before = this.#drag;
    const after = dragAfter(before, event);
    if (after === before) {
      return;
    }
    this.#drag = after;
    const isCarrying = after.kind === 'carrying';
    if (before.kind === 'carrying' && !isCarrying) {
      const ghost = this.#ghost?.firstElementChild?.getBoundingClientRect();
      this.#letGo();
      const from = ghost === undefined ? null : { x: ghost.x, y: ghost.y, width: ghost.width, fullWidth: this.#grab.width };
      this.#events.onDrop(before.card, event.type === 'cancel' ? null : before.over, from);
    }
    if (after.kind === 'pressed') {
      this.#finger = { x: after.x, y: after.y };
      this.#after(HOLD, () => this.#do({ type: 'rest' }));
    } else if (isCarrying && before.kind !== 'carrying') {
      this.#pickUp(before, after.card, after.pointer);
    } else if (!isCarrying) {
      this.#stopWaiting();
    }
    if (isCarrying && this.#drag === after) {
      this.#glide.grab(this.#listAt(after.over));
      this.#atEdge = 0;
      this.#events.onHeld({ card: after.card, over: after.over, isByKeys: after.pointer === null });
    }
  }

  #pickUp(before: Drag, id: string, pointer: number | null): void {
    this.#stopWaiting();
    if (pointer === null) {
      return;
    }
    const card = this.#root.querySelector(`[data-card="${id}"]`)?.getBoundingClientRect();
    if (card === undefined || before.kind !== 'pressed') {
      this.cancel();
      return;
    }
    this.#grab = { x: before.x - card.x, y: before.y - card.y, width: card.width, height: card.height };
    // From the card to the board: it stays when an update moves the card, the
    // list under the finger lets go, and no click follows on the card.
    this.#root.setPointerCapture?.(pointer);
    this.#measure();
    this.#resized.observe(this.#root);
    window.addEventListener('blur', this.cancel);
    this.#stayInUse();
  }

  #letGo(): void {
    this.#stopWaiting();
    this.#glide.grab(null);
    this.#resized.disconnect();
    window.removeEventListener('blur', this.cancel);
    this.#zones = [];
  }

  #stayInUse(): void {
    this.#after(HELD_USE, () => {
      this.#events.onUse();
      this.#stayInUse();
    });
  }

  #after(ms: number, act: () => void): void {
    this.#stopWaiting();
    this.#wait = setTimeout(act, ms);
  }

  #stopWaiting(): void {
    if (this.#wait !== null) {
      clearTimeout(this.#wait);
      this.#wait = null;
    }
  }

  #measure(): void {
    this.#zones = [...this.#root.querySelectorAll<HTMLElement>('[data-place]')].map((element) => {
      const { left, top, right, bottom } = element.getBoundingClientRect();
      return { place: element.dataset.place as BoardPlace, left, top, right, bottom };
    });
  }

  /** Puts the card in the air under the finger. */
  #place(): void {
    if (this.#ghost !== null) {
      const { x, y } = this.#finger;
      this.#ghost.style.transform = `translate3d(${x - this.#grab.x}px, ${y - this.#grab.y}px, 0)`;
    }
  }

  #listAt(place: BoardPlace | null): Element | null {
    return place === null ? null : this.#root.querySelector(`[data-place="${place}"] .scroll-content`);
  }

  #pull(): number {
    const drag = this.#drag;
    const zone = drag.kind === 'carrying' ? this.#zones.find(({ place }) => place === drag.over) : undefined;
    return zone === undefined ? 0 : edgePull(zone.top, zone.bottom, this.#finger.y);
  }

  /** Returns whether the column under the card still runs. */
  #scroll(seconds: number): boolean {
    const pull = this.#pull();
    this.#atEdge = pull === 0 ? 0 : this.#atEdge + seconds;
    return pull !== 0 && (this.#atEdge < EDGE_REST || this.#glide.by(pull * EDGE_SPEED * seconds));
  }
}
